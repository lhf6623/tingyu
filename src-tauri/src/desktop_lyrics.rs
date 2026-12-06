//! 桌面歌词：一个独立的置顶透明歌词窗。
//!
//! 为什么不复用主窗口：桌面歌词要常驻桌面最上层、位置独立、不随主窗口最小化；
//! 它是「窗口」而不是「页面」。窗口按需创建，前端只负责渲染歌词和两个控制键。
//!
//! 状态边界：窗口开关、位置和鼠标穿透在 Rust；歌词文本、当前行在窗口自己的前端。
//! 播放时钟与曲目由 player.rs 的 player-track / player-tick 推送，不跨窗口共享 store。
//!
//! 位置不交给 window-state 插件：插件会把「上次是否显示」也一起恢复，而桌面歌词
//! 是按需打开的，启动时不能被自动弹出来。这里自己存一份 bounds，关闭 / 退出时落盘。

use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;

use serde::{Deserialize, Serialize};
use tauri::{
    AppHandle, Emitter, LogicalPosition, LogicalSize, Manager, Monitor, WebviewUrl,
    WebviewWindow, WebviewWindowBuilder, WindowEvent,
};

pub const LABEL: &str = "desktop-lyrics";
const MAIN: &str = "main";
const DEFAULT_WIDTH: f64 = 760.0;
const DEFAULT_HEIGHT: f64 = 176.0;
const MIN_WIDTH: f64 = 420.0;
const MIN_HEIGHT: f64 = 110.0;
/// 竖向默认是 176×560 的窄高条；两行歌词放在角落里不会拉得太开。
const VERTICAL_DEFAULT_WIDTH: f64 = 176.0;
const VERTICAL_DEFAULT_HEIGHT: f64 = 560.0;
const VERTICAL_MIN_WIDTH: f64 = 120.0;
const VERTICAL_MIN_HEIGHT: f64 = 320.0;
const SCREEN_MARGIN: f64 = 28.0;
const BOUNDS_FILE: &str = "desktop-lyrics.json";
const SETTINGS_FILE: &str = "desktop-lyrics-settings.json";
/// 字体族只认这几档；前端下拉与这里共用同一组值。
const FONT_FAMILIES: [&str; 5] = ["system", "serif", "kai", "rounded", "mono"];

pub const EVENT_STATE: &str = "desktop-lyrics-state";
pub const EVENT_SETTINGS: &str = "desktop-lyrics-settings";
pub const EVENT_SHOWN: &str = "desktop-lyrics-shown";
pub const EVENT_HIDDEN: &str = "desktop-lyrics-hidden";

/// 锁定后窗口忽略鼠标，用来「边工作边看歌词」。关闭窗口时复位，避免下次打开
/// 时用户忘了为什么点不到它。
static LOCKED: AtomicBool = AtomicBool::new(false);

/// 窗口当前 / 退出前的位置和尺寸。只驻留内存，关闭与退出时写盘。
static LAST_BOUNDS: Mutex<Option<Bounds>> = Mutex::new(None);

#[derive(Serialize, Clone, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Status {
    pub open: bool,
    pub locked: bool,
}

/// 桌面歌词的外观设置。由设置页经 IPC 写入，歌词窗只读。
///
/// 默认值与前端 DEFAULT_DESKTOP_LYRICS_SETTINGS 保持一致；字号 22 沿用改造前
/// 在 760px 窗宽下 2.9vw 的实际观感。颜色只接受 #rrggbb，避免把 CSS 注入
/// 到 rgba() / style 里。
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default, rename_all = "camelCase")]
pub struct Settings {
    pub orientation: String,
    pub mode: String,
    pub font_family: String,
    pub font_size: f64,
    pub text_color: String,
    pub background_color: String,
    pub background_opacity: f64,
    pub show_translation: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            orientation: "horizontal".into(),
            mode: "double".into(),
            font_family: "system".into(),
            font_size: 22.0,
            // 默认蓝字 + 蓝色背景；背景默认全透明，只留字。
            text_color: "#5aa9ff".into(),
            background_color: "#102a56".into(),
            background_opacity: 0.0,
            show_translation: false,
        }
    }
}

fn valid_color(value: &str) -> bool {
    let bytes = value.as_bytes();
    bytes.len() == 7 && bytes[0] == b'#' && bytes[1..].iter().all(u8::is_ascii_hexdigit)
}

fn sanitize_settings(mut settings: Settings) -> Settings {
    let defaults = Settings::default();
    if settings.orientation != "horizontal" && settings.orientation != "vertical" {
        settings.orientation = defaults.orientation;
    }
    if settings.mode != "single" && settings.mode != "double" {
        settings.mode = defaults.mode;
    }
    if !FONT_FAMILIES.contains(&settings.font_family.as_str()) {
        settings.font_family = defaults.font_family;
    }
    if !settings.font_size.is_finite() {
        settings.font_size = defaults.font_size;
    }
    settings.font_size = settings.font_size.clamp(14.0, 40.0);
    if !valid_color(&settings.text_color) {
        settings.text_color = defaults.text_color;
    }
    if !valid_color(&settings.background_color) {
        settings.background_color = defaults.background_color;
    }
    if !settings.background_opacity.is_finite() {
        settings.background_opacity = defaults.background_opacity;
    }
    settings.background_opacity = settings.background_opacity.clamp(0.0, 1.0);
    settings
}

/// 逻辑坐标（macOS 的「点」），不是物理像素。
///
/// 新建但还没显示的窗口，scale_factor() 可能还是 1：如果这里存物理像素，
/// 会被当作点再放大一倍，窗口直接跑到屏幕外。逻辑坐标在建窗前后都稳定。
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
struct Bounds {
    x: f64,
    y: f64,
    width: f64,
    height: f64,
}

fn bounds_path(app: &AppHandle) -> Option<PathBuf> {
    app.path()
        .app_config_dir()
        .ok()
        .map(|dir| dir.join(BOUNDS_FILE))
}

fn read_bounds(app: &AppHandle) -> Option<Bounds> {
    let path = bounds_path(app)?;
    let raw = fs::read_to_string(path).ok()?;
    serde_json::from_str(&raw).ok()
}

fn write_bounds(app: &AppHandle, bounds: Bounds) {
    let Some(path) = bounds_path(app) else { return };
    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    if let Ok(raw) = serde_json::to_vec_pretty(&bounds) {
        let _ = fs::write(path, raw);
    }
}

fn settings_path(app: &AppHandle) -> Option<PathBuf> {
    app.path()
        .app_config_dir()
        .ok()
        .map(|dir| dir.join(SETTINGS_FILE))
}

fn load_settings(app: &AppHandle) -> Settings {
    let Some(path) = settings_path(app) else {
        return Settings::default();
    };
    let Ok(raw) = fs::read_to_string(path) else {
        return Settings::default();
    };
    serde_json::from_str::<Settings>(&raw)
        .map(sanitize_settings)
        .unwrap_or_default()
}

fn write_settings(app: &AppHandle, settings: &Settings) {
    let Some(path) = settings_path(app) else { return };
    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    let Ok(raw) = serde_json::to_vec_pretty(settings) else { return };
    let temp = path.with_extension("json.tmp");
    if fs::write(&temp, raw).is_ok() {
        let _ = fs::rename(&temp, &path);
    }
}

fn rects_intersect(
    left: f64,
    top: f64,
    width: f64,
    height: f64,
    other_left: f64,
    other_top: f64,
    other_width: f64,
    other_height: f64,
) -> bool {
    other_left < left + width
        && other_left + other_width > left
        && other_top < top + height
        && other_top + other_height > top
}

fn intersects(monitor: &Monitor, bounds: &Bounds) -> bool {
    let scale = monitor.scale_factor().max(0.5);
    let origin = monitor.position().to_logical::<f64>(scale);
    let size = monitor.size().to_logical::<f64>(scale);
    rects_intersect(
        origin.x,
        origin.y,
        size.width,
        size.height,
        bounds.x,
        bounds.y,
        bounds.width,
        bounds.height,
    )
}

fn visible_on_some_monitor(win: &WebviewWindow, bounds: &Bounds) -> bool {
    win.available_monitors()
        .map(|monitors| monitors.iter().any(|monitor| intersects(monitor, bounds)))
        .unwrap_or(false)
}

fn min_size_for(orientation: &str) -> (f64, f64) {
    if orientation == "vertical" {
        (VERTICAL_MIN_WIDTH, VERTICAL_MIN_HEIGHT)
    } else {
        (MIN_WIDTH, MIN_HEIGHT)
    }
}

fn default_size_for(orientation: &str) -> (f64, f64) {
    if orientation == "vertical" {
        (VERTICAL_DEFAULT_WIDTH, VERTICAL_DEFAULT_HEIGHT)
    } else {
        (DEFAULT_WIDTH, DEFAULT_HEIGHT)
    }
}

/// 恢复出来的尺寸可能来自另一块缩放比不同的屏幕：至少保证不低于最小逻辑尺寸，
/// 并且不超过窗口所在屏幕。
fn normalize_bounds(
    win: &WebviewWindow,
    mut bounds: Bounds,
    min_width: f64,
    min_height: f64,
) -> Bounds {
    bounds.width = bounds.width.max(min_width);
    bounds.height = bounds.height.max(min_height);
    if let Ok(monitors) = win.available_monitors() {
        if let Some(monitor) = monitors.iter().find(|monitor| intersects(monitor, &bounds)) {
            let scale = monitor.scale_factor().max(0.5);
            // 用 work_area 而不是整屏：横向切竖向后窗口会变高，不能被 Dock 挡住。
            let area = monitor.work_area();
            let origin = area.position.to_logical::<f64>(scale);
            let size = area.size.to_logical::<f64>(scale);
            bounds.width = bounds.width.min(size.width);
            bounds.height = bounds.height.min(size.height);
            let max_x = (origin.x + size.width - bounds.width).max(origin.x);
            let max_y = (origin.y + size.height - bounds.height).max(origin.y);
            bounds.x = bounds.x.clamp(origin.x, max_x);
            bounds.y = bounds.y.clamp(origin.y, max_y);
        }
    }
    bounds
}

/// 首次打开：横向贴底居中，竖向贴右侧居中，都留出任务栏 / Dock 的呼吸空间。
fn default_bounds(app: &AppHandle, vertical: bool) -> Bounds {
    let (width, height) = default_size_for(if vertical { "vertical" } else { "horizontal" });
    let monitor = app
        .get_webview_window(MAIN)
        .and_then(|window| window.current_monitor().ok().flatten())
        .or_else(|| app.primary_monitor().ok().flatten());
    let Some(monitor) = monitor else {
        return Bounds {
            x: 0.0,
            y: 0.0,
            width,
            height,
        };
    };
    let scale = monitor.scale_factor().max(0.5);
    // work_area 已经排除了菜单栏和 Dock（macOS 的 visibleFrame），
    // 直接用屏幕完整尺寸会把歌词条压到 Dock 底下。
    let area = monitor.work_area();
    let origin = area.position.to_logical::<f64>(scale);
    let size = area.size.to_logical::<f64>(scale);
    if vertical {
        Bounds {
            x: origin.x + size.width - width - SCREEN_MARGIN,
            y: origin.y + (size.height - height) / 2.0,
            width,
            height,
        }
    } else {
        Bounds {
            x: origin.x + (size.width - width) / 2.0,
            y: origin.y + size.height - height - SCREEN_MARGIN,
            width,
            height,
        }
    }
}

fn apply_bounds(win: &WebviewWindow, bounds: Bounds) {
    let _ = win.set_size(LogicalSize::new(bounds.width, bounds.height));
    let _ = win.set_position(LogicalPosition::new(bounds.x, bounds.y));
}

/// 切换横向 / 竖向时换成该方向的默认尺寸，并夹在当前屏幕工作区内。
fn resize_for_orientation(app: &AppHandle, orientation: &str) {
    let Some(win) = app.get_webview_window(LABEL) else { return };
    let Ok(position) = win.outer_position() else { return };
    let scale = win.scale_factor().unwrap_or(1.0).max(0.5);
    let origin = position.to_logical::<f64>(scale);
    let (mut width, mut height) = default_size_for(orientation);
    let (min_width, min_height) = min_size_for(orientation);
    let (mut x, mut y) = (origin.x, origin.y);
    if let Ok(Some(monitor)) = win.current_monitor() {
        let area = monitor.work_area();
        let area_scale = monitor.scale_factor().max(0.5);
        let area_origin = area.position.to_logical::<f64>(area_scale);
        let area_size = area.size.to_logical::<f64>(area_scale);
        width = width.min(area_size.width);
        height = height.min(area_size.height);
        let max_x = (area_origin.x + area_size.width - width).max(area_origin.x);
        let max_y = (area_origin.y + area_size.height - height).max(area_origin.y);
        x = x.clamp(area_origin.x, max_x);
        y = y.clamp(area_origin.y, max_y);
    }
    // 先放宽最小尺寸再设宽高：否则横条切竖条会被旧的 420 最小宽度卡住。
    let _ = win.set_min_size(Some(LogicalSize::new(min_width, min_height)));
    let bounds = Bounds { x, y, width, height };
    apply_bounds(&win, bounds);
    if let Ok(mut guard) = LAST_BOUNDS.lock() {
        *guard = Some(bounds);
    }
}

fn remember_window_bounds(win: &WebviewWindow) {
    let (Ok(position), Ok(size)) = (win.outer_position(), win.inner_size()) else { return };
    if size.width == 0 || size.height == 0 {
        return;
    }
    let scale = win.scale_factor().unwrap_or(1.0).max(0.5);
    let origin = position.to_logical::<f64>(scale);
    let logical = size.to_logical::<f64>(scale);
    if let Ok(mut guard) = LAST_BOUNDS.lock() {
        *guard = Some(Bounds {
            x: origin.x,
            y: origin.y,
            width: logical.width,
            height: logical.height,
        });
    }
}

/// 退出前由 main.rs 的 RunEvent::Exit 调用：窗口已经显示时以窗口实时位置为准。
pub fn save_bounds(app: &AppHandle) {
    if let Some(win) = app.get_webview_window(LABEL) {
        if win.is_visible().unwrap_or(false) {
            remember_window_bounds(&win);
        }
    }
    let Some(bounds) = LAST_BOUNDS.lock().ok().and_then(|guard| *guard) else { return };
    write_bounds(app, bounds);
}

pub fn status(app: &AppHandle) -> Status {
    let open = app
        .get_webview_window(LABEL)
        .map(|win| win.is_visible().unwrap_or(false))
        .unwrap_or(false);
    Status {
        open,
        locked: LOCKED.load(Ordering::Relaxed),
    }
}

fn emit_state(app: &AppHandle) {
    let _ = app.emit(EVENT_STATE, status(app));
}

fn ensure_window(app: &AppHandle) -> Result<WebviewWindow, String> {
    if let Some(win) = app.get_webview_window(LABEL) {
        return Ok(win);
    }

    let settings = load_settings(app);
    let vertical = settings.orientation == "vertical";
    let (default_width, default_height) = default_size_for(&settings.orientation);
    let (min_width, min_height) = min_size_for(&settings.orientation);

    let win = WebviewWindowBuilder::new(app, LABEL, WebviewUrl::App("index.html".into()))
        .title("桌面歌词 · 听屿")
        .inner_size(default_width, default_height)
        .min_inner_size(min_width, min_height)
        .decorations(false)
        .transparent(true)
        .shadow(false)
        .resizable(true)
        .always_on_top(true)
        .skip_taskbar(true)
        .accept_first_mouse(true)
        .visible_on_all_workspaces(true)
        // 与主窗口一致：Windows 透明 WebView 去掉重定向位图，避免白底闪一下。
        .no_redirection_bitmap(true)
        .visible(false)
        .build()
        .map_err(|error| format!("创建桌面歌词窗口失败：{error}"))?;

    let bounds = read_bounds(app)
        .filter(|bounds| visible_on_some_monitor(&win, bounds))
        .map(|mut bounds| {
            // 上次保存的方向和现在不一致时，用当前方向的默认尺寸，保留位置。
            if vertical != (bounds.height > bounds.width) {
                let (width, height) = default_size_for(if vertical { "vertical" } else { "horizontal" });
                bounds.width = width;
                bounds.height = height;
            }
            normalize_bounds(&win, bounds, min_width, min_height)
        })
        .unwrap_or_else(|| default_bounds(app, vertical));
    if let Ok(mut guard) = LAST_BOUNDS.lock() {
        *guard = Some(bounds);
    }
    apply_bounds(&win, bounds);

    let handle = app.clone();
    win.on_window_event(move |event| {
        if let WindowEvent::CloseRequested { api, .. } = event {
            // 不销毁：隐藏后下次打开不用等 WebView 重新加载，播放 / 歌词状态也还在。
            api.prevent_close();
            hide_window(&handle);
        }
    });

    Ok(win)
}

fn show_window(app: &AppHandle) -> Result<Status, String> {
    let win = ensure_window(app)?;
    let locked = LOCKED.load(Ordering::Relaxed);
    let _ = win.set_ignore_cursor_events(locked);
    let _ = win.set_focusable(!locked);

    // 从主窗口打开时不要把焦点从主窗口抢走：桌面歌词是「贴在看板上」的展示层，
    // 不是要立刻操作的对话框。用户在托盘里打开（主窗口未聚焦）时则让歌词窗接焦点。
    let focus_main = app
        .get_webview_window(MAIN)
        .map(|main| main.is_focused().unwrap_or(false))
        .unwrap_or(false);

    let _ = win.unminimize();
    win.show().map_err(|error| format!("显示桌面歌词窗口失败：{error}"))?;
    if focus_main {
        if let Some(main) = app.get_webview_window(MAIN) {
            let _ = main.set_focus();
        }
    }

    remember_window_bounds(&win);
    let _ = app.emit(EVENT_SHOWN, ());
    emit_state(app);
    Ok(status(app))
}

fn hide_window(app: &AppHandle) -> Status {
    if let Some(win) = app.get_webview_window(LABEL) {
        if win.is_visible().unwrap_or(false) {
            remember_window_bounds(&win);
            let _ = win.set_ignore_cursor_events(false);
            let _ = win.set_focusable(true);
            let _ = win.hide();
            let _ = app.emit(EVENT_HIDDEN, ());
        }
    }
    LOCKED.store(false, Ordering::Relaxed);
    save_bounds(app);
    emit_state(app);
    status(app)
}

// 托盘和窗口事件直接调用这两个内部函数，不再绕回前端。
pub fn toggle_from_tray(app: &AppHandle) {
    if status(app).open {
        hide_window(app);
    } else if let Err(error) = show_window(app) {
        eprintln!("[desktop-lyrics] {error}");
    }
}

pub fn toggle_lock_from_tray(app: &AppHandle) {
    if !status(app).open {
        return;
    }
    let next = !LOCKED.load(Ordering::Relaxed);
    set_locked(app, next);
}

fn set_locked(app: &AppHandle, locked: bool) -> Status {
    LOCKED.store(locked, Ordering::Relaxed);
    if let Some(win) = app.get_webview_window(LABEL) {
        let _ = win.set_ignore_cursor_events(locked);
        let _ = win.set_focusable(!locked);
    }
    emit_state(app);
    status(app)
}

#[tauri::command]
pub async fn desktop_lyrics_open(app: AppHandle) -> Result<Status, String> {
    show_window(&app)
}

#[tauri::command]
pub async fn desktop_lyrics_close(app: AppHandle) -> Status {
    hide_window(&app)
}

#[tauri::command]
pub async fn desktop_lyrics_set_locked(app: AppHandle, locked: bool) -> Status {
    set_locked(&app, locked)
}

#[tauri::command]
pub async fn desktop_lyrics_status(app: AppHandle) -> Status {
    status(&app)
}

#[tauri::command]
pub async fn desktop_lyrics_settings(app: AppHandle) -> Settings {
    load_settings(&app)
}

#[tauri::command]
pub async fn desktop_lyrics_save_settings(app: AppHandle, settings: Settings) -> Settings {
    let previous = load_settings(&app);
    let settings = sanitize_settings(settings);
    write_settings(&app, &settings);
    if previous.orientation != settings.orientation {
        resize_for_orientation(&app, &settings.orientation);
    }
    let _ = app.emit(EVENT_SETTINGS, settings.clone());
    settings
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bounds_intersection_requires_overlap() {
        assert!(rects_intersect(0.0, 0.0, 100.0, 100.0, 99.0, 99.0, 10.0, 10.0));
        assert!(rects_intersect(0.0, 0.0, 100.0, 100.0, -5.0, -5.0, 10.0, 10.0));
        assert!(!rects_intersect(0.0, 0.0, 100.0, 100.0, 100.0, 0.0, 10.0, 10.0));
        assert!(!rects_intersect(0.0, 0.0, 100.0, 100.0, 0.0, 100.0, 10.0, 10.0));
    }

    #[test]
    fn bounds_round_trip_through_json() {
        let bounds = Bounds {
            x: -512.0,
            y: 640.0,
            width: 760.0,
            height: 176.0,
        };
        let raw = serde_json::to_string(&bounds).unwrap();
        assert_eq!(serde_json::from_str::<Bounds>(&raw).unwrap(), bounds);
    }

    #[test]
    fn settings_defaults_match_frontend() {
        let settings = Settings::default();
        assert_eq!(settings.orientation, "horizontal");
        assert_eq!(settings.mode, "double");
        assert_eq!(settings.font_family, "system");
        assert_eq!(settings.font_size, 22.0);
        assert_eq!(settings.text_color, "#5aa9ff");
        assert_eq!(settings.background_color, "#102a56");
        assert_eq!(settings.background_opacity, 0.0);
        assert!(!settings.show_translation);
    }

    #[test]
    fn settings_are_sanitized() {
        let raw = Settings {
            orientation: "diagonal".into(),
            mode: "weird".into(),
            font_family: "comic".into(),
            font_size: 999.0,
            text_color: "red".into(),
            background_color: "#GGGGGG".into(),
            background_opacity: -3.0,
            show_translation: false,
        };
        let settings = sanitize_settings(raw);
        assert_eq!(settings.orientation, "horizontal");
        assert_eq!(settings.mode, "double");
        assert_eq!(settings.font_family, "system");
        assert_eq!(settings.font_size, 40.0);
        assert_eq!(settings.text_color, "#5aa9ff");
        assert_eq!(settings.background_color, "#102a56");
        assert_eq!(settings.background_opacity, 0.0);
        assert!(!settings.show_translation);
    }

    #[test]
    fn vertical_orientation_is_accepted() {
        let settings = Settings {
            orientation: "vertical".into(),
            ..Settings::default()
        };
        assert_eq!(sanitize_settings(settings).orientation, "vertical");
    }

    #[test]
    fn settings_round_trip_through_json() {
        let settings = Settings {
            orientation: "vertical".into(),
            mode: "single".into(),
            font_family: "kai".into(),
            font_size: 30.0,
            text_color: "#F2E8D5".into(),
            background_color: "#000000".into(),
            background_opacity: 0.0,
            show_translation: false,
        };
        let raw = serde_json::to_string(&settings).unwrap();
        assert_eq!(serde_json::from_str::<Settings>(&raw).unwrap(), settings);
    }
}
