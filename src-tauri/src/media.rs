//! 系统媒体控制（macOS 控制中心 / 媒体键）与 Windows 任务栏状态同步。
//!
//! 历史结论（见 .workbuddy/memory/2026-11-29.md）：WKWebView 里的 `<audio>` 出声时，
//! 控制中心的按钮集 / 封面 / 标题全归 WebKit 的 Now Playing 会话；Rust 旁路注册
//! `MPRemoteCommandCenter` 命令、写 `MPNowPlayingInfoCenter` 都进不了 UI（实测
//! `enabled=true`，界面仍只有 15 秒跳转）。所以正式链路把音源也搬到 Rust（`player.rs`），
//! 出声与 Now Playing 同进程，这里才能完整接管。
//!
//! 前端只负责队列编排与界面：不创建 `<audio>`、不碰 `navigator.mediaSession`；
//! 曲目信息由 player.rs 在换歌 / 播放 / 暂停 / seek / 队列增删时调本模块写入。
//! 进度靠 elapsed + rate 让系统自推算，绝不每 500ms 重设——XPC 传大对象会把封面挤掉。
//!
//! Windows 暂未接入 SMTC；任务栏按钮的悬停提示取窗口标题（当前曲「歌名 - 歌手」），
//! 播放 / 暂停则用应用图标右下角的叠加角标表示（ITaskbarList3::SetOverlayIcon），
//! 不依赖系统媒体卡片，也不用状态文字占任务栏按钮的宽度。

use serde::Deserialize;
use std::sync::Mutex;
use tauri::Manager;

/// 前端监听的事件名。payload 形如 `{"action":"next"}` / `{"action":"seek","position":42.5}`。
/// 只被下方 macOS 的 `imp` 模块使用；其他平台编译时不参与，避免 dead_code 误报。
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
pub const MEDIA_COMMAND_EVENT: &str = "media-command";

/// 当前曲目信息。由播放引擎组装，字段对齐前端 Track，空值一律省略。
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
#[derive(Deserialize, Clone, Debug, Default)]
#[serde(rename_all = "camelCase")]
pub struct NowPlaying {
    pub title: String,
    #[serde(default)]
    pub artist: String,
    #[serde(default)]
    pub album: String,
    #[serde(default)]
    pub duration: Option<f64>,
    #[serde(default)]
    pub position: Option<f64>,
    #[serde(default)]
    pub playing: bool,
    /// 队列里的位置与总数。系统没有「可展开的播放列表」这种 UI（那是 Apple Music
    /// 自己的界面），第三方应用能提供的只有这份「第几首 / 共几首」的元数据。
    #[serde(default)]
    pub queue_count: Option<u64>,
    #[serde(default)]
    pub queue_index: Option<u64>,
    /// 封面地址。由 media.rs 在后台下载、主线程解码后包成 MPMediaItemArtwork；
    /// 系统只认图片对象，不会再按 URL 自己加载。
    #[serde(default)]
    pub cover_url: Option<String>,
}

#[cfg(target_os = "macos")]
pub fn install(app: tauri::AppHandle) {
    imp::install(app);
}

#[cfg(not(target_os = "macos"))]
pub fn install(_app: tauri::AppHandle) {}

/// 无当前曲时的窗口标题，与 tauri.conf.json 的 `app.windows[0].title` 一致。
const APP_TITLE: &str = "听屿";

/// 任务栏按钮标签（即窗口标题）：当前曲「歌名 - 歌手」；缺歌手时只留歌名，
/// 没有曲目时退回应用名。播放 / 暂停状态不写进标题，由任务栏角标表示。
fn window_title_for(info: &NowPlaying) -> String {
    let title = info.title.trim();
    if title.is_empty() {
        return APP_TITLE.to_string();
    }
    let artist = info.artist.trim();
    if artist.is_empty() {
        title.to_string()
    } else {
        format!("{title} - {artist}")
    }
}

/// 任务栏状态同步用到的当前曲目。暂停 / 恢复只改 playing、不重发 set_track，
/// 所以 set_position 要靠这份记录刷新角标。
static CURRENT_INFO: Mutex<Option<NowPlaying>> = Mutex::new(None);

/// 同步主窗口标题。Windows 任务栏按钮的标签 / 悬停提示取的就是窗口标题；
/// 只在换歌、暂停 / 恢复、恢复现场、停播时调用，不跟着进度 tick 反复设置。
fn set_window_title(app: &tauri::AppHandle, title: &str) {
    let Some(window) = app.get_webview_window("main") else {
        return;
    };
    if window.title().ok().as_deref() == Some(title) {
        return;
    }
    let _ = window.set_title(title);
}

/// 更新 Windows 任务栏角标：`Some(true)` 播放中、`Some(false)` 已暂停、`None` 清除。
/// 其它平台没有 SetOverlayIcon，空实现。
#[cfg(target_os = "windows")]
fn set_taskbar_overlay(app: &tauri::AppHandle, playing: Option<bool>) {
    let Some(window) = app.get_webview_window("main") else {
        return;
    };
    let bytes: &'static [u8] = match playing {
        Some(true) => include_bytes!("../icons/taskbar-play.png"),
        Some(false) => include_bytes!("../icons/taskbar-pause.png"),
        None => {
            let _ = window.set_overlay_icon(None);
            return;
        }
    };
    match tauri::image::Image::from_bytes(bytes) {
        Ok(icon) => {
            if let Err(error) = window.set_overlay_icon(Some(icon)) {
                eprintln!("[taskbar] 设置播放状态角标失败：{error}");
            }
        }
        Err(error) => eprintln!("[taskbar] 角标图片解码失败：{error}"),
    }
}

#[cfg(not(target_os = "windows"))]
fn set_taskbar_overlay(_app: &tauri::AppHandle, _playing: Option<bool>) {}

/// 换歌 / 队列变化时调用：整份重设 nowPlayingInfo，并同步任务栏上的窗口标题与状态角标。
pub(crate) fn set_track(app: &tauri::AppHandle, info: NowPlaying) {
    set_window_title(app, &window_title_for(&info));
    set_taskbar_overlay(app, Some(info.playing));
    if let Ok(mut guard) = CURRENT_INFO.lock() {
        *guard = Some(info.clone());
    }
    #[cfg(target_os = "macos")]
    imp::apply(app, info);
    #[cfg(not(target_os = "macos"))]
    let _ = info;
}

/// 播放 / 暂停 / seek 时给系统一个准确锚点，之后由 elapsed + rate 自己推算进度。
pub(crate) fn set_position(app: &tauri::AppHandle, position: f64, playing: bool) {
    // 暂停 / 恢复要换角标；seek 时状态不变，set_window_title 会提前返回。
    let title = match CURRENT_INFO.lock() {
        Ok(mut guard) => guard.as_mut().map(|info| {
            info.playing = playing;
            window_title_for(info)
        }),
        Err(_) => None,
    };
    if let Some(title) = title {
        set_window_title(app, &title);
        set_taskbar_overlay(app, Some(playing));
    }
    #[cfg(target_os = "macos")]
    imp::apply_position(app, position, playing);
    #[cfg(not(target_os = "macos"))]
    let _ = position;
}

/// 停止 / 清空队列时把系统里的曲目撤掉。
pub(crate) fn clear_info(app: &tauri::AppHandle) {
    set_window_title(app, APP_TITLE);
    set_taskbar_overlay(app, None);
    if let Ok(mut guard) = CURRENT_INFO.lock() {
        *guard = None;
    }
    #[cfg(target_os = "macos")]
    imp::clear(app);
}

#[cfg(target_os = "macos")]
mod imp {
    use std::cell::RefCell;
    use std::collections::{HashMap, HashSet};
    use std::sync::{Mutex, OnceLock};
    use std::time::Duration;

    use block2::RcBlock;
    use objc2::msg_send;
    use objc2::rc::Retained;
    use objc2::runtime::{AnyClass, AnyObject, Bool};
    use objc2_foundation::{NSData, NSNumber, NSString};
    use serde_json::json;
    use tauri::{AppHandle, Emitter};

    use crate::parse::is_safe_resource_url;

    use super::{NowPlaying, MEDIA_COMMAND_EVENT};

    // MediaPlayer.framework 没有 objc2 官方绑定，直接链接框架再按 selector 调用。
    #[link(name = "MediaPlayer", kind = "framework")]
    extern "C" {}

    // `addTargetWithHandler:` 返回的 token 一旦释放，handler 就会从命令上摘掉。
    // 注册发生在主线程，所以用主线程 TLS 持有（`Retained<AnyObject>` 不是 `Sync`）。
    thread_local! {
        static TOKENS: RefCell<Vec<Retained<AnyObject>>> = const { RefCell::new(Vec::new()) };
        /// 按 URL 缓存已构建的 MPMediaItemArtwork。播放 / 暂停 / seek 都会重设
        /// nowPlayingInfo，命中缓存就不用再解码一次。
        static ARTWORK_CACHE: RefCell<HashMap<String, Retained<AnyObject>>> =
            RefCell::new(HashMap::new());
    }

    /// 最近一次推给系统的曲目，进度更新时在它的基础上改 elapsed。
    static LAST: Mutex<Option<NowPlaying>> = Mutex::new(None);
    /// 正在后台下载的封面 URL，用来去重：同一张图只拉一次。
    static ARTWORK_INFLIGHT: OnceLock<Mutex<HashSet<String>>> = OnceLock::new();
    /// 封面下载专用客户端。超时压到 5 秒：封面只是装饰，不能拖住任何东西。
    static ARTWORK_CLIENT: OnceLock<reqwest::Client> = OnceLock::new();

    fn inflight() -> &'static Mutex<HashSet<String>> {
        ARTWORK_INFLIGHT.get_or_init(|| Mutex::new(HashSet::new()))
    }

    fn artwork_client() -> &'static reqwest::Client {
        ARTWORK_CLIENT.get_or_init(|| {
            reqwest::Client::builder()
                .timeout(Duration::from_secs(5))
                // 和封面取色一样不跟随重定向：白名单只覆盖首跳地址。
                .redirect(reqwest::redirect::Policy::none())
                .user_agent("Mozilla/5.0 (Windows NT 10.0; Win64; x64)")
                .build()
                .unwrap_or_else(|_| reqwest::Client::new())
        })
    }

    pub fn install(app: AppHandle) {
        let _ = app.clone().run_on_main_thread(move || unsafe { register(app) });
    }

    pub fn apply(app: &AppHandle, info: NowPlaying) {
        if let Ok(mut guard) = LAST.lock() {
            *guard = Some(info.clone());
        }
        let main = app.clone();
        // 换歌才允许发起封面下载；暂停 / seek 只读缓存，避免坏图被反复重拉。
        let _ = app.run_on_main_thread(move || unsafe { set_info(&main, &info, true) });
    }

    pub fn apply_position(app: &AppHandle, position: f64, playing: bool) {
        if let Ok(mut guard) = LAST.lock() {
            if let Some(info) = guard.as_mut() {
                info.position = Some(position);
                info.playing = playing;
            }
        }
        let main = app.clone();
        let _ = app.run_on_main_thread(move || unsafe {
            if let Some(info) = LAST.lock().ok().and_then(|guard| guard.clone()) {
                set_info(&main, &info, false);
            }
        });
    }

    pub fn clear(app: &AppHandle) {
        if let Ok(mut guard) = LAST.lock() {
            *guard = None;
        }
        let _ = app.run_on_main_thread(|| unsafe { clear_info() });
    }

    unsafe fn register(app: AppHandle) {
        let Some(center) = commands_center() else {
            eprintln!("[media] 系统缺少 MPRemoteCommandCenter");
            return;
        };
        let play: *mut AnyObject = msg_send![center, playCommand];
        let pause: *mut AnyObject = msg_send![center, pauseCommand];
        let toggle: *mut AnyObject = msg_send![center, togglePlayPauseCommand];
        let next: *mut AnyObject = msg_send![center, nextTrackCommand];
        let previous: *mut AnyObject = msg_send![center, previousTrackCommand];
        let seek: *mut AnyObject = msg_send![center, changePlaybackPositionCommand];

        bind(play, app.clone(), "play");
        bind(pause, app.clone(), "pause");
        bind(toggle, app.clone(), "toggle");
        bind(next, app.clone(), "next");
        bind(previous, app.clone(), "previous");
        bind_seek(seek, app);
    }

    unsafe fn commands_center() -> Option<*mut AnyObject> {
        let cls = AnyClass::get(c"MPRemoteCommandCenter")?;
        let center: *mut AnyObject = msg_send![cls, sharedCommandCenter];
        (!center.is_null()).then_some(center)
    }

    unsafe fn bind(command: *mut AnyObject, app: AppHandle, action: &'static str) {
        if command.is_null() {
            return;
        }
        let handler = RcBlock::new(move |_event: *mut AnyObject| -> isize {
            // 前端是唯一编排者：控制中心、托盘、UI 三个入口汇到同一组函数，
            // 切歌 / 暂停 / seek 才会和队列、歌词、播放历史上报保持一致。
            let _ = app.emit(MEDIA_COMMAND_EVENT, json!({ "action": action }));
            0 // MPRemoteCommandHandlerStatusSuccess
        });
        attach(command, &handler, action);
    }

    /// 拖动进度条的命令要带目标位置（秒）。
    unsafe fn bind_seek(command: *mut AnyObject, app: AppHandle) {
        if command.is_null() {
            return;
        }
        let handler = RcBlock::new(move |event: *mut AnyObject| -> isize {
            let position: f64 = msg_send![event, positionTime];
            let _ = app.emit(
                MEDIA_COMMAND_EVENT,
                json!({ "action": "seek", "position": position }),
            );
            0
        });
        attach(command, &handler, "seek");
    }

    unsafe fn attach(
        command: *mut AnyObject,
        handler: &RcBlock<dyn Fn(*mut AnyObject) -> isize>,
        label: &str,
    ) {
        let token: *mut AnyObject = msg_send![command, addTargetWithHandler: &**handler];
        match Retained::retain(token) {
            Some(token) => TOKENS.with(|tokens| tokens.borrow_mut().push(token)),
            None => eprintln!("[media] {label} handler 注册失败"),
        }
        let _: () = msg_send![command, setEnabled: Bool::YES];
        let enabled: Bool = msg_send![command, isEnabled];
        eprintln!("[media] {label} 命令已注册：enabled={}", enabled.as_bool());
    }

    /// nowPlayingInfo 的键名来自 MPMediaItemProperty* / MPNowPlayingInfoProperty*。
    const K_TITLE: &str = "title";
    const K_ARTIST: &str = "artist";
    const K_ALBUM: &str = "albumTitle";
    const K_DURATION: &str = "playbackDuration";
    const K_ELAPSED: &str = "MPNowPlayingInfoPropertyElapsedPlaybackTime";
    const K_RATE: &str = "MPNowPlayingInfoPropertyPlaybackRate";
    const K_MEDIA_TYPE: &str = "MPNowPlayingInfoPropertyMediaType";
    const K_QUEUE_COUNT: &str = "MPNowPlayingInfoPropertyPlaybackQueueCount";
    const K_QUEUE_INDEX: &str = "MPNowPlayingInfoPropertyPlaybackQueueIndex";
    /// 这里必须写常量的「值」，不是常量的「名」：`MPMediaItemPropertyArtwork` 的实际值是
    /// `@"artwork"`（`swift -e 'import MediaPlayer; print(MPMediaItemPropertyArtwork)'` 可验证）。
    /// 其余 MPMediaItemProperty* 的值恰好等于名字（title / artist / albumTitle / playbackDuration），
    /// 所有 MPNowPlayingInfoProperty* 的值也等于名字，只有 artwork 是例外——照抄常量名会写进一个
    /// 系统不认识的键，封面对象做得再对也不会显示。
    const K_ARTWORK: &str = "artwork";

    unsafe fn set_info(app: &AppHandle, info: &NowPlaying, allow_fetch: bool) {
        let Some(dict_cls) = AnyClass::get(c"NSMutableDictionary") else {
            return;
        };
        let Some(center_cls) = AnyClass::get(c"MPNowPlayingInfoCenter") else {
            return;
        };
        let center: *mut AnyObject = msg_send![center_cls, defaultCenter];
        if center.is_null() {
            return;
        }

        // 每次新建字典，并把系统当前的值复制进来再覆盖需要的键。
        // 不要复用同一个字典对象反复 set：那样系统可能不会重新解析其中的封面。
        let dict: *mut AnyObject = msg_send![dict_cls, dictionary];
        let previous: *mut AnyObject = msg_send![center, nowPlayingInfo];
        if !previous.is_null() {
            let _: () = msg_send![dict, addEntriesFromDictionary: previous];
        }

        put_string(dict, K_TITLE, &info.title);
        put_string(dict, K_ARTIST, &info.artist);
        put_string(dict, K_ALBUM, &info.album);
        if let Some(duration) = info.duration.filter(|value| *value > 0.0) {
            put_number(dict, K_DURATION, duration);
        }
        put_number(dict, K_ELAPSED, info.position.unwrap_or(0.0).max(0.0));
        // 1.0 表示正在前进、0.0 表示暂停：控制条的进度靠它推算。
        put_number(dict, K_RATE, if info.playing { 1.0 } else { 0.0 });
        // 1 == MPNowPlayingInfoMediaTypeAudio
        put_number(dict, K_MEDIA_TYPE, 1.0);
        if let Some(count) = info.queue_count.filter(|value| *value > 0) {
            put_number(dict, K_QUEUE_COUNT, count as f64);
        }
        if let Some(index) = info.queue_index {
            put_number(dict, K_QUEUE_INDEX, index as f64);
        }
        // 封面只查内存缓存：未命中就后台拉、本次先清掉旧图。
        // 主线程绝不碰网络——以前这里同步下载，把暂停/切歌/事件派发全堵在一条队列上。
        let key = NSString::from_str(K_ARTWORK);
        match info.cover_url.as_deref() {
            Some(url) => match artwork_from_url(app, url, allow_fetch) {
                Some(artwork) => {
                    let _: () = msg_send![dict, setObject: &*artwork, forKey: &*key];
                }
                None => {
                    // 复制了系统旧字典，不清掉就会一直显示上一首的封面。
                    let _: () = msg_send![dict, removeObjectForKey: &*key];
                }
            },
            None => {
                let _: () = msg_send![dict, removeObjectForKey: &*key];
            }
        }

        let _: () = msg_send![center, setNowPlayingInfo: dict];
        // MPNowPlayingPlaybackState: 1 = playing, 2 = paused, 3 = stopped
        let state: u64 = if info.playing { 1 } else { 2 };
        let _: () = msg_send![center, setPlaybackState: state];
    }

    /// 取封面：只查主线程缓存；未命中且允许取图时发起一次后台下载，立刻返回。
    ///
    /// 旧实现在这里用 `NSImage initWithContentsOfURL:` 同步下载，而它跑在主线程：
    /// 换歌时主线程被网络请求占住，所有同步 command 与事件派发只能排队。
    /// 现在下载在 tokio 后台，解码虽然仍在主线程，但只读内存字节，不再有 I/O。
    unsafe fn artwork_from_url(
        app: &AppHandle,
        url: &str,
        allow_fetch: bool,
    ) -> Option<Retained<AnyObject>> {
        if let Some(cached) = ARTWORK_CACHE.with(|cache| cache.borrow().get(url).cloned()) {
            return Some(cached);
        }
        if allow_fetch {
            prefetch_artwork(app, url);
        }
        None
    }

    /// 后台拉封面；完成后回到主线程解码并按 URL 缓存。
    ///
    /// 解码结果对「已经不是当前那一首」的 URL 也保留：用户来回切歌时可以直接命中。
    /// 只有仍是当前曲目时才额外重写一次 nowPlayingInfo。
    fn prefetch_artwork(app: &AppHandle, url: &str) {
        if !is_safe_resource_url(url) {
            return;
        }
        {
            let Ok(mut guard) = inflight().lock() else {
                return;
            };
            if !guard.insert(url.to_string()) {
                return;
            }
        }
        eprintln!("[media] 封面后台加载：{url}");
        let app = app.clone();
        let url = url.to_string();
        tauri::async_runtime::spawn(async move {
            let Some(bytes) = fetch_artwork_bytes(&url).await else {
                if let Ok(mut guard) = inflight().lock() {
                    guard.remove(&url);
                }
                eprintln!("[media] 封面后台加载失败：{url}");
                return;
            };
            let main_app = app.clone();
            let current_url = url.clone();
            let dispatched = app.run_on_main_thread(move || unsafe {
                let artwork = artwork_from_bytes(&current_url, &bytes);
                if let Ok(mut guard) = inflight().lock() {
                    guard.remove(&current_url);
                }
                if artwork.is_none() {
                    return;
                }
                let still_current = LAST
                    .lock()
                    .ok()
                    .and_then(|guard| guard.as_ref().and_then(|info| info.cover_url.clone()))
                    .is_some_and(|current| current == current_url);
                if !still_current {
                    return;
                }
                if let Some(info) = LAST.lock().ok().and_then(|guard| guard.clone()) {
                    set_info(&main_app, &info, false);
                }
            });
            if dispatched.is_err() {
                // 主线程不可用（应用退出中）：清掉在途标记，别留下永远 retry 不了的状态。
                if let Ok(mut guard) = inflight().lock() {
                    guard.remove(&url);
                }
            }
        });
    }

    async fn fetch_artwork_bytes(url: &str) -> Option<Vec<u8>> {
        const MAX_BYTES: usize = 12 * 1024 * 1024;
        let response = artwork_client()
            .get(url)
            .header("accept", "image/*")
            .send()
            .await
            .ok()?;
        if !response.status().is_success() {
            return None;
        }
        if response
            .content_length()
            .is_some_and(|len| len as usize > MAX_BYTES)
        {
            return None;
        }
        let bytes = response.bytes().await.ok()?;
        (bytes.len() <= MAX_BYTES).then(|| bytes.to_vec())
    }

    /// 主线程：内存字节 → NSImage → MPMediaItemArtwork，并按 URL 缓存。
    unsafe fn artwork_from_bytes(url: &str, bytes: &[u8]) -> Option<Retained<AnyObject>> {
        let data = NSData::with_bytes(bytes);
        let image_cls = AnyClass::get(c"NSImage")?;
        let alloc: *mut AnyObject = msg_send![image_cls, alloc];
        let image: *mut AnyObject = msg_send![alloc, initWithData: &*data];
        let image = Retained::from_raw(image)?;
        let size: objc2_foundation::NSSize = msg_send![&*image, size];
        if size.width <= 0.0 || size.height <= 0.0 {
            eprintln!("[media] 封面解码尺寸为 0：{url}");
            return None;
        }

        let artwork_cls = AnyClass::get(c"MPMediaItemArtwork")?;
        let alloc: *mut AnyObject = msg_send![artwork_cls, alloc];
        let artwork: *mut AnyObject = msg_send![alloc, initWithImage: &*image];
        let artwork = match Retained::from_raw(artwork) {
            Some(artwork) => artwork,
            None => {
                eprintln!("[media] 封面 artwork 创建失败：MPMediaItemArtwork initWithImage 返回 nil");
                return None;
            }
        };
        ARTWORK_CACHE.with(|cache| {
            let mut map = cache.borrow_mut();
            if map.len() >= 64 {
                map.clear();
            }
            map.insert(url.to_string(), artwork.clone());
        });
        Some(artwork)
    }

    unsafe fn clear_info() {
        let Some(center_cls) = AnyClass::get(c"MPNowPlayingInfoCenter") else {
            return;
        };
        let center: *mut AnyObject = msg_send![center_cls, defaultCenter];
        if center.is_null() {
            return;
        }
        let _: () = msg_send![center, setNowPlayingInfo: std::ptr::null::<AnyObject>()];
        let _: () = msg_send![center, setPlaybackState: 0u64];
    }

    unsafe fn put_string(dict: *mut AnyObject, key: &str, value: &str) {
        if value.is_empty() {
            return;
        }
        let key = NSString::from_str(key);
        let value = NSString::from_str(value);
        let _: () = msg_send![dict, setObject: &*value, forKey: &*key];
    }

    unsafe fn put_number(dict: *mut AnyObject, key: &str, value: f64) {
        let key = NSString::from_str(key);
        let value = NSNumber::new_f64(value);
        let _: () = msg_send![dict, setObject: &*value, forKey: &*key];
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn track(title: &str, artist: &str, playing: bool) -> NowPlaying {
        NowPlaying {
            title: title.to_string(),
            artist: artist.to_string(),
            playing,
            ..NowPlaying::default()
        }
    }

    #[test]
    fn window_title_shows_track_without_status_text() {
        // 播放 / 暂停靠任务栏角标，不再写进标题。
        assert_eq!(
            window_title_for(&track("晴天", "周杰伦", true)),
            "晴天 - 周杰伦"
        );
        assert_eq!(
            window_title_for(&track("晴天", "周杰伦", false)),
            "晴天 - 周杰伦"
        );
    }

    #[test]
    fn window_title_omits_missing_artist() {
        assert_eq!(
            window_title_for(&track("晴天", "  ", true)),
            "晴天"
        );
    }

    #[test]
    fn window_title_falls_back_to_app_name_without_track() {
        assert_eq!(window_title_for(&track("  ", "周杰伦", true)), "听屿");
    }

    #[test]
    fn window_title_trims_whitespace() {
        assert_eq!(
            window_title_for(&track(" 晴天 ", " 周杰伦 ", true)),
            "晴天 - 周杰伦"
        );
    }
}
