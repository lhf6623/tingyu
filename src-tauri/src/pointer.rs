//! 窗口未聚焦时的指针位置补丁（迷你胶囊 / 歌词页共用）。
//!
//! macOS 的 AppKit 只把 mouseMoved 交给 key window，WKWebView 的 tracking area
//! 也是 activeInKeyWindow；所以 app 一失焦，CSS :hover 就不再更新。Tauri 目前
//! 没有暴露 inactive window 的鼠标事件（tauri-apps/tauri#11386），但窗口仍然
//! 能读光标位置：这里只在需要 hover 补丁的界面（迷你条 / 歌词页）失焦时低频
//! 查询，进出窗口各发一次事件。
//!
//! 不抢焦点、不依赖私有 API；代价是失焦期间 20Hz 的本地坐标查询。
//! 查询本身通过 run_on_main_thread 回到主线程：取 NSWindow.frame 属于 AppKit，
//! 不能在后台线程直接碰。
//!
//! 起初以为只有 macOS 需要，Windows 上试着关掉过（2026-12-07 真机对比）：
//! WebView2 失焦后同样不更新 :hover，迷你胶囊换键和歌词页「悬停唤回控制带」
//! 都会失效，所以两个平台都保留这份补丁。

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;
use std::time::Duration;

use tauri::{AppHandle, Emitter, Manager};

const EVENT: &str = "window-pointer";
const MAIN: &str = "main";
const POLL_MS: u64 = 50;

/// 每次 start 递增；旧线程看到代号变化后在下一轮退出，重复 start 不会堆线程。
static WATCH: AtomicU64 = AtomicU64::new(0);

/// 开始监听光标是否落在主窗口内。只在需要 hover 补丁且窗口失焦时由前端调用。
#[tauri::command]
pub fn start_window_pointer_watch(app: AppHandle) {
    let generation = WATCH.fetch_add(1, Ordering::SeqCst) + 1;
    std::thread::spawn(move || {
        let inside = Arc::new(AtomicBool::new(false));
        // 主线程卡住时最多留一个待执行检查，避免 20Hz 的闭包在队列里越积越多。
        let pending = Arc::new(AtomicBool::new(false));
        loop {
            if WATCH.load(Ordering::SeqCst) != generation {
                break;
            }
            if pending.swap(true, Ordering::SeqCst) {
                std::thread::sleep(Duration::from_millis(POLL_MS));
                continue;
            }

            let handle = app.clone();
            let task_inside = Arc::clone(&inside);
            let task_pending = Arc::clone(&pending);
            let scheduled = app.run_on_main_thread(move || {
                if WATCH.load(Ordering::SeqCst) != generation {
                    task_pending.store(false, Ordering::SeqCst);
                    return;
                }
                let Some(window) = handle.get_webview_window(MAIN) else {
                    task_pending.store(false, Ordering::SeqCst);
                    return;
                };
                let next = contains_cursor(&window);
                if task_inside.swap(next, Ordering::SeqCst) != next {
                    let _ = handle.emit(EVENT, next);
                }
                task_pending.store(false, Ordering::SeqCst);
            });
            if scheduled.is_err() {
                pending.store(false, Ordering::SeqCst);
                break;
            }
            std::thread::sleep(Duration::from_millis(POLL_MS));
        }
    });
}

/// 停止监听（窗口重新聚焦、迷你条/歌词页关闭、组件卸载都会走这里）。
#[tauri::command]
pub fn stop_window_pointer_watch(app: AppHandle) {
    WATCH.fetch_add(1, Ordering::SeqCst);
    let _ = app.emit(EVENT, false);
}

/// 判断光标是否在窗口内。
///
/// macOS 必须在原生坐标里比：Tao 的 cursor_position 会用「主屏缩放比」把全局
/// 逻辑坐标转成物理坐标，混合 DPI 的多屏下和窗口位置对不上（实测 300×64 的
/// 胶囊在 1x 屏上，光标坐标被乘了主屏的 2x）。NSWindow.frame 与
/// NSEvent.mouseLocation 都是同一套屏幕逻辑坐标（左下原点），可以直接比。
#[cfg(target_os = "macos")]
fn contains_cursor<R: tauri::Runtime>(window: &tauri::WebviewWindow<R>) -> bool {
    use objc2::msg_send;
    use objc2::runtime::{AnyClass, AnyObject};
    use objc2_foundation::{NSPoint, NSRect};

    if !window.is_visible().unwrap_or(false) {
        return false;
    }
    let Ok(ns_window) = window.ns_window() else {
        return false;
    };
    let ns_window = ns_window as *mut AnyObject;
    let frame: NSRect = unsafe { msg_send![ns_window, frame] };
    let Some(event_class) = AnyClass::get(c"NSEvent") else {
        return false;
    };
    let mouse: NSPoint = unsafe { msg_send![event_class, mouseLocation] };
    mouse.x >= frame.origin.x
        && mouse.x < frame.origin.x + frame.size.width
        && mouse.y >= frame.origin.y
        && mouse.y < frame.origin.y + frame.size.height
}

/// Windows / Linux 上 Tao 的 cursor_position 与 outer_position 同一套坐标。
#[cfg(not(target_os = "macos"))]
fn contains_cursor<R: tauri::Runtime>(window: &tauri::WebviewWindow<R>) -> bool {
    if !window.is_visible().unwrap_or(false) {
        return false;
    }
    let (Ok(cursor), Ok(origin), Ok(size)) = (
        window.cursor_position(),
        window.outer_position(),
        window.outer_size(),
    ) else {
        return false;
    };
    let left = origin.x as f64;
    let top = origin.y as f64;
    cursor.x >= left
        && cursor.x < left + size.width as f64
        && cursor.y >= top
        && cursor.y < top + size.height as f64
}
