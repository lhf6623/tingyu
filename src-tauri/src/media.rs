//! macOS 系统媒体控制（控制中心 / 媒体键）的原生实现。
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

use serde::Deserialize;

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
    /// 封面地址。交给系统按 URL 自己加载（`initWithContentsOfURL:`），
    /// 这是 WebKit 走的路径，比我们传解码后的图片对象可靠。
    #[serde(default)]
    pub cover_url: Option<String>,
}

#[cfg(target_os = "macos")]
pub fn install(app: tauri::AppHandle) {
    imp::install(app);
}

#[cfg(not(target_os = "macos"))]
pub fn install(_app: tauri::AppHandle) {}

/// 换歌 / 队列变化时调用：整份重设 nowPlayingInfo。
pub(crate) fn set_track(app: &tauri::AppHandle, info: NowPlaying) {
    #[cfg(target_os = "macos")]
    imp::apply(app, info);
    #[cfg(not(target_os = "macos"))]
    let _ = (app, info);
}

/// 播放 / 暂停 / seek 时给系统一个准确锚点，之后由 elapsed + rate 自己推算进度。
pub(crate) fn set_position(app: &tauri::AppHandle, position: f64, playing: bool) {
    #[cfg(target_os = "macos")]
    imp::apply_position(app, position, playing);
    #[cfg(not(target_os = "macos"))]
    let _ = (app, position, playing);
}

/// 停止 / 清空队列时把系统里的曲目撤掉。
pub(crate) fn clear_info(app: &tauri::AppHandle) {
    #[cfg(target_os = "macos")]
    imp::clear(app);
    #[cfg(not(target_os = "macos"))]
    let _ = app;
}

#[cfg(target_os = "macos")]
mod imp {
    use std::cell::RefCell;
    use std::collections::HashMap;
    use std::sync::Mutex;

    use block2::RcBlock;
    use objc2::msg_send;
    use objc2::rc::Retained;
    use objc2::runtime::{AnyClass, AnyObject, Bool};
    use objc2_foundation::{NSNumber, NSString};
    use serde_json::json;
    use tauri::{AppHandle, Emitter};

    use super::{NowPlaying, MEDIA_COMMAND_EVENT};

    // MediaPlayer.framework 没有 objc2 官方绑定，直接链接框架再按 selector 调用。
    #[link(name = "MediaPlayer", kind = "framework")]
    extern "C" {}

    // `addTargetWithHandler:` 返回的 token 一旦释放，handler 就会从命令上摘掉。
    // 注册发生在主线程，所以用主线程 TLS 持有（`Retained<AnyObject>` 不是 `Sync`）。
    thread_local! {
        static TOKENS: RefCell<Vec<Retained<AnyObject>>> = const { RefCell::new(Vec::new()) };
        /// 按 URL 缓存已构建的 MPMediaItemArtwork。播放 / 暂停 / seek 都会重设
        /// nowPlayingInfo，每次再同步下载一遍封面会卡主线程。
        static ARTWORK_CACHE: RefCell<HashMap<String, Retained<AnyObject>>> =
            RefCell::new(HashMap::new());
    }

    /// 最近一次推给系统的曲目，进度更新时在它的基础上改 elapsed。
    static LAST: Mutex<Option<NowPlaying>> = Mutex::new(None);

    pub fn install(app: AppHandle) {
        let _ = app.clone().run_on_main_thread(move || unsafe { register(app) });
    }

    pub fn apply(app: &AppHandle, info: NowPlaying) {
        if let Ok(mut guard) = LAST.lock() {
            *guard = Some(info.clone());
        }
        let _ = app.run_on_main_thread(move || unsafe { set_info(&info) });
    }

    pub fn apply_position(app: &AppHandle, position: f64, playing: bool) {
        if let Ok(mut guard) = LAST.lock() {
            if let Some(info) = guard.as_mut() {
                info.position = Some(position);
                info.playing = playing;
            }
        }
        let _ = app.run_on_main_thread(|| unsafe {
            if let Some(info) = LAST.lock().ok().and_then(|guard| guard.clone()) {
                set_info(&info);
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

    unsafe fn set_info(info: &NowPlaying) {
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
        if let Some(url) = info.cover_url.as_deref() {
            if let Some(artwork) = artwork_from_url(url) {
                let key = NSString::from_str(K_ARTWORK);
                let _: () = msg_send![dict, setObject: &*artwork, forKey: &*key];
                eprintln!("[media] 封面已写入 nowPlayingInfo（键 {K_ARTWORK}）");
            }
        } else {
            // 上面复制了系统的旧字典：本次没有封面时必须显式删掉，
            // 否则换到无封面的曲目会继续显示上一首的图。
            let key = NSString::from_str(K_ARTWORK);
            let _: () = msg_send![dict, removeObjectForKey: &*key];
        }

        let _: () = msg_send![center, setNowPlayingInfo: dict];
        // MPNowPlayingPlaybackState: 1 = playing, 2 = paused, 3 = stopped
        let state: u64 = if info.playing { 1 } else { 2 };
        let _: () = msg_send![center, setPlaybackState: state];
    }

    /// 让 `NSImage` 自己按 URL 加载封面，再包成 `MPMediaItemArtwork`。
    ///
    /// 走 URL 而不是「我们下载 + initWithData:」：图片的解码与格式细节交给 AppKit，
    /// 系统那边也是它认得的表示。这一步是同步下载且跑在主线程，所以上面按 URL 做了缓存。
    unsafe fn artwork_from_url(url: &str) -> Option<Retained<AnyObject>> {
        if let Some(cached) = ARTWORK_CACHE.with(|cache| cache.borrow().get(url).cloned()) {
            return Some(cached);
        }
        eprintln!("[media] 封面开始加载：{url}");
        let url_cls = AnyClass::get(c"NSURL")?;
        let text = NSString::from_str(url);
        let ns_url: *mut AnyObject = msg_send![url_cls, URLWithString: &*text];
        if ns_url.is_null() {
            eprintln!("[media] 封面 URL 无效，NSURL 创建失败");
            return None;
        }
        let image_cls = AnyClass::get(c"NSImage")?;
        let alloc: *mut AnyObject = msg_send![image_cls, alloc];
        let image: *mut AnyObject = msg_send![alloc, initWithContentsOfURL: ns_url];
        let image = match Retained::from_raw(image) {
            Some(image) => image,
            None => {
                eprintln!("[media] 封面下载失败：NSImage initWithContentsOfURL 返回 nil（可能是 CDN 防盗链 / 证书 / 超时）");
                return None;
            }
        };
        let size: objc2_foundation::NSSize = msg_send![&*image, size];
        eprintln!("[media] 封面加载成功：{}×{}", size.width, size.height);
        if size.width <= 0.0 || size.height <= 0.0 {
            eprintln!("[media] 封面尺寸为 0，系统不会显示");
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
