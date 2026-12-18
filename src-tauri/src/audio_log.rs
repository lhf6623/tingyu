//! 播放诊断日志：异步写盘，只记录音频链路的时间线和缓冲状态。
//!
//! 目的：偶发卡顿无法在开发机上稳定复现时，用户听到卡顿后点「标记卡顿」，隔天把
//! `audio.log` / `audio.old.log` 发回来即可按时间戳定位。日志不含登录凭据、音频直链或
//! 歌词正文；只有曲目 id / 标题、事件、位置和缓冲计数。
//!
//! 写盘在独立线程完成：声卡回调里的热路径事件（缓冲欠载、取块间隔异常）只做一次
//! `try_send`，绝不碰文件系统 / 控制台，避免日志反过来加重卡顿。

use std::fmt;
use std::fs::{self, File, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, SyncSender};
use std::sync::OnceLock;
use std::thread;
use std::time::Instant;

use chrono::Local;
use tauri::{AppHandle, Manager};

const FILE_NAME: &str = "audio.log";
const OLD_FILE_NAME: &str = "audio.old.log";
/// 单文件上限；写满后当前文件改名为 audio.old.log，旧的一份覆盖。
const MAX_LOG_BYTES: u64 = 2 * 1024 * 1024;
const QUEUE_CAPACITY: usize = 2048;

static SENDER: OnceLock<SyncSender<Item>> = OnceLock::new();
static START: OnceLock<Instant> = OnceLock::new();

/// 声卡回调 / 解码线程发出的结构化事件（不预格式化，避免在回调里分配大字符串）。
pub enum HotEvent {
    /// 内存队列耗尽：回调开始补静音。
    UnderrunStart {
        seq: u64,
        buffered_ms: u64,
        capacity_ms: u64,
        episodes: u64,
    },
    /// 生产者重新填上数据：一次欠载结束。`zero_ms` 是按输出采样率折算的补静音时长。
    UnderrunEnd {
        seq: u64,
        zero_samples: u64,
        zero_ms: f64,
        total_samples: u64,
    },
    /// 两次从预解码队列取块的间隔明显长于预期。播放中可反映声卡回调被拖延；
    /// 暂停后恢复 / 拖动 seek 也会出现，需要结合同时间的播放控制事件判断。
    PullGap {
        seq: u64,
        gap_ms: u64,
        expected_ms: u64,
        buffered_ms: u64,
    },
    /// 连续欠载超过上限，消费端决定结束当前 Source、让前端自动下一首。
    UnderrunGiveUp {
        seq: u64,
        stalled_ms: u64,
    },
}

enum Item {
    Line {
        scope: &'static str,
        message: String,
    },
    Hot(HotEvent),
}

/// 日志目录：%LOCALAPPDATA%\com.hf.music.desktop\logs（macOS 为应用 Local Data 下的 logs）。
pub fn log_dir(app: &AppHandle) -> PathBuf {
    app.path()
        .app_local_data_dir()
        .map(|dir| dir.join("logs"))
        .unwrap_or_else(|_| std::env::temp_dir().join("tingyu-logs"))
}

/// 在应用 setup 阶段调用一次；此后 `line` / `hot` 全局可用。
pub fn init(app: &AppHandle) {
    if SENDER.get().is_some() {
        return;
    }
    let dir = log_dir(app);
    let _ = fs::create_dir_all(&dir);
    let (tx, rx) = mpsc::sync_channel(QUEUE_CAPACITY);
    let spawned = thread::Builder::new()
        .name("tingyu-audio-log".into())
        .spawn(move || writer_loop(rx, dir));
    if spawned.is_ok() {
        let _ = START.set(Instant::now());
        let _ = SENDER.set(tx);
        line(
            "session",
            format_args!(
                "听屿 {} pid={} 音频诊断日志启动",
                env!("CARGO_PKG_VERSION"),
                std::process::id()
            ),
        );
    }
}

/// 普通事件：可在任意非实时线程调用。队列满时丢弃，不阻塞调用者。
pub fn line(scope: &'static str, args: fmt::Arguments<'_>) {
    let message = args.to_string();
    if let Some(sender) = SENDER.get() {
        let _ = sender.try_send(Item::Line { scope, message });
    } else {
        // 日志模块初始化前的极早期日志，兜底到 stderr。
        eprintln!("[{scope}] {message}");
    }
}

/// 热路径事件：只做一次无锁/有界 try_send，不做格式化、不等待磁盘。
pub fn hot(event: HotEvent) {
    if let Some(sender) = SENDER.get() {
        let _ = sender.try_send(Item::Hot(event));
    }
}

fn writer_loop(rx: mpsc::Receiver<Item>, dir: PathBuf) {
    let path = dir.join(FILE_NAME);
    if fs::metadata(&path)
        .map(|meta| meta.len() >= MAX_LOG_BYTES)
        .unwrap_or(false)
    {
        rotate(&dir);
    }
    let mut file = open_log(&path);
    let mut size = file
        .as_ref()
        .and_then(|handle| handle.metadata().ok())
        .map(|meta| meta.len())
        .unwrap_or(0);
    let start = *START.get_or_init(Instant::now);

    while let Ok(item) = rx.recv() {
        let line = render(item, start);
        if file.is_none() {
            file = open_log(&path);
            size = file
                .as_ref()
                .and_then(|handle| handle.metadata().ok())
                .map(|meta| meta.len())
                .unwrap_or(0);
        }
        let mut written = false;
        if let Some(handle) = file.as_mut() {
            if writeln!(handle, "{line}").is_ok() {
                let _ = handle.flush();
                size = size.saturating_add(line.len() as u64 + 1);
                written = true;
            } else {
                file = None;
            }
        }
        if !written {
            eprintln!("[audio-log] {line}");
        }
        if size >= MAX_LOG_BYTES {
            // 先关掉句柄再改名；Windows 不允许重命名仍被打开的文件。
            file = None;
            rotate(&dir);
            size = 0;
        }
    }
}

fn open_log(path: &Path) -> Option<File> {
    OpenOptions::new().create(true).append(true).open(path).ok()
}

fn rotate(dir: &Path) {
    let current = dir.join(FILE_NAME);
    let old = dir.join(OLD_FILE_NAME);
    if !current.exists() {
        return;
    }
    let _ = fs::remove_file(&old);
    let _ = fs::rename(&current, &old);
}

fn render(item: Item, start: Instant) -> String {
    let now = Local::now();
    let prefix = format!(
        "{} [+{:.3}s]",
        now.format("%Y-%m-%d %H:%M:%S%.3f %:z"),
        start.elapsed().as_secs_f64()
    );
    match item {
        Item::Line { scope, message } => format!("{prefix} [{scope}] {message}"),
        Item::Hot(HotEvent::UnderrunStart {
            seq,
            buffered_ms,
            capacity_ms,
            episodes,
        }) => format!(
            "{prefix} [prefetch] seq={seq} 欠载开始：内存队列为空，buffered={buffered_ms}ms capacity={capacity_ms}ms episodes={episodes}"
        ),
        Item::Hot(HotEvent::UnderrunEnd {
            seq,
            zero_samples,
            zero_ms,
            total_samples,
        }) => format!(
            "{prefix} [prefetch] seq={seq} 欠载结束：本次补静音 {zero_ms:.1}ms（{zero_samples} 采样），累计欠载采样={total_samples}"
        ),
        Item::Hot(HotEvent::PullGap {
            seq,
            gap_ms,
            expected_ms,
            buffered_ms,
        }) => format!(
            "{prefix} [prefetch] seq={seq} 取块间隔变长：gap={gap_ms}ms 预期≈{expected_ms}ms buffered={buffered_ms}ms（暂停/seek 后正常；连续播放中出现说明回调被拖延）"
        ),
        Item::Hot(HotEvent::UnderrunGiveUp { seq, stalled_ms }) => format!(
            "{prefix} [prefetch] seq={seq} 欠载超时：连续补静音 {stalled_ms}ms 仍无新数据，结束本曲并自动下一首"
        ),
    }
}

/// 打开日志目录，方便用户把 audio.log / audio.old.log 发给开发者。
#[tauri::command]
pub fn open_audio_log_folder(app: AppHandle) -> Result<String, String> {
    let dir = log_dir(&app);
    fs::create_dir_all(&dir).map_err(|error| format!("创建日志目录失败：{error}"))?;
    let path_text = dir.to_string_lossy().to_string();
    #[cfg(target_os = "windows")]
    {
        std::process::Command::new("explorer")
            .arg(&dir)
            .spawn()
            .map_err(|error| format!("打开日志目录失败：{error}"))?;
    }
    #[cfg(target_os = "macos")]
    {
        std::process::Command::new("open")
            .arg(&dir)
            .spawn()
            .map_err(|error| format!("打开日志目录失败：{error}"))?;
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        std::process::Command::new("xdg-open")
            .arg(&dir)
            .spawn()
            .map_err(|error| format!("打开日志目录失败：{error}"))?;
    }
    Ok(path_text)
}

/// 用户点「标记卡顿」：把当前时间、曲目和播放进度写进同一条时间线。
#[tauri::command]
pub async fn mark_audio_stutter() {
    let snapshot = crate::player::player_snapshot().await;
    let title = snapshot
        .track
        .as_ref()
        .map(|track| track.title.as_str())
        .unwrap_or("-");
    let track_id = snapshot
        .track
        .as_ref()
        .map(|track| track.id.as_str())
        .unwrap_or("-");
    line(
        "mark",
        format_args!(
            ">>> 用户标记卡顿 seq={} track={title:?} id={track_id} position={:.3}s playing={} buffering={}",
            snapshot.seq, snapshot.position, snapshot.playing, snapshot.buffering
        ),
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn writer_persists_hot_events_and_rotates_an_oversized_log() {
        let dir = std::env::temp_dir().join(format!(
            "tingyu-audio-log-test-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir_all(&dir).unwrap();
        // 旧日志已到上限：writer 启动时应先把它轮转成 audio.old.log，再写新的 audio.log。
        fs::write(dir.join(FILE_NAME), vec![b'x'; MAX_LOG_BYTES as usize]).unwrap();

        let (tx, rx) = mpsc::sync_channel(16);
        let worker_dir = dir.clone();
        let handle = thread::spawn(move || writer_loop(rx, worker_dir));
        tx.send(Item::Line {
            scope: "test",
            message: "第 1 首开始播放".into(),
        })
        .unwrap();
        tx.send(Item::Hot(HotEvent::UnderrunStart {
            seq: 7,
            buffered_ms: 0,
            capacity_ms: 8000,
            episodes: 1,
        }))
        .unwrap();
        drop(tx);
        handle.join().unwrap();

        let current = fs::read_to_string(dir.join(FILE_NAME)).unwrap();
        assert!(current.contains("[test] 第 1 首开始播放"), "{current}");
        assert!(
            current.contains("[prefetch] seq=7 欠载开始"),
            "热路径事件应落盘：{current}"
        );
        assert_eq!(
            fs::metadata(dir.join(OLD_FILE_NAME)).unwrap().len(),
            MAX_LOG_BYTES,
            "旧日志应被完整保留为 audio.old.log"
        );
        let _ = fs::remove_dir_all(&dir);
    }
}
