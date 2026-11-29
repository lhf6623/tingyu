//! macOS 系统媒体控制（控制中心 / 媒体键）的原生实现。
//!
//! 为什么不是只补两个命令：WKWebView 的 Media Session 用的是它自己的 Now Playing 会话，
//! 系统控制中心显示哪几个按钮由那个会话决定。旁路注册到 `MPRemoteCommandCenter` 的命令
//! 即使 `enabled=true` 也不会出现在 UI 上（实测日志可证：注册成功、enabled=true，界面仍是
//! 15 秒跳转）。
//!
//! 所以这里由 Rust 完整接管：自己写 `MPNowPlayingInfoCenter` 的 nowPlayingInfo 与
//! playbackState、自己注册全部命令，前端只负责报「在放哪首、第几秒、是否在播」。
//! 相应地前端不能再碰 `navigator.mediaSession`，否则两边抢同一个 Now Playing。

use serde::Deserialize;

/// 前端监听的事件名。payload 形如 `{"action":"next"}` / `{"action":"seek","position":42.5}`。
pub const MEDIA_COMMAND_EVENT: &str = "media-command";

/// 当前曲目信息。字段对齐前端播放器，空值一律省略。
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
    /// 这是 WebKit 和 souvlaki 都在用的路径，比我们传解码后的图片对象可靠。
    #[serde(default)]
    pub cover_url: Option<String>,
}

#[cfg(target_os = "macos")]
pub fn install(app: tauri::AppHandle) {
    imp::install(app);
}

#[cfg(not(target_os = "macos"))]
pub fn install(_app: tauri::AppHandle) {}

/// 主播放引擎在换歌 / 队列变化时调用：整份重设 nowPlayingInfo。
/// 曲目信息改由 Rust 内部持有，前端不再直接 invoke，避免两处各推一份产生时序竞争。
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

/// 换曲 / 播放状态变化时调用：整份重设 nowPlayingInfo。
/// 兼容旧前端的薄封装，正式链路切过去之后连同验证面板一起删掉。
#[tauri::command]
pub fn now_playing_update(app: tauri::AppHandle, info: NowPlaying) {
    set_track(&app, info);
}

/// 每秒一次：只更新进度，系统控制条的进度与拖动靠它。
#[tauri::command]
pub fn now_playing_position(app: tauri::AppHandle, position: f64, playing: bool) {
    set_position(&app, position, playing);
}

/// 诊断用状态：设置页的测试面板直接展示这些，用来判断命令到底有没有被系统采纳。
#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProbeState {
    /// 当前推给系统的曲目名（None 表示现在没有曲目）
    pub title: Option<String>,
    pub playing: bool,
    /// 系统发过来的命令累计次数
    pub hits: u64,
    /// 最近一条命令（next / previous / play / pause / toggle / seek）
    pub last_command: String,
    /// 注册后回读的 enabled 状态
    pub commands_enabled: bool,
}

/// 把测试曲目的信息推给系统媒体控制。`duration` 决定控制中心显不显示进度条。
pub fn apply_test_track(
    app: &tauri::AppHandle,
    title: &str,
    index: usize,
    total: usize,
    duration: Option<f64>,
    cover_url: Option<String>,
) {
    let info = NowPlaying {
        title: title.to_string(),
        artist: format!("Rust 播放引擎 · {}/{}", index + 1, total.max(1)),
        album: "A 方案验证".into(),
        duration,
        position: Some(0.0),
        playing: true,
        queue_count: Some(total.max(1) as u64),
        queue_index: Some(index as u64),
        cover_url,
    };
    #[cfg(target_os = "macos")]
    imp::apply(app, info);
    #[cfg(not(target_os = "macos"))]
    let _ = (app, info);
}

/// 测试播放的进度：控制中心的进度条与时间显示靠它。
/// `playing` 要照实传，否则暂停时推一次进度会把状态改回「播放中」。
pub fn set_test_position(app: &tauri::AppHandle, position: f64, playing: bool) {
    #[cfg(target_os = "macos")]
    imp::apply_position(app, position, playing);
    #[cfg(not(target_os = "macos"))]
    let _ = (app, position, playing);
}

/// 测试播放的播放/暂停状态变化。
///
/// 必须带上当前进度：系统的进度是靠「elapsed + rate」自己推算的，
/// 我们只在状态切换时给一个准确锚点，之后不再反复 setNowPlayingInfo
/// （那个调用要经 XPC 把封面等对象传给 mediaserverd，频繁调用会让封面传不过去）。
pub fn set_test_playing(app: &tauri::AppHandle, playing: bool, position: f64) {
    #[cfg(target_os = "macos")]
    imp::apply_position(app, position, playing);
    #[cfg(not(target_os = "macos"))]
    let _ = (app, playing, position);
}

/// 停止测试播放时把系统里的曲目撤掉。
pub fn clear_test_track(app: &tauri::AppHandle) {
    #[cfg(target_os = "macos")]
    imp::clear(app);
    #[cfg(not(target_os = "macos"))]
    let _ = app;
}

#[tauri::command]
pub fn media_probe() -> ProbeState {
    #[cfg(target_os = "macos")]
    {
        imp::probe()
    }
    #[cfg(not(target_os = "macos"))]
    {
        ProbeState {
            title: None,
            playing: false,
            hits: 0,
            last_command: String::new(),
            commands_enabled: false,
        }
    }
}

/// 清空队列时调用，把系统里的曲目一起撤掉。
#[tauri::command]
pub fn now_playing_clear(app: tauri::AppHandle) {
    clear_info(&app);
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
    /// 进度回调的计数，用来把诊断日志降到每 5 秒一条。
    static TICKS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    /// 系统发过来的命令累计次数与最近一条，设置页的测试面板会读它。
    static HITS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    static LAST_COMMAND: Mutex<String> = Mutex::new(String::new());
    static COMMANDS_ENABLED: std::sync::atomic::AtomicBool =
        std::sync::atomic::AtomicBool::new(false);

    pub fn probe() -> super::ProbeState {
        let info = LAST.lock().ok().and_then(|guard| guard.clone());
        super::ProbeState {
            title: info.as_ref().map(|item| item.title.clone()),
            playing: info.map(|item| item.playing).unwrap_or(false),
            hits: HITS.load(std::sync::atomic::Ordering::Relaxed),
            last_command: LAST_COMMAND
                .lock()
                .map(|value| value.clone())
                .unwrap_or_default(),
            commands_enabled: COMMANDS_ENABLED.load(std::sync::atomic::Ordering::Relaxed),
        }
    }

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
        // 每 5 秒读回一次系统里的 nowPlayingInfo：能看出我们的内容是被接受了、
        // 还是被 WebKit 的音频会话覆盖掉。
        let tick = TICKS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let probe = tick % 5 == 0;
        let _ = app.run_on_main_thread(move || unsafe {
            if let Some(info) = LAST.lock().ok().and_then(|guard| guard.clone()) {
                set_info(&info);
            }
            if probe {
                dump_now_playing();
            }
        });
    }

    pub fn clear(app: &AppHandle) {
        if let Ok(mut guard) = LAST.lock() {
            *guard = None;
        }
        let _ = app.run_on_main_thread(|| unsafe { clear_info() });
    }

    /// 只改播放态 + 进度锚点：控制中心的播放/暂停图标和进度推算都看这两个值。
    #[allow(dead_code)]
    pub fn set_playing(app: &AppHandle, playing: bool) {
        if let Ok(mut guard) = LAST.lock() {
            if let Some(info) = guard.as_mut() {
                info.playing = playing;
            }
        }
        let _ = app.run_on_main_thread(|| unsafe {
            if let Some(info) = LAST.lock().ok().and_then(|guard| guard.clone()) {
                set_info(&info);
            }
        });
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
            HITS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            if let Ok(mut last) = LAST_COMMAND.lock() {
                *last = action.to_string();
            }
            // 前端是唯一编排者：控制中心、托盘、UI 三个入口汇到同一组函数，
            // 切歌 / 暂停 / seek 才会和队列、歌词、播放历史上报保持一致。
            let _ = app.emit(MEDIA_COMMAND_EVENT, json!({ "action": action }));
            0 // MPRemoteCommandHandlerStatusSuccess
        });
        attach(command, &handler, action);
    }

    /// 拖动进度条的命令要带目标位置。
    unsafe fn bind_seek(command: *mut AnyObject, app: AppHandle) {
        if command.is_null() {
            return;
        }
        let handler = RcBlock::new(move |event: *mut AnyObject| -> isize {
            let position: f64 = msg_send![event, positionTime];
            HITS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            if let Ok(mut last) = LAST_COMMAND.lock() {
                *last = "seek".to_string();
            }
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
        if enabled.as_bool() {
            COMMANDS_ENABLED.store(true, std::sync::atomic::Ordering::Relaxed);
        }
    }

    /// nowPlayingInfo 的键名来自 MPMediaItemProperty* / MPNowPlayingInfoProperty*，
    /// 它们在 SDK 里就是这些字符串字面量。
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

    /// 读回系统当前的 nowPlayingInfo，用于判断内容归属：是我们的还是 WebKit 的。
    unsafe fn dump_now_playing() {
        let Some(center_cls) = AnyClass::get(c"MPNowPlayingInfoCenter") else {
            return;
        };
        let center: *mut AnyObject = msg_send![center_cls, defaultCenter];
        if center.is_null() {
            return;
        }
        let info: *mut AnyObject = msg_send![center, nowPlayingInfo];
        let state: u64 = msg_send![center, playbackState];
        if info.is_null() {
            eprintln!("[media] nowPlayingInfo = nil (state={state})");
            return;
        }
        let count: usize = msg_send![info, count];
        let key = NSString::from_str("title");
        let value: *mut AnyObject = msg_send![info, objectForKey: &*key];
        let title = if value.is_null() {
            "<缺少 title 键>".to_string()
        } else {
            let description: *mut AnyObject = msg_send![value, description];
            let utf8: *const std::os::raw::c_char = msg_send![description, UTF8String];
            if utf8.is_null() {
                "<null>".to_string()
            } else {
                std::ffi::CStr::from_ptr(utf8).to_string_lossy().into_owned()
            }
        };
        let artwork_key = NSString::from_str(K_ARTWORK);
        let artwork_value: *mut AnyObject = msg_send![info, objectForKey: &*artwork_key];
        let artwork = if artwork_value.is_null() { "nil" } else { "有" };
        eprintln!("[media] nowPlayingInfo count={count} title={title} state={state} artwork={artwork}");
    }

    /// 让 `NSImage` 自己按 URL 加载封面，再包成 `MPMediaItemArtwork`。
    ///
    /// 走 URL 而不是「我们下载 + initWithData:」，是因为前者是 WebKit 和 souvlaki 都在用的
    /// 路径：图片的解码与格式细节交给 AppKit，系统那边也是它认得的表示。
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
        // 注意：这一步是同步下载，且 set_info 跑在主线程。CDN 慢时会卡一下 UI，
        // 但换来的是「系统按 URL 自己认得的格式解码」，比传 NSImage 对象可靠。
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
        eprintln!("[media] 封面 artwork 就绪，已放入 nowPlayingInfo");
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
