//! 播放引擎的实验入口（A 方案验证）。
//!
//! 目的只有一个：确认「音源放在 Rust 进程里」之后，系统媒体控制能不能拿到上一首/下一首。
//! 之前音源在 WebView（`<audio>`），Now Playing 的应用身份被 WebKit 的 WebContent 进程占着，
//! 旁路注册的命令永远不显示。这里让同一个进程既出声、又持有 Now Playing。
//!
//! 线上素材用 `stream-download`：后台把响应落到临时文件，对外提供 `Read + Seek`，
//! 所以解码器能边下边解，首播不用等整首下完（Range 重连这些边界它都处理了）。
//!
//! 切歌一律重新打开素材，不缓存已解码的 source——`rodio::Decoder` 会拿走所有权，
//! 缓存一个用过的 source 没法重播；而 `StreamDownload::new_http` 是立即返回的，
//! 重新打开的开销只是「再开一个流」，不影响首播速度。

use std::fs::File;
use std::io::{Read, Seek};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::mpsc::{self, Sender};
use std::sync::{Mutex, OnceLock};
use std::thread;

use serde::Deserialize;
use rodio::Source as _;
use stream_download::storage::temp::TempStorageProvider;
use stream_download::{Settings, StreamDownload};
use tauri::AppHandle;

use crate::media;

/// 一首待播素材：本地路径或 http(s) 直链，二选一由 `source` 判断。
#[derive(Deserialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct TestItem {
    pub source: String,
    #[serde(default)]
    pub title: Option<String>,
    /// 封面地址，可选；下载失败不影响播放，只是控制中心没有图。
    #[serde(default)]
    pub cover: Option<String>,
}

/// 可解码的数据源：本地是文件，线上是 stream-download 的边下边读句柄。
///
/// `dyn Read + Seek` 不行——trait object 里只能有一个非 auto trait，所以包一层 supertrait。
/// std 已为 `Box<R: Read + ?Sized>` 实现 `Read`/`Seek`，这里不用手写转发。
trait AudioSource: Read + Seek {}
impl<T: Read + Seek> AudioSource for T {}
type BoxedSource = Box<dyn AudioSource + Send + Sync>;

enum Command {
    Play(Prepared),
    Resume,
    Pause,
    Toggle,
    /// 跳到指定秒数（系统控制条拖动）
    Seek(f64),
    Stop,
}

/// 已经建好解码器的曲目。切歌时只剩「append 进 Sink」这一步，
/// HTTP 首字节等待和 symphonia 的 format probe 都提前在后台做完了。
struct Prepared {
    title: String,
    index: usize,
    total: usize,
    duration: Option<f64>,
    /// 封面地址，随元数据一起交给系统按 URL 加载。
    cover: Option<String>,
    decoder: rodio::Decoder<BoxedSource>,
}

struct Loaded {
    title: String,
    source: BoxedSource,
    /// 数据总字节数。解码器必须知道它才能向后 seek——`Decoder::new` 拿不到长度时
    /// 会直接判定「不可 seek」，拖进度条就会报 `needs to know the length`。
    byte_len: Option<u64>,
}

/// 测试播放是否正在进行。系统命令只有测试时才理会，正式播放的命令不走这条链路。
static ACTIVE: AtomicBool = AtomicBool::new(false);
/// 当前播放列表（原始描述，切歌时要靠它重新打开素材）与进度。
static ITEMS: Mutex<Vec<TestItem>> = Mutex::new(Vec::new());
static INDEX: AtomicUsize = AtomicUsize::new(0);
/// 提前准备好的下一首。切歌时直接取用，省掉 HTTP 首字节等待和 format probe。
static READY: Mutex<Option<Prepared>> = Mutex::new(None);

/// rodio 的 `OutputStream` 不能跨线程移动，所以音频设备只在一个专用线程里创建并常驻。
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

fn run(rx: mpsc::Receiver<Command>, app: AppHandle) {
    let stream = match rodio::OutputStreamBuilder::open_default_stream() {
        Ok(stream) => stream,
        Err(error) => {
            eprintln!("[audio-test] 打开音频输出失败：{error}");
            return;
        }
    };

    // Sink 的存活本身就是「在播」状态，必须一直持有；换歌时 take 出来 drop 即停止。
    let mut sink: Option<rodio::Sink> = None;

    // 用带超时的 recv：顺带每 500ms 把播放进度推给系统，控制条的进度和时间才会走。
    loop {
        let command = match rx.recv_timeout(std::time::Duration::from_millis(500)) {
            Ok(command) => Some(command),
            Err(mpsc::RecvTimeoutError::Timeout) => None,
            Err(mpsc::RecvTimeoutError::Disconnected) => break,
        };
        match command {
            Some(Command::Play(prepared)) => {
                drop(sink.take());
                let Prepared {
                    title,
                    index,
                    total,
                    duration,
                    cover,
                    decoder,
                } = prepared;
                let next = rodio::Sink::connect_new(stream.mixer());
                next.append(decoder);
                sink = Some(next);
                ACTIVE.store(true, Ordering::Relaxed);
                media::apply_test_track(&app, &title, index, total, duration, cover);
            }
            Some(Command::Resume) => {
                if let Some(current) = sink.as_ref() {
                    current.play();
                    media::set_test_playing(&app, true, current.get_pos().as_secs_f64());
                }
            }
            Some(Command::Pause) => {
                if let Some(current) = sink.as_ref() {
                    media::set_test_playing(&app, false, current.get_pos().as_secs_f64());
                    current.pause();
                }
            }
            Some(Command::Toggle) => {
                if let Some(current) = sink.as_ref() {
                    if current.is_paused() {
                        current.play();
                        media::set_test_playing(&app, true, current.get_pos().as_secs_f64());
                    } else {
                        media::set_test_playing(&app, false, current.get_pos().as_secs_f64());
                        current.pause();
                    }
                }
            }
            Some(Command::Seek(position)) => {
                if let Some(current) = sink.as_ref() {
                    let target = position.max(0.0);
                    if let Err(error) =
                        current.try_seek(std::time::Duration::from_secs_f64(target))
                    {
                        eprintln!("[audio-test] seek 失败：{error}");
                    }
                    media::set_test_position(&app, target, !current.is_paused());
                }
            }
            Some(Command::Stop) => {
                drop(sink.take());
                ACTIVE.store(false, Ordering::Relaxed);
                media::clear_test_track(&app);
            }
            None => {
                // 超时不做任何事：系统按 elapsed + rate 自己推算进度，
                // 频繁 setNowPlayingInfo 反而会让封面（大对象）传不过去。
            }
        }
    }
}

/// 准备素材：本地文件直接打开，线上直链交给 stream-download 边下边读。
async fn load(item: &TestItem) -> Result<Loaded, String> {
    let title = match &item.title {
        Some(title) if !title.trim().is_empty() => title.trim().to_string(),
        _ => guess_title(&item.source),
    };
    if item.source.starts_with("http://") || item.source.starts_with("https://") {
        let url = item
            .source
            .parse::<url::Url>()
            .map_err(|error| format!("音频地址无效：{error}"))?;
        let reader = StreamDownload::new_http(url, TempStorageProvider::new(), Settings::default())
            .await
            .map_err(|error| format!("打开音频流失败：{error}"))?;
        let byte_len = reader.content_length();
        Ok(Loaded {
            title,
            source: Box::new(reader),
            byte_len,
        })
    } else {
        let file = File::open(&item.source).map_err(|error| format!("打开文件失败：{error}"))?;
        let byte_len = file.metadata().ok().map(|meta| meta.len());
        Ok(Loaded {
            title,
            source: Box::new(file),
            byte_len,
        })
    }
}

fn guess_title(source: &str) -> String {
    PathBuf::from(source)
        .file_stem()
        .and_then(|name| name.to_str())
        .unwrap_or("测试音频")
        .to_string()
}

/// 打开素材并建好解码器。format probe 要读头部数据，线上会顺带等一小段下载，
/// 所以这件事要么在后台预取时做，要么在切歌时不可避免地慢一下。
///
/// 解码器的构建是**同步阻塞**的（要等数据、要 probe），必须丢进 `spawn_blocking`：
/// 直接在 async 上下文里跑会把 tokio 的 worker 占住，而 stream-download 的下载任务
/// 也排在同一个 runtime 上——它等数据、数据等 worker，直接卡死不出声。
async fn prepare(item: &TestItem, index: usize, total: usize) -> Result<Prepared, String> {
    let loaded = load(item).await?;
    let cover = item.cover.clone();
    let Loaded {
        title,
        source,
        byte_len,
    } = loaded;

    tokio::task::spawn_blocking(move || {
        let started = std::time::Instant::now();
        // 显式告诉解码器数据总长度，否则它会判定「不可 seek」，拖进度条直接报错。
        let mut builder = rodio::Decoder::builder()
            .with_data(source)
            .with_seekable(true);
        if let Some(len) = byte_len {
            builder = builder.with_byte_len(len);
        }
        let decoder = builder
            .build()
            .map_err(|error| format!("解码失败（{title}）：{error}"))?;
        let duration = decoder.total_duration().map(|value| value.as_secs_f64());
        eprintln!(
            "[audio-test] 解码器就绪：{title}（{:?}）",
            started.elapsed()
        );
        Ok(Prepared {
            title,
            index,
            total,
            duration,
            cover,
            decoder,
        })
    })
    .await
    .map_err(|error| format!("解码线程异常：{error}"))?
}

/// 后台准备下一首，存进 READY。曲目参数变化时旧的自然失效（index 对不上）。
fn prefetch_next(app: &AppHandle, index: usize, total: usize) {
    if total <= 1 {
        return;
    }
    let items = ITEMS.lock().map(|slot| slot.clone()).unwrap_or_default();
    let Some(item) = items.get(index) else {
        return;
    };
    let item = item.clone();
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        match prepare(&item, index, total).await {
            Ok(prepared) => {
                if let Ok(mut slot) = READY.lock() {
                    *slot = Some(prepared);
                }
            }
            Err(error) => eprintln!("[audio-test] 预取下一首失败：{error}"),
        }
        let _ = &app;
    });
}

/// 按相对位移切歌：+1 下一首、-1 上一首，环形。素材在这时重新打开。
pub async fn step_by(app: &AppHandle, delta: i32) -> Result<(), String> {
    let items = ITEMS
        .lock()
        .map_err(|_| "播放列表不可用".to_string())?
        .clone();
    if items.is_empty() {
        return Ok(());
    }
    let total = items.len();
    let current = INDEX.load(Ordering::Relaxed) as i32;
    let next = (((current + delta) % total as i32 + total as i32) % total as i32) as usize;
    INDEX.store(next, Ordering::Relaxed);

    // 预取命中就直接用：省掉这次切歌的 TTFB 与 format probe。
    let cached = READY
        .lock()
        .map(|mut slot| slot.take().filter(|prepared| prepared.index == next))
        .unwrap_or(None);

    let prepared = match cached {
        Some(prepared) => prepared,
        None => {
            let started = std::time::Instant::now();
            let prepared = prepare(&items[next], next, total).await?;
            eprintln!("[audio-test] 临时准备耗时 {:?}", started.elapsed());
            prepared
        }
    };

    let _ = sender(app);
    send(Command::Play(prepared))?;

    // 播起来之后立刻准备再下一首，下次切歌就只剩 append 了。
    if let Some(following) = next_item_index(next, total, 1) {
        prefetch_next(app, following, total);
    }
    Ok(())
}

fn next_item_index(current: usize, total: usize, delta: i32) -> Option<usize> {
    if total == 0 {
        return None;
    }
    let total = total as i32;
    Some((((current as i32 + delta) % total + total) % total) as usize)
}

/// 系统媒体控制发来的命令（验证期用，正式链路已统一转给前端编排，阶段 4 随本文件删除）。
///
/// 返回 true 表示已被测试播放器消化，调用方就不要再转发给前端——
/// 否则系统按钮会同时驱动两个播放器（测试音频和软件里正在放的那首）。
#[allow(dead_code)]
pub fn on_media_command(action: &str, app: &AppHandle, position: Option<f64>) -> bool {
    if !ACTIVE.load(Ordering::Relaxed) {
        return false;
    }
    match action {
        "next" | "previous" => {
            let delta = if action == "next" { 1 } else { -1 };
            let app = app.clone();
            // 切歌要重新打开素材（线上是异步的），不能在命令回调里阻塞主线程。
            tauri::async_runtime::spawn(async move {
                if let Err(error) = step_by(&app, delta).await {
                    eprintln!("[audio-test] 切歌失败：{error}");
                }
            });
        }
        "play" => {
            let _ = send(Command::Resume);
        }
        "pause" => {
            let _ = send(Command::Pause);
        }
        "toggle" => {
            let _ = send(Command::Toggle);
        }
        "seek" => {
            if let Some(seconds) = position {
                let _ = send(Command::Seek(seconds));
            }
        }
        _ => {}
    }
    true
}

/// 用 Rust 的播放引擎播一串素材（本地文件或线上直链），同时把曲目信息推给系统媒体控制。
#[tauri::command]
pub async fn audio_test_play(app: AppHandle, items: Vec<TestItem>) -> Result<(), String> {
    if items.is_empty() {
        return Err("播放列表为空".into());
    }
    if let Ok(mut slot) = ITEMS.lock() {
        *slot = items.clone();
    }
    INDEX.store(0, Ordering::Relaxed);

    let total = items.len();
    let first = prepare(&items[0], 0, total).await?;
    let _ = sender(&app);
    send(Command::Play(first))?;

    // 开播的同时把下一首准备好，之后切歌就不用等 TTFB 和 probe 了。
    if let Some(following) = next_item_index(0, total, 1) {
        prefetch_next(&app, following, total);
    }
    Ok(())
}

#[tauri::command]
pub async fn audio_test_step(app: AppHandle, delta: i32) -> Result<(), String> {
    step_by(&app, delta).await
}

#[tauri::command]
pub fn audio_test_stop() {
    let _ = send(Command::Stop);
}
