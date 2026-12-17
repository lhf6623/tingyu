#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod api;
mod auth;
mod audio_log;
mod commands;
mod cover;
mod desktop_lyrics;
mod login;
mod lyrics;
mod media;
mod parse;
mod pointer;
mod prefetch;
mod player;
mod state;
mod store;

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;

use commands::AppState;
use tauri::menu::{Menu, MenuItem, PredefinedMenuItem, Submenu};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{Emitter, Manager, WindowEvent};

const MAIN: &str = "main";

fn show_main(app: &tauri::AppHandle) {
    if let Some(window) = app.get_webview_window(MAIN) {
        let _ = window.show();
        let _ = window.unminimize();
        let _ = window.set_focus();
    }
}

/// 托盘菜单里的播放控制交给前端执行：前端是唯一编排者，Rust 只负责出声与时钟。
fn emit_player(app: &tauri::AppHandle, action: &str) {
    let _ = app.emit("tray-player", action);
}

/// 主窗口 / 迷你窗口其实是同一个窗口的两种形态：先让前端切尺寸，再显示/聚焦。
///
/// 直接 show 的话，从托盘唤起的会先是旧尺寸（比如 1100×720）再缩成 420×96，
/// 肉眼能看到闪一下。这里等一小段让前端的 setSize 落定。前端没登录时没有监听，
/// 延迟之后照常把窗口显示出来，菜单不会变成死键。
fn show_in_mode(app: &tauri::AppHandle, mode: &str) {
    let _ = app.emit("tray-window", mode);
    let handle = app.clone();
    std::thread::spawn(move || {
        std::thread::sleep(std::time::Duration::from_millis(160));
        let app = handle.clone();
        let _ = handle.run_on_main_thread(move || show_main(&app));
    });
}

/// 桌面歌词窗的「设置」按钮：把主窗口从托盘 / 迷你态唤回来，再通知前端切到设置页。
/// 等形状切回主窗口后再发导航事件，避免设置页先在迷你尺寸里闪一下。
#[tauri::command]
fn desktop_lyrics_open_settings(app: tauri::AppHandle) {
    show_in_mode(&app, "main");
    let handle = app.clone();
    std::thread::spawn(move || {
        std::thread::sleep(std::time::Duration::from_millis(220));
        let _ = handle.emit("open-settings", ());
    });
}

fn build_tray(app: &tauri::AppHandle) -> tauri::Result<()> {
    let show_main_item = MenuItem::with_id(app, "show-main", "显示主窗口", true, None::<&str>)?;
    let show_mini_item = MenuItem::with_id(app, "show-mini", "显示迷你窗口", true, None::<&str>)?;
    let lyrics_toggle = MenuItem::with_id(
        app,
        "lyrics-toggle",
        "显示 / 隐藏桌面歌词",
        true,
        None::<&str>,
    )?;
    let lyrics_lock = MenuItem::with_id(
        app,
        "lyrics-lock",
        "锁定 / 解锁鼠标穿透",
        true,
        None::<&str>,
    )?;
    let lyrics_menu = Submenu::with_items(
        app,
        "桌面歌词",
        true,
        &[&lyrics_toggle, &lyrics_lock],
    )?;
    let prev = MenuItem::with_id(app, "prev", "上一首", true, None::<&str>)?;
    let toggle = MenuItem::with_id(app, "toggle", "播放 / 暂停", true, None::<&str>)?;
    let next = MenuItem::with_id(app, "next", "下一首", true, None::<&str>)?;
    let quit = MenuItem::with_id(app, "quit", "退出", true, None::<&str>)?;
    let menu = Menu::with_items(
        app,
        &[
            &show_main_item,
            &show_mini_item,
            &lyrics_menu,
            &PredefinedMenuItem::separator(app)?,
            &prev,
            &toggle,
            &next,
            &PredefinedMenuItem::separator(app)?,
            &quit,
        ],
    )?;

    let mut builder = TrayIconBuilder::with_id("main")
        .tooltip("音乐")
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| match event.id.as_ref() {
            "show-main" => show_in_mode(app, "main"),
            "show-mini" => show_in_mode(app, "mini"),
            "lyrics-toggle" => desktop_lyrics::toggle_from_tray(app),
            "lyrics-lock" => desktop_lyrics::toggle_lock_from_tray(app),
            "prev" => emit_player(app, "previous"),
            "toggle" => emit_player(app, "toggle"),
            "next" => emit_player(app, "next"),
            "quit" => app.exit(0),
            _ => {}
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                show_main(tray.app_handle());
            }
        });

    // 托盘图标与应用图标同源（icons/app-icon.svg 生成后把 32px 复制成 tray.png），
    // 分开留文件只是让托盘加载小图，不必把整张应用图标拖进内存。
    match tauri::image::Image::from_bytes(include_bytes!("../icons/tray.png")) {
        Ok(icon) => builder = builder.icon(icon),
        Err(_) => {
            if let Some(icon) = app.default_window_icon() {
                builder = builder.icon(icon.clone());
            }
        }
    }
    builder.build(app)?;
    Ok(())
}

/// 设计尺寸。窗口配置里的 width/height 也是这两个值。
const DEFAULT_WIDTH: f64 = 1100.0;
const DEFAULT_HEIGHT: f64 = 720.0;
/// 与 tauri.conf.json 的 minWidth / minHeight 保持一致。
const MIN_WIDTH: f64 = 900.0;
const MIN_HEIGHT: f64 = 560.0;

/// 首次启动时 macOS 会先用一个被 minSize 夹住的尺寸（900×560）创建窗口，
/// `window-state` 插件在那一刻把尺寸缓存下来、退出时落盘，之后每次启动都是这个小窗口。
///
/// 两种情况都按设计尺寸重开一次：还没有状态文件；或者恢复出来的尺寸顶在最小值上
/// （说明就是被夹出来的异常值，不是正常尺寸）。
fn ensure_window_size(app: &tauri::AppHandle) {
    let Some(window) = app.get_webview_window(MAIN) else {
        return;
    };
    let has_state = app
        .path()
        .app_config_dir()
        .map(|dir| dir.join(".window-state.json").exists())
        .unwrap_or(false);

    // 屏幕上看到的是逻辑像素，插件存的是物理像素，要按缩放比换算再比。
    let clamped = match (window.inner_size(), window.scale_factor()) {
        (Ok(size), Ok(scale)) if scale > 0.0 => {
            let width = size.width as f64 / scale;
            let height = size.height as f64 / scale;
            width <= MIN_WIDTH + 1.0 || height <= MIN_HEIGHT + 1.0
        }
        _ => false,
    };

    if has_state && !clamped {
        return;
    }
    let _ = window.set_size(tauri::LogicalSize::new(DEFAULT_WIDTH, DEFAULT_HEIGHT));
    let _ = window.center();
}

fn main() {
    // 窗口尺寸与位置由官方插件接管，退出时自动落盘、下次启动自动恢复。
    // 但必须排除 DECORATIONS：否则它会用上次保存的 decorated=true 覆盖配置里的无边框设置。
    let state_flags = tauri_plugin_window_state::StateFlags::all()
        & !tauri_plugin_window_state::StateFlags::DECORATIONS;

    tauri::Builder::default()
        .plugin(
            tauri_plugin_window_state::Builder::default()
                .with_state_flags(state_flags)
                // 桌面歌词窗自己存逻辑坐标，且按需打开：交给插件会把「上次显示」
                // 一起恢复，启动时可能被自动弹出来，位置也会被物理像素覆盖。
                .with_denylist(&[desktop_lyrics::LABEL])
                .build(),
        )
        // 全局快捷键：注册/注销由前端经 JS API 调用，回调也回前端统一走播放编排。
        .plugin(tauri_plugin_global_shortcut::Builder::new().build())
        .setup(|app| {
            // 窗口此时已被 window-state 插件恢复过，这里只兜「首次启动 / 恢复出异常小尺寸」。
            ensure_window_size(app.handle());
            let snapshot = state::load_state(&app.handle().clone());
            // 启动阶段只读会话提示文件，不读钥匙串。真正的探测/读取由前端在首帧之后
            // 调用 auth_status / restore_session：界面先出来，需要授权时用户点按钮才弹系统框。
            let hint = store::load_hint(&app.handle().clone());
            app.manage(AppState {
                client: api::Client::new(),
                session: Mutex::new(None),
                hint: Mutex::new(hint),
                close_to_tray: AtomicBool::new(snapshot.close_to_tray),
                discover: Mutex::new(None),
            });

            if let Err(error) = build_tray(&app.handle().clone()) {
                eprintln!("[tray] 托盘创建失败：{error}");
            }

            // 系统媒体控制（封面 / 标题 / 6 个命令）由原生持有：音源也在 Rust 进程，
            // 两者同进程是控制中心认这份 Now Playing 的前提。
            media::install(app.handle().clone());

            // 音频诊断日志：独立写盘线程；播放链路的事件 / 欠载都由这里落盘，供偶发卡顿后回溯。
            audio_log::init(app.handle());

            // 音频输出设备提前打开，省掉第一次播放时的设备初始化等待。
            player::warmup(app.handle());

            // 登录后关闭窗口才按设置隐藏到托盘；未登录（登录页 / 授权页）关闭直接退出，
            // 不把没有会话的应用留在后台占着托盘。
            if let Some(window) = app.get_webview_window(MAIN) {
                let handle = app.handle().clone();
                window.on_window_event(move |event| {
                    if let WindowEvent::CloseRequested { api, .. } = event {
                        let state = handle.state::<AppState>();
                        let signed_in = state
                            .session
                            .lock()
                            .map(|session| session.is_some())
                            .unwrap_or(false);

                        if !signed_in {
                            handle.exit(0);
                        } else if state.close_to_tray.load(Ordering::Relaxed) {
                            api.prevent_close();
                            if let Some(window) = handle.get_webview_window(MAIN) {
                                let _ = window.hide();
                            }
                        }
                    }
                });
            }
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            audio_log::open_audio_log_folder,
            audio_log::mark_audio_stutter,
            pointer::start_window_pointer_watch,
            pointer::stop_window_pointer_watch,
            desktop_lyrics_open_settings,
            desktop_lyrics::desktop_lyrics_open,
            desktop_lyrics::desktop_lyrics_close,
            desktop_lyrics::desktop_lyrics_set_locked,
            desktop_lyrics::desktop_lyrics_status,
            desktop_lyrics::desktop_lyrics_settings,
            desktop_lyrics::desktop_lyrics_save_settings,
            commands::auth_status,
            commands::restore_session,
            commands::forget_session,
            commands::login,
            commands::logout,
            commands::set_close_to_tray,
            commands::open_devtools,
            commands::favorites,
            commands::search,
            commands::search_artists,
            commands::playback,
            commands::favorite_exist,
            commands::set_favorite,
            commands::recent,
            commands::report_play,
            commands::playlists,
            commands::playlist_detail,
            commands::album,
            commands::artist,
            commands::discover,
            commands::lyrics,
            commands::cover_color,
            commands::load_state,
            commands::save_state,
            commands::lyrics_cache_size,
            commands::clear_lyrics_cache,
            player::player_load,
            player::player_interrupt,
            player::player_pause,
            player::player_resume,
            player::player_seek,
            player::player_stop,
            player::player_set_volume,
            player::player_idle,
            player::player_queue_meta,
            player::player_snapshot,
        ])
        .build(tauri::generate_context!())
        .expect("应用启动失败")
        .run(|app, event| {
            // 桌面歌词窗口是隐藏而不是销毁的，退出事件是最后一次可靠的落盘时机。
            if let tauri::RunEvent::Exit = event {
                desktop_lyrics::save_bounds(app);
            }
        });
}
