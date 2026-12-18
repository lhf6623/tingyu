//! 主播放引擎：出声的进程与持有 Now Playing 的进程必须是同一个。
//!
//! 之前 WKWebView 里的 `<audio>` 出声时，控制中心的按钮集 / 封面 / 标题全归 WebKit 的
//! Now Playing 会话，Rust 旁路注册的命令与写的字典都进不了 UI。所以正式链路里音频解码与
//! 输出全部在 Rust，前端只负责队列编排与界面，不再创建 `<audio>`、不碰 `navigator.mediaSession`。
//!
//! 已验证的实现约束（改动前先读 .workbuddy/memory/2026-11-29.md）：
//! - `stream-download` 的下载任务与 `Decoder::build()` 会抢同一个 tokio worker，后者是同步
//!   阻塞的（等首字节 + format probe），必须放进 `spawn_blocking`，否则互相等死不出声。
//! - `Decoder::builder().with_seekable(true).with_byte_len(...)`：缺 byte_len 会被判定成
//!   「不可 seek」，控制中心的进度条拖不动。
//! - 音频设备只能在专用线程里创建并常驻，用 channel 投命令（`MixerDeviceSink` 不能跨线程移动）。
//! - 切歌一律重新打开素材：`Decoder` 拿走 source 的所有权，缓存一个用过的 source 播不出来。
//! - nowPlayingInfo 靠 elapsed + rate 让系统自己推算，只在换歌 / 播放 / 暂停 / seek 时重设；
//!   每 500ms 推一次会经 XPC 传大对象，把封面挤掉。
//!
//! 状态所有权：队列 / 播放模式 / 音质 / 音量 / 歌词 / 历史上报在前端；这里只持有音频设备、
//! Player、播放时钟和当前曲目元数据。前端是唯一编排者，系统媒体命令也由它统一分发回来。
//! 解码已从声卡回调里拆到 `prefetch.rs` 的生产者线程，队列里是提前解好的 PCM；
//! cpal 的 realtime feature 再把声卡回调本身提到 MMCSS 优先级。

use std::io::{Read, Seek};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{self, Sender};
use std::sync::{Arc, Mutex, OnceLock};
use std::thread;
use std::time::{Duration, Instant};

use rodio::Source as _;
use serde::{Deserialize, Serialize};
use stream_download::storage::temp::TempStorageProvider;
use stream_download::{Settings, StreamDownload};
use tauri::{AppHandle, Emitter};

use crate::audio_log;
use crate::media::{self, NowPlaying};
use crate::parse::Track;
use crate::prefetch::{PcmMetrics, PcmPrefetch};

/// 前端时钟的推送间隔。歌词按秒对齐，250ms 足够；系统控制条不靠它推进。
const TICK: Duration = Duration::from_millis(250);
/// 播放中每隔这段时间往诊断日志写一次缓冲健康状态（用户报告卡顿时间后用来对照）。
const STATUS_LOG_INTERVAL: Duration = Duration::from_secs(10);
/// 开播后这段时间内不判断「播完」，避免首播尚未产出数据时 `player.empty()` 误报。
const MIN_PLAY: Duration = Duration::from_millis(800);
/// 至少真的播出半秒才允许判 ended，挡住流中断被当成「播完」而自动跳下一首。
const MIN_POSITION: f64 = 0.5;

pub const EVENT_READY: &str = "player-ready";
pub const EVENT_TICK: &str = "player-tick";
pub const EVENT_ENDED: &str = "player-ended";
pub const EVENT_ERROR: &str = "player-error";
/// 换歌 / 停播 / 恢复现场时广播一次完整曲目；tick 只带时钟，不带元数据。
pub const EVENT_TRACK: &str = "player-track";

/// 每次换歌 / 停止 / 恢复现场都会自增。在途的 prepare 和过期事件都靠它丢弃：
/// 快速连点切歌时，`spawn_blocking` 的完成顺序不一定等于发起顺序。
static CURRENT_SEQ: AtomicU64 = AtomicU64::new(0);

/// 当前曲目与播放状态的可读副本。
///
/// 播放状态靠事件推给所有 WebView，但 tick 里没有曲目元数据：桌面歌词窗口
/// 打开 / 重新显示时，不能等下一次换歌才知道「现在播的是哪首」。这份快照
/// 给 player_snapshot 命令用，player-track 事件负责在变化时通知各窗口。
#[derive(Serialize, Clone, Default, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Snapshot {
    pub seq: u64,
    pub track: Option<Track>,
    pub position: f64,
    pub duration: Option<f64>,
    pub playing: bool,
    pub buffering: bool,
}

static SNAPSHOT: OnceLock<Mutex<Snapshot>> = OnceLock::new();

fn snapshot_cell() -> &'static Mutex<Snapshot> {
    SNAPSHOT.get_or_init(|| Mutex::new(Snapshot::default()))
}

fn current_snapshot() -> Snapshot {
    match snapshot_cell().lock() {
        Ok(guard) => guard.clone(),
        Err(poisoned) => poisoned.into_inner().clone(),
    }
}

fn update_snapshot<F: FnOnce(&mut Snapshot)>(update: F) {
    if let Ok(mut guard) = snapshot_cell().lock() {
        update(&mut guard);
    }
}

fn publish_snapshot(app: &AppHandle, snapshot: Snapshot) {
    if let Ok(mut guard) = snapshot_cell().lock() {
        *guard = snapshot.clone();
    }
    let _ = app.emit(EVENT_TRACK, snapshot);
}

fn claim(seq: u64) {
    // 必须单调递增：同步命令在排队后可能晚到，用 store 会把序号退回旧值，
    // 前后端的 seq 一旦错位，pause/resume/seek 与 tick 会被永久丢弃。
    CURRENT_SEQ.fetch_max(seq, Ordering::SeqCst);
}

fn is_current(seq: u64) -> bool {
    CURRENT_SEQ.load(Ordering::SeqCst) == seq
}

/// 换歌请求。`url` 由前端 `api.playback` 现取，直链有时效所以不缓存。
#[derive(Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct LoadRequest {
    pub seq: u64,
    pub track: Track,
    pub url: String,
    /// 解码器拿不到时长时的回退值（服务端 songInfo.duration）。
    #[serde(default)]
    pub duration_hint: Option<f64>,
    /// 0-based；-1 表示没有当前曲。
    #[serde(default = "default_index")]
    pub queue_index: i64,
    #[serde(default)]
    pub queue_count: u64,
    #[serde(default = "default_volume")]
    pub volume: f64,
}

fn default_index() -> i64 {
    -1
}

fn default_volume() -> f64 {
    0.8
}

/// 冷启动恢复：只把曲目推给控制中心显示成暂停态，不打开音频流、不出声。
#[derive(Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct IdleRequest {
    pub seq: u64,
    pub track: Track,
    #[serde(default = "default_index")]
    pub queue_index: i64,
    #[serde(default)]
    pub queue_count: u64,
}

#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct PlaybackState {
    pub seq: u64,
    pub position: f64,
    pub duration: Option<f64>,
    pub playing: bool,
}

#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct ErrorEvent {
    pub seq: u64,
    pub message: String,
}

#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct EndedEvent {
    pub seq: u64,
}

/// `dyn Read + Seek` 不能直接做 trait object（只能有一个非 auto trait），包一层 supertrait。
trait AudioSource: Read + Seek {}
impl<T: Read + Seek> AudioSource for T {}
type BoxedSource = Box<dyn AudioSource + Send + Sync>;

/// 预解码包裹后的可 seek 音源。生产者在独立线程里持有 `Decoder` 并往内存队列填 PCM。
type PreparedSource = PcmPrefetch<rodio::Decoder<BoxedSource>>;

/// 已经建好解码器的曲目，由 `spawn_blocking` 产出，交给音频线程 append。
struct Prepared {
    seq: u64,
    track: Track,
    queue_index: i64,
    queue_count: u64,
    volume: f32,
    duration: Option<f64>,
    source: PreparedSource,
    metrics: Arc<PcmMetrics>,
}

/// 音频线程里保存的当前曲目，用来在状态变化时重设 nowPlayingInfo。
struct Current {
    track: Track,
    queue_index: i64,
    queue_count: u64,
    duration: Option<f64>,
}

enum Command {
    Load(Prepared),
    /// 新曲开始取流时先让旧曲静音：解码器还没准备好，不能让上一首继续响。
    Interrupt(u64),
    Pause(u64),
    Resume(u64),
    Seek(u64, f64),
    Stop(u64),
    SetVolume(f32),
    /// 队列增删后更新「第 N / M 首」。
    QueueMeta(u64, i64, u64),
}

static SENDER: OnceLock<Mutex<Sender<Command>>> = OnceLock::new();

fn sender(app: &AppHandle) -> &'static Mutex<Sender<Command>> {
    SENDER.get_or_init(|| {
        let (tx, rx) = mpsc::channel::<Command>();
        let app = app.clone();
        thread::spawn(move || run(rx, app));
        Mutex::new(tx)
    })
}

fn send(command: Command) -> Result<(), String> {
    SENDER
        .get()
        .ok_or_else(|| "音频线程尚未启动".to_string())?
        .lock()
        .map_err(|_| "音频线程不可用".to_string())?
        .send(command)
        .map_err(|error| error.to_string())
}

/// 启动时预热：把输出设备先打开，省掉首次播放的设备初始化时间。
pub fn warmup(app: &AppHandle) {
    let _ = sender(app);
}

fn now_playing(cur: &Current, position: f64, playing: bool) -> NowPlaying {
    NowPlaying {
        title: cur.track.title.clone(),
        artist: cur
            .track
            .artists
            .iter()
            .map(|artist| artist.name.as_str())
            .collect::<Vec<_>>()
            .join(" / "),
        album: cur
            .track
            .album
            .as_ref()
            .map(|album| album.title.as_str())
            .unwrap_or("")
            .to_string(),
        duration: cur.duration,
        position: Some(position),
        playing,
        queue_count: (cur.queue_count > 0).then_some(cur.queue_count),
        queue_index: (cur.queue_index >= 0).then_some(cur.queue_index as u64),
        cover_url: cur.track.cover_url.clone(),
    }
}

/// 音频设备线程：唯一持有 `MixerDeviceSink` 与 `Player` 的地方。
fn run(rx: mpsc::Receiver<Command>, app: AppHandle) {
    let output = match open_output() {
        Ok(output) => output,
        Err(error) => {
            audio_log::line("audio", format_args!("打开音频输出失败：{error}"));
            return;
        }
    };
    {
        let config = output.config();
        audio_log::line(
            "audio",
            format_args!(
                "输出设备已打开：rate={} ch={} buffer={:?} format={:?}",
                config.sample_rate(),
                config.channel_count(),
                config.buffer_size(),
                config.sample_format()
            ),
        );
    }

    let mut player: Option<rodio::Player> = None;
    let mut current: Option<Current> = None;
    let mut current_metrics: Option<Arc<PcmMetrics>> = None;
    let mut started_at: Option<Instant> = None;
    let mut ended_sent = true;
    let mut last_tick = Instant::now();
    let mut last_status = Instant::now();

    loop {
        let command = match rx.recv_timeout(TICK) {
            Ok(command) => Some(command),
            Err(mpsc::RecvTimeoutError::Timeout) => None,
            Err(mpsc::RecvTimeoutError::Disconnected) => break,
        };

        if let Some(command) = command {
            match command {
                Command::Load(prepared) => {
                    // prepare 期间用户可能又切了歌，过期的解码器直接丢掉。
                    if !is_current(prepared.seq) {
                        continue;
                    }
                    let Prepared {
                        seq,
                        track,
                        queue_index,
                        queue_count,
                        volume,
                        duration,
                        source,
                        metrics,
                    } = prepared;
                    audio_log::line(
                        "player",
                        format_args!(
                            "load 生效 seq={} track={:?} id={} queue={} duration={:?} volume={:.2}",
                            seq, track.title, track.id, queue_index, duration, volume
                        ),
                    );
                    drop(player.take());
                    let next = rodio::Player::connect_new(output.mixer());
                    next.set_volume(volume);
                    next.append(source);
                    player = Some(next);
                    current_metrics = Some(metrics);
                    last_status = Instant::now();
                    current = Some(Current {
                        track,
                        queue_index,
                        queue_count,
                        duration,
                    });
                    started_at = Some(Instant::now());
                    ended_sent = false;
                    last_tick = Instant::now();

                    if let Some(cur) = &current {
                        media::set_track(&app, now_playing(cur, 0.0, true));
                        publish_snapshot(
                            &app,
                            Snapshot {
                                seq,
                                track: Some(cur.track.clone()),
                                position: 0.0,
                                duration,
                                playing: true,
                                buffering: false,
                            },
                        );
                    }
                    let _ = app.emit(
                        EVENT_READY,
                        PlaybackState {
                            seq,
                            position: 0.0,
                            duration,
                            playing: true,
                        },
                    );
                }
                Command::Interrupt(seq) => {
                    if !is_current(seq) {
                        continue;
                    }
                    // 只暂停、不 drop：把 Now Playing 的进度锚在当前位置，
                    // 等新曲的 Load 到达再整体替换。前端此时也在 buffering，不会发 resume。
                    if let Some(active) = player.as_ref() {
                        let position = active.get_pos().as_secs_f64();
                        active.pause();
                        audio_log::line(
                            "player",
                            format_args!("interrupt seq={seq} 旧曲暂停于 {position:.3}s"),
                        );
                        media::set_position(&app, position, false);
                        update_snapshot(|snapshot| {
                            snapshot.position = position;
                            snapshot.playing = false;
                            snapshot.buffering = true;
                        });
                    }
                    started_at = None;
                    ended_sent = true;
                }
                Command::Pause(seq) => {
                    if !is_current(seq) {
                        continue;
                    }
                    let Some(active) = player.as_ref() else { continue };
                    let position = active.get_pos().as_secs_f64();
                    // 先给系统一个准确锚点，再暂停；之后系统按 rate=0 自己停住。
                    media::set_position(&app, position, false);
                    active.pause();
                    audio_log::line(
                        "player",
                        format_args!("pause seq={seq} pos={position:.3}s"),
                    );
                    emit_tick(&app, seq, position, current.as_ref(), false);
                }
                Command::Resume(seq) => {
                    if !is_current(seq) {
                        continue;
                    }
                    let Some(active) = player.as_ref() else { continue };
                    let position = active.get_pos().as_secs_f64();
                    media::set_position(&app, position, true);
                    active.play();
                    audio_log::line(
                        "player",
                        format_args!("resume seq={seq} pos={position:.3}s"),
                    );
                    emit_tick(&app, seq, position, current.as_ref(), true);
                }
                Command::Seek(seq, seconds) => {
                    if !is_current(seq) {
                        continue;
                    }
                    let Some(active) = player.as_ref() else { continue };
                    let target = seconds.max(0.0);
                    if let Err(error) = active.try_seek(Duration::from_secs_f64(target)) {
                        audio_log::line(
                            "player",
                            format_args!("seek 失败 seq={seq} target={target:.3}s error={error}"),
                        );
                        let _ = app.emit(
                            EVENT_ERROR,
                            ErrorEvent {
                                seq,
                                message: format!("无法跳转进度：{error}"),
                            },
                        );
                        continue;
                    }
                    let position = active.get_pos().as_secs_f64();
                    let playing = !active.is_paused();
                    audio_log::line(
                        "player",
                        format_args!("seek seq={seq} target={target:.3}s -> {position:.3}s"),
                    );
                    media::set_position(&app, position, playing);
                    emit_tick(&app, seq, position, current.as_ref(), playing);
                }
                Command::Stop(seq) => {
                    if !is_current(seq) {
                        continue;
                    }
                    drop(player.take());
                    current = None;
                    current_metrics = None;
                    started_at = None;
                    ended_sent = true;
                    audio_log::line("player", format_args!("stop seq={seq}"));
                    media::clear_info(&app);
                    publish_snapshot(
                        &app,
                        Snapshot {
                            seq,
                            track: None,
                            position: 0.0,
                            duration: None,
                            playing: false,
                            buffering: false,
                        },
                    );
                    let _ = app.emit(
                        EVENT_TICK,
                        PlaybackState {
                            seq,
                            position: 0.0,
                            duration: None,
                            playing: false,
                        },
                    );
                }
                Command::SetVolume(volume) => {
                    if let Some(active) = player.as_ref() {
                        active.set_volume(volume);
                    }
                }
                Command::QueueMeta(seq, queue_index, queue_count) => {
                    if !is_current(seq) {
                        continue;
                    }
                    if let Some(cur) = current.as_mut() {
                        cur.queue_index = queue_index;
                        cur.queue_count = queue_count;
                        let position = player
                            .as_ref()
                            .map(|s| s.get_pos().as_secs_f64())
                            .unwrap_or(0.0);
                        let playing = player.as_ref().map(|s| !s.is_paused()).unwrap_or(false);
                        media::set_track(&app, now_playing(cur, position, playing));
                    }
                }
            }
        }

        // 唯一时钟源：只推给前端，不碰 nowPlayingInfo（系统按 elapsed + rate 自己推算）。
        let Some(active) = player.as_ref() else {
            current_metrics = None;
            continue;
        };
        let position = active.get_pos().as_secs_f64();
        let playing = !active.is_paused();
        let seq = CURRENT_SEQ.load(Ordering::SeqCst);

        // 暂停时进度不推进，周期 tick 没有意义：状态切换处各自已经发过一次。
        if playing && last_tick.elapsed() >= TICK {
            last_tick = Instant::now();
            emit_tick(&app, seq, position, current.as_ref(), playing);
        }

        if playing && last_status.elapsed() >= STATUS_LOG_INTERVAL {
            last_status = Instant::now();
            if let Some(metrics) = current_metrics.as_ref() {
                let status = metrics.snapshot();
                audio_log::line(
                    "player",
                    format_args!(
                        "状态 seq={} pos={:.2}s buffered={}ms/{}ms chunks={}/{} underrun_episodes={} underrun_samples={}",
                        seq,
                        position,
                        metrics.buffered_ms(),
                        metrics.capacity_ms(),
                        status.produced_chunks,
                        status.consumed_chunks,
                        status.underrun_episodes,
                        status.underrun_samples
                    ),
                );
            }
        }

        if !ended_sent
            && playing
            && position >= MIN_POSITION
            && started_at
                .map(|at| at.elapsed() >= MIN_PLAY)
                .unwrap_or(false)
            && active.empty()
        {
            ended_sent = true;
            if current_metrics
                .as_ref()
                .is_some_and(|metrics| metrics.gave_up())
            {
                // 不是真的解到文件末尾，而是连续欠载超时，主动结束让前端自动下一首。
                audio_log::line(
                    "player",
                    format_args!(
                        "曲目播完 seq={seq} pos={position:.2}s（欠载超时，按结束处理）"
                    ),
                );
            } else {
                audio_log::line(
                    "player",
                    format_args!("曲目播完 seq={seq} pos={position:.2}s"),
                );
            }
            let _ = app.emit(EVENT_ENDED, EndedEvent { seq });
        }
    }
    audio_log::line("player", format_args!("音频控制线程退出"));
}

/// 打开默认输出；把 cpal 回调里的流错误也写进诊断日志（默认回调只 eprintln，发布版看不到）。
fn open_output() -> Result<rodio::MixerDeviceSink, String> {
    let builder = rodio::DeviceSinkBuilder::from_default_device()
        .map_err(|error| error.to_string())?
        .with_error_callback(|error| {
            audio_log::line("cpal", format_args!("输出流错误：{error}"));
        });
    match builder.open_stream() {
        Ok(output) => Ok(output),
        Err(error) => {
            audio_log::line(
                "audio",
                format_args!("默认设备打开失败：{error}，尝试回退到其他可用设备"),
            );
            rodio::DeviceSinkBuilder::open_default_sink().map_err(|fallback| fallback.to_string())
        }
    }
}

fn emit_tick(app: &AppHandle, seq: u64, position: f64, current: Option<&Current>, playing: bool) {
    let duration = current.and_then(|cur| cur.duration);
    // 播放时钟顺便回写快照：新窗口打开 / 暂停时都能拿到最后一帧位置。
    update_snapshot(|snapshot| {
        snapshot.seq = seq;
        snapshot.position = position;
        snapshot.duration = duration;
        snapshot.playing = playing;
        snapshot.buffering = false;
    });
    let _ = app.emit(
        EVENT_TICK,
        PlaybackState {
            seq,
            position,
            duration,
            playing,
        },
    );
}

/// 打开素材并建好解码器。format probe 要读头部数据，线上会顺带等一小段下载。
async fn prepare(req: &LoadRequest) -> Result<Prepared, String> {
    let url = url::Url::parse(&req.url).map_err(|error| format!("音频地址无效：{error}"))?;
    if url.scheme() != "https" && url.scheme() != "http" {
        return Err("音频地址不是 http(s)".into());
    }
    let reader = StreamDownload::new_http(url, TempStorageProvider::new(), Settings::default())
        .await
        .map_err(|error| format!("打开音频流失败：{error}"))?;
    let byte_len = reader.content_length();
    audio_log::line(
        "player",
        format_args!("seq={} 取流成功：bytes={:?}", req.seq, byte_len),
    );
    // 这个 token 归 StreamDownload 的下载任务管；切歌时解码线程可能正卡在等数据上，
    // 取消它会把 reader.wait_for_position 叫醒，生产者线程才能立刻退出并释放临时文件。
    let download_token = reader.cancellation_token();
    let cancel_download = Box::new(move || download_token.cancel());
    let source: BoxedSource = Box::new(reader);

    let seq = req.seq;
    let track = req.track.clone();
    let queue_index = req.queue_index;
    let queue_count = req.queue_count;
    let volume = req.volume as f32;
    let hint = req.duration_hint;

    // build() / total_duration() 是同步阻塞的，必须离开 tokio worker，
    // 否则与 stream-download 的下载任务互相等死。
    tokio::task::spawn_blocking(move || {
        let mut builder = rodio::Decoder::builder()
            .with_data(source)
            .with_seekable(true);
        if let Some(len) = byte_len {
            builder = builder.with_byte_len(len);
        }
        let decoder = builder
            .build()
            .map_err(|error| format!("解码失败：{error}"))?;
        let duration = decoder
            .total_duration()
            .map(|value| value.as_secs_f64())
            .or(hint);
        audio_log::line(
            "player",
            format_args!(
                "seq={seq} 解码器就绪：rate={} ch={} duration={:?} hint={:?}",
                decoder.sample_rate().get(),
                decoder.channels().get(),
                duration,
                hint
            ),
        );
        // 在 spawn_blocking 里创建生产者并等首段 PCM；不占 tokio worker，也不占音频控制线程。
        let source = PcmPrefetch::new(decoder, Some(cancel_download), seq);
        let metrics = source.metrics();
        let prefill_started = Instant::now();
        let prefilled = source.wait_prefill();
        audio_log::line(
            "player",
            format_args!(
                "seq={seq} 预填充结束：ready={prefilled} elapsed={:.0}ms buffered={}ms capacity={}ms",
                prefill_started.elapsed().as_secs_f64() * 1000.0,
                metrics.buffered_ms(),
                metrics.capacity_ms()
            ),
        );
        Ok(Prepared {
            seq,
            track,
            queue_index,
            queue_count,
            volume,
            duration,
            source,
            metrics,
        })
    })
    .await
    .map_err(|error| format!("解码线程异常：{error}"))?
}

#[tauri::command]
pub async fn player_load(app: AppHandle, req: LoadRequest) -> Result<(), String> {
    claim(req.seq);
    let seq = req.seq;
    audio_log::line(
        "player",
        format_args!(
            "load 请求 seq={} track={:?} id={} hint={:?}",
            seq, req.track.title, req.track.id, req.duration_hint
        ),
    );
    // 取流要等几百毫秒；先把「要播哪首」广播出去，桌面歌词窗口不用等解码器就位。
    publish_snapshot(
        &app,
        Snapshot {
            seq,
            track: Some(req.track.clone()),
            position: 0.0,
            duration: req.duration_hint,
            playing: false,
            buffering: true,
        },
    );
    // 失败统一走 invoke 的 Err，由前端 catch 弹一次提示；不再同时发 player-error，
    // 否则同一次失败会弹两次。player-error 只留给音频线程内部的失败（如 seek）。
    let prepared = match prepare(&req).await {
        Ok(prepared) => prepared,
        Err(error) => {
            audio_log::line(
                "player",
                format_args!("load 失败 seq={seq} error={error}"),
            );
            update_snapshot(|snapshot| snapshot.buffering = false);
            return Err(error);
        }
    };
    if !is_current(seq) {
        return Ok(());
    }
    let _ = sender(&app);
    if let Err(error) = send(Command::Load(prepared)) {
        audio_log::line(
            "player",
            format_args!("load 入队失败 seq={seq} error={error}"),
        );
        return Err(format!("播放引擎不可用：{error}"));
    }
    Ok(())
}

/// 新曲开始取流时立刻调用：让旧曲闭嘴，不等解码器。
#[tauri::command]
pub async fn player_interrupt(app: AppHandle, seq: u64) {
    claim(seq);
    let _ = sender(&app);
    let _ = send(Command::Interrupt(seq));
}

// 控制命令一律 async：同步命令会跑在 WebView 的主线程上，
// 主线程只要被任何一件事占住（例如封面），这些命令就得排队，表现为「点了没反应」。
#[tauri::command]
pub async fn player_pause(app: AppHandle, seq: u64) {
    let _ = sender(&app);
    if is_current(seq) {
        let _ = send(Command::Pause(seq));
    }
}

#[tauri::command]
pub async fn player_resume(app: AppHandle, seq: u64) {
    let _ = sender(&app);
    if is_current(seq) {
        let _ = send(Command::Resume(seq));
    }
}

#[tauri::command]
pub async fn player_seek(app: AppHandle, seq: u64, seconds: f64) {
    let _ = sender(&app);
    if is_current(seq) && seconds.is_finite() {
        let _ = send(Command::Seek(seq, seconds));
    }
}

#[tauri::command]
pub async fn player_stop(app: AppHandle, seq: u64) {
    claim(seq);
    let _ = sender(&app);
    let _ = send(Command::Stop(seq));
}

#[tauri::command]
pub async fn player_set_volume(app: AppHandle, volume: f64) {
    let _ = sender(&app);
    let _ = send(Command::SetVolume(volume.clamp(0.0, 1.0) as f32));
}

/// 恢复上次的现场：控制中心显示成暂停态，按它的播放键会由前端转成一次真正的 load。
#[tauri::command]
pub async fn player_idle(app: AppHandle, req: IdleRequest) {
    claim(req.seq);
    publish_snapshot(
        &app,
        Snapshot {
            seq: req.seq,
            track: Some(req.track.clone()),
            position: 0.0,
            duration: req.track.duration_seconds,
            playing: false,
            buffering: false,
        },
    );
    let cur = Current {
        duration: req.track.duration_seconds,
        track: req.track,
        queue_index: req.queue_index,
        queue_count: req.queue_count,
    };
    media::set_track(&app, now_playing(&cur, 0.0, false));
}

/// 桌面歌词窗口打开 / 重新显示时读取当前正在播什么。
#[tauri::command]
pub async fn player_snapshot() -> Snapshot {
    current_snapshot()
}

/// 队列增删后更新系统里的「第 N / M 首」。低频，只在队列结构变化时调用。
#[tauri::command]
pub async fn player_queue_meta(app: AppHandle, seq: u64, queue_index: i64, queue_count: u64) {
    let _ = sender(&app);
    if is_current(seq) {
        let _ = send(Command::QueueMeta(seq, queue_index, queue_count));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parse::{Album, Artist, Track};

    fn track() -> Track {
        Track {
            id: "42".into(),
            title: "晴天".into(),
            artists: vec![
                Artist {
                    id: Some("a1".into()),
                    name: "周杰伦".into(),
                },
                Artist {
                    id: None,
                    name: "五月天".into(),
                },
            ],
            album: Some(Album {
                id: "al1".into(),
                title: "叶惠美".into(),
            }),
            cover_url: Some("https://image.tingmall.com/cover.jpg".into()),
            duration_seconds: Some(269.0),
            available: true,
            favorite: false,
        }
    }

    #[test]
    fn now_playing_joins_artists_and_maps_queue_fields() {
        let cur = Current {
            track: track(),
            queue_index: 2,
            queue_count: 9,
            duration: Some(269.0),
        };
        let info = now_playing(&cur, 12.5, true);
        assert_eq!(info.title, "晴天");
        assert_eq!(info.artist, "周杰伦 / 五月天");
        assert_eq!(info.album, "叶惠美");
        assert_eq!(info.duration, Some(269.0));
        assert_eq!(info.position, Some(12.5));
        assert!(info.playing);
        assert_eq!(info.queue_count, Some(9));
        assert_eq!(info.queue_index, Some(2));
        assert_eq!(
            info.cover_url.as_deref(),
            Some("https://image.tingmall.com/cover.jpg")
        );
    }

    #[test]
    fn now_playing_omits_missing_album_cover_and_index() {
        let mut raw = track();
        raw.album = None;
        raw.cover_url = None;
        let cur = Current {
            track: raw,
            queue_index: -1,
            queue_count: 0,
            duration: None,
        };
        let info = now_playing(&cur, 0.0, false);
        assert_eq!(info.album, "");
        assert_eq!(info.cover_url, None);
        assert_eq!(info.queue_count, None);
        assert_eq!(info.queue_index, None);
        assert!(!info.playing);
    }
}
