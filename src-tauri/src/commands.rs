use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;

use serde::Serialize;
use tauri::{AppHandle, State};

use crate::api::{AppError, Client};
use crate::auth::Session;
use crate::cover;
use crate::lyrics::{self, LyricsDoc};
use crate::parse::{self, AlbumMeta, ArtistMeta, Playlist, Track};
use crate::state::{self, PersistedState};
use crate::{login, store};

pub struct AppState {
    pub client: Client,
    pub session: Mutex<Option<Session>>,
    /// 会话提示：钥匙串里有没有会话。None 表示还没探测过；Some(false) 表示用户明确退出。
    pub hint: Mutex<Option<store::SessionHint>>,
    /// 关闭窗口时是否隐藏到托盘，由设置页写入；托盘与窗口事件直接读这里。
    pub close_to_tray: AtomicBool,
    /// 发现页按本地日期缓存：一次生成要打十来个上游请求，不能每次进页面都重算。
    pub discover: Mutex<Option<DiscoverCache>>,
}

impl AppState {
    pub fn session(&self) -> Result<Session, AppError> {
        let guard = self.session.lock().map_err(|_| AppError::auth("会话状态异常"))?;
        guard.clone().ok_or_else(|| AppError::auth("尚未登录"))
    }

    fn set_session(&self, session: Option<Session>) {
        if let Ok(mut guard) = self.session.lock() {
            *guard = session;
        }
    }

    fn set_hint(&self, hint: Option<store::SessionHint>) {
        if let Ok(mut guard) = self.hint.lock() {
            *guard = hint;
        }
    }
}

#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct DiscoverArtist {
    pub id: String,
    pub name: String,
    pub cover_url: Option<String>,
    /// 这个歌手在收藏里占了多少首，前端直接显示「12 首收藏」。
    pub count: i64,
}

#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct DiscoverDaily {
    pub tracks: Vec<Track>,
    /// 本地日期，前端拿它渲染 "Today · 2026-11-29"，也用它判断「今天」有没有变。
    pub day: String,
    /// library：主体是从常听歌手那里挑出的新歌；favorites：素材不够，用收藏补齐。
    pub source: &'static str,
}

#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct DiscoverFeed {
    pub daily: DiscoverDaily,
    pub playlists: Vec<Playlist>,
    pub artists: Vec<DiscoverArtist>,
}

pub struct DiscoverCache {
    day: String,
    /// 这份缓存是按哪个账号的口味算出来的。换账号后必须重算，
    /// 否则同一天里登录的另一个人会看到上一个人的「常听歌手」。
    account: Option<String>,
    /// 「换一批」的轮次，只存内存：重启后回到当天第一版，用户感知不到差别。
    rotation: u64,
    feed: DiscoverFeed,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AuthStatus {
    authenticated: bool,
    account_label: Option<String>,
    music_expire_time: Option<String>,
    /// 钥匙串里有保存的会话（包括还没授权读取的情况）。
    has_session: bool,
    /// 有会话，但还没拿到钥匙串读取授权：前端应停在应用内授权页。
    needs_authorization: bool,
}

fn status_of(
    session: Option<&Session>,
    hint: Option<&store::SessionHint>,
    needs_authorization: bool,
) -> AuthStatus {
    if let Some(session) = session {
        return AuthStatus {
            authenticated: true,
            account_label: session.account_label(),
            music_expire_time: session.expire_time.clone(),
            has_session: true,
            needs_authorization: false,
        };
    }

    let has_session = needs_authorization || hint.map(|hint| hint.has_session).unwrap_or(false);
    AuthStatus {
        authenticated: false,
        account_label: hint.and_then(|hint| hint.account_label.clone()),
        music_expire_time: hint.and_then(|hint| hint.expire_time.clone()),
        has_session,
        needs_authorization,
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Page {
    items: Vec<Track>,
    next_start: i64,
    has_more: bool,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Playback {
    url: String,
    actual_quality: String,
    content_type: Option<String>,
    duration_seconds: Option<f64>,
}

/// 启动时的状态判断。已经登录（内存里有会话）就直接返回；
/// 用户明确退出过（Some(false)）就不再碰钥匙串；否则做一次不弹系统框的探测。
/// 探测在所有窗口先绘制的下一帧之后才由前端调用，所以启动时不会再出现「授权框先于界面」。
#[tauri::command]
pub async fn auth_status(app: AppHandle, state: State<'_, AppState>) -> Result<AuthStatus, AppError> {
    let session = state.session.lock().map_err(|_| AppError::auth("会话状态异常"))?.clone();
    let hint = state.hint.lock().map_err(|_| AppError::auth("会话提示异常"))?.clone();

    if let Some(session) = session {
        return Ok(status_of(Some(&session), hint.as_ref(), false));
    }
    if let Some(hint) = hint.as_ref().filter(|hint| !hint.has_session) {
        return Ok(status_of(None, Some(hint), false));
    }

    let probe = tokio::task::spawn_blocking(store::probe_session)
        .await
        .map_err(|error| AppError::auth(format!("检查系统凭据失败：{error}")))?;
    match probe {
        store::SessionProbe::Found(session) => {
            let hint = store::remember_session(&app, &session);
            let status = status_of(Some(&session), Some(&hint), false);
            state.set_session(Some(session));
            state.set_hint(Some(hint));
            Ok(status)
        }
        store::SessionProbe::Missing => {
            store::clear_hint(&app);
            let hint = store::SessionHint::default();
            let status = status_of(None, Some(&hint), false);
            state.set_session(None);
            state.set_hint(Some(hint));
            Ok(status)
        }
        store::SessionProbe::Locked => {
            // 探到条目但不让静默读：保留账号尾号 / 到期日，停在授权页等用户点击。
            let mut hint = hint.unwrap_or_default();
            hint.has_session = true;
            let _ = store::save_hint(&app, &hint);
            let status = status_of(None, Some(&hint), true);
            state.set_hint(Some(hint));
            Ok(status)
        }
    }
}

/// 用户点「授权并登录」后才走到这里。钥匙串读取会阻塞调用线程，
/// 放到 spawn_blocking 里，不占 Tauri 的异步执行线程；更不会再卡住启动。
#[tauri::command]
pub async fn restore_session(app: AppHandle, state: State<'_, AppState>) -> Result<AuthStatus, AppError> {
    let loaded = tokio::task::spawn_blocking(store::load_session)
        .await
        .map_err(|error| AppError::auth(format!("读取系统凭据失败：{error}")))?;
    match loaded {
        Ok(Some(session)) => {
            let hint = store::remember_session(&app, &session);
            let status = status_of(Some(&session), Some(&hint), false);
            state.set_session(Some(session));
            state.set_hint(Some(hint));
            Ok(status)
        }
        Ok(None) => {
            // 钥匙串里没有条目：清掉提示，让前端回登录页重新扫码。
            store::clear_hint(&app);
            let hint = store::SessionHint::default();
            let status = status_of(None, Some(&hint), false);
            state.set_session(None);
            state.set_hint(Some(hint));
            Ok(status)
        }
        // 用户取消系统授权、钥匙串被锁等：保留提示，让用户可以在授权页重试。
        // 底层错误写日志，界面上只给可操作的提示，不把英文系统错误直接抛给用户。
        Err(message) => {
            eprintln!("[session] {message}");
            Err(AppError::auth(
                "未能读取系统钥匙串。请在系统授权框中选择「允许」或「始终允许」后重试。",
            ))
        }
    }
}

/// 授权页上的「改用扫码登录」：只丢掉本机提示，不删钥匙串。
/// 删除同样需要先读条目，会又弹一次系统授权框；下次登录会覆盖旧会话。
#[tauri::command]
pub async fn forget_session(app: AppHandle, state: State<'_, AppState>) -> Result<AuthStatus, AppError> {
    store::clear_hint(&app);
    let hint = store::SessionHint::default();
    state.set_session(None);
    state.set_hint(Some(hint.clone()));
    if let Ok(mut guard) = state.discover.lock() {
        *guard = None;
    }
    Ok(status_of(None, Some(&hint), false))
}

#[tauri::command]
pub async fn login(app: AppHandle, state: State<'_, AppState>) -> Result<AuthStatus, AppError> {
    let session = login::run_login(&app, &state.client).await?;
    // 系统密钥环不可用时仍保留本次会话，只是重启后需要重新登录。
    // 写入成功才记下「有待恢复会话」的提示；失败就写 false，下次启动直接回登录页。
    let hint = match store::save_session(&session) {
        Ok(()) => Some(store::remember_session(&app, &session)),
        Err(message) => {
            eprintln!("[login] {message}");
            let hint = store::SessionHint::default();
            let _ = store::save_hint(&app, &hint);
            Some(hint)
        }
    };
    let status = status_of(Some(&session), hint.as_ref(), false);
    state.set_session(Some(session));
    state.set_hint(hint);
    Ok(status)
}

#[tauri::command]
pub async fn set_close_to_tray(state: State<'_, AppState>, enabled: bool) -> Result<(), AppError> {
    state.close_to_tray.store(enabled, Ordering::Relaxed);
    Ok(())
}

/// 设置页「打开控制台」：调试前端用。release 构建默认没有 devtools，
/// 依赖 Cargo.toml 里 tauri 的 devtools feature，关掉 feature 后此命令无效果。
#[tauri::command]
pub async fn open_devtools(window: tauri::WebviewWindow) {
    window.open_devtools();
}

#[tauri::command]
pub async fn logout(app: AppHandle, state: State<'_, AppState>) -> Result<(), AppError> {
    store::clear_session();
    store::clear_hint(&app);
    state.set_session(None);
    state.set_hint(Some(store::SessionHint::default()));
    // 推荐是按账号算的，缓存留着会让下一个登录的人在首屏看到上一个人的口味。
    if let Ok(mut guard) = state.discover.lock() {
        *guard = None;
    }
    Ok(())
}

#[tauri::command]
pub async fn favorites(app: AppHandle, state: State<'_, AppState>, start: i64, limit: i64) -> Result<Page, AppError> {
    let session = state.session()?;
    let limit = limit.clamp(1, 100);
    let body = state.client.favorites(&session, start.max(0), limit).await?;
    let raw = parse::array_at(&body, "favoriteInfos");
    // 只在第一页打一次，确认时长与收藏标记在当前账号下是否解析成功。
    if start <= 0 {
        if let Some(first) = raw.as_array().and_then(|items| items.first()) {
            let keys: Vec<&str> = first
                .as_object()
                .map(|map| map.keys().map(|k| k.as_str()).collect())
                .unwrap_or_default();
            lyrics_debug(&app, &format!("[favorites] 首条字段={keys:?}"));
        }
    }
    let count = raw.as_array().map(|a| a.len()).unwrap_or(0) as i64;
    let items = parse::tracks_from(raw);
    if start <= 0 {
        if let Some(first) = items.first() {
            lyrics_debug(
                &app,
                &format!("[favorites] 首条解析 时长={:?} 收藏={}", first.duration_seconds, first.favorite),
            );
        }
    }
    Ok(Page {
        items,
        next_start: start.max(0) + limit,
        has_more: count == limit,
    })
}

#[tauri::command]
pub async fn search(
    state: State<'_, AppState>,
    query: String,
    start: i64,
    limit: i64,
) -> Result<Page, AppError> {
    let keyword = query.trim();
    if keyword.is_empty() {
        return Err(AppError::invalid("搜索词不能为空"));
    }
    let limit = limit.clamp(1, 50);
    let body = state
        .client
        .search(&keyword.chars().take(80).collect::<String>(), start.max(0), limit)
        .await?;
    let raw = parse::array_at(&body, "songSimpleInfos");
    let count = raw.as_array().map(|a| a.len()).unwrap_or(0) as i64;
    Ok(Page {
        items: parse::tracks_from(raw),
        next_start: start.max(0) + limit,
        has_more: body
            .get("hasNextPage")
            .and_then(|v| v.as_bool().or_else(|| v.as_str().map(|s| s == "1")))
            .unwrap_or(count == limit),
    })
}

/// 歌手候选：只服务标题栏的下拉，一次性返回、不分页，所以直接给列表而不是 Page。
/// 候选属于「锦上添花」，失败时前端自己吞掉，不弹错。
#[tauri::command]
pub async fn search_artists(
    state: State<'_, AppState>,
    query: String,
    limit: Option<i64>,
) -> Result<Vec<parse::ArtistHit>, AppError> {
    let keyword = query.trim();
    if keyword.is_empty() {
        return Ok(Vec::new());
    }
    let limit = limit.unwrap_or(6).clamp(1, 20);
    let body = state
        .client
        .search_artists(&keyword.chars().take(80).collect::<String>(), 0, limit)
        .await?;
    Ok(parse::artist_hits_from(&body))
}

#[tauri::command]
pub async fn playback(
    state: State<'_, AppState>,
    track_id: String,
    quality: String,
) -> Result<Playback, AppError> {
    let session = state.session()?;
    let body = state.client.playback(&session, &track_id, &quality).await?;
    let url = body
        .get("fileURL")
        .and_then(|v| v.as_str())
        .filter(|u| !u.is_empty())
        .ok_or_else(|| AppError::invalid("服务端未返回音频地址"))?;
    if !parse::is_safe_resource_url(url) {
        return Err(AppError::invalid("服务端返回了不在白名单内的音频地址"));
    }
    let actual_quality = match body.get("playQuality").and_then(|v| v.as_str().map(|s| s.to_string()).or_else(|| v.as_i64().map(|n| n.to_string()))) {
        Some(q) if q == "1" => "standard",
        Some(q) if q == "3" => "lossless",
        _ => "unknown",
    };
    Ok(Playback {
        url: url.to_string(),
        actual_quality: actual_quality.to_string(),
        content_type: body.get("type").and_then(|v| v.as_str()).map(|s| s.to_string()),
        duration_seconds: body
            .get("songInfo")
            .and_then(|s| s.get("duration"))
            .and_then(|d| d.as_f64().or_else(|| d.as_str().and_then(|s| s.parse().ok()))),
    })
}

#[tauri::command]
pub async fn favorite_exist(state: State<'_, AppState>, track_id: String) -> Result<bool, AppError> {
    let session = state.session()?;
    state.client.favorite_exist(&session, &track_id).await
}

#[tauri::command]
pub async fn set_favorite(
    state: State<'_, AppState>,
    track_id: String,
    favorite: bool,
) -> Result<(), AppError> {
    let session = state.session()?;
    state.client.set_favorite(&session, &track_id, favorite).await
}

#[tauri::command]
pub async fn recent(state: State<'_, AppState>) -> Result<Vec<Track>, AppError> {
    let session = state.session()?;
    let body = state.client.recent(&session).await?;
    Ok(parse::tracks_from(parse::array_at(&body, "contentSimpleInfos")))
}

/// 播放历史上报：前端在真实收听达阈值后调用一次。
/// 这是写操作，失败就失败——它只影响账号历史里有没有这条记录，不该打断播放，也不重试。
#[tauri::command]
pub async fn report_play(
    state: State<'_, AppState>,
    track_id: String,
    title: String,
    listened_seconds: f64,
    song_duration_seconds: Option<f64>,
) -> Result<(), AppError> {
    let session = state.session()?;
    let id = track_id.trim();
    if id.is_empty() {
        return Ok(());
    }
    let entry = crate::api::RecentPlayEntry::new(
        id,
        title.trim(),
        listened_seconds,
        song_duration_seconds,
    );
    // 0 秒等于没听，别往账号里塞一条空记录。
    if entry.duration <= 0 {
        return Ok(());
    }
    state.client.report_play(&session, entry).await.map(|_| ())
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PlaylistPage {
    playlist: Option<Playlist>,
    items: Vec<Track>,
    next_start: i64,
    has_more: bool,
}

#[tauri::command]
pub async fn playlists(state: State<'_, AppState>) -> Result<Vec<Playlist>, AppError> {
    let session = state.session()?;
    // 发现接口把歌曲和歌单混在一页，翻到短页或没有新条目就停，最多 5 页。
    let mut collected: Vec<serde_json::Value> = Vec::new();
    let mut seen = std::collections::HashSet::new();
    const PAGE: i64 = 200;
    for page in 0..5 {
        let body = state.client.library(&session, page * PAGE, PAGE).await?;
        let items = parse::array_at(&body, "favoriteInfos");
        let Some(entries) = items.as_array() else { break };
        let mut fresh = 0usize;
        for entry in entries {
            let key = format!(
                "{}:{}",
                parse::content_type_of(entry).unwrap_or_default(),
                entry.get("contentID").and_then(|v| v.as_str()).unwrap_or_default()
            );
            if seen.insert(key) {
                fresh += 1;
                collected.push(entry.clone());
            }
        }
        if (entries.len() as i64) < PAGE || fresh == 0 {
            break;
        }
    }
    Ok(parse::playlists_from_entries(&serde_json::Value::Array(collected)))
}

#[tauri::command]
pub async fn playlist_detail(
    state: State<'_, AppState>,
    playlist_id: String,
    kind: String,
    start: i64,
    limit: i64,
) -> Result<PlaylistPage, AppError> {
    let session = state.session()?;
    let limit = limit.clamp(1, 100);
    let start = start.max(0);
    let (playlist, items, item_count) = match kind.as_str() {
        "owned" => parse::owned_playlist_from(
            &state.client.playlist_detail(&session, &playlist_id, start, limit).await?,
        ),
        "collected" => parse::public_playlist_from(
            &state.client.public_playlist(&playlist_id, start, limit).await?,
        ),
        "chart" => return Err(AppError::invalid("暂不支持榜单详情")),
        _ => return Err(AppError::invalid("未知的歌单类型")),
    };
    if playlist.is_none() {
        return Err(AppError::invalid("歌单信息不完整，无法显示"));
    }
    Ok(PlaylistPage {
        playlist,
        items,
        next_start: start + limit,
        has_more: item_count as i64 == limit,
    })
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AlbumPage {
    album: AlbumMeta,
    items: Vec<Track>,
    next_start: i64,
    has_more: bool,
}

#[tauri::command]
pub async fn album(
    state: State<'_, AppState>,
    album_id: String,
    start: i64,
    limit: i64,
) -> Result<AlbumPage, AppError> {
    let limit = limit.clamp(1, 100);
    let start = start.max(0);
    let (album, items, item_count) =
        parse::album_from(&state.client.album(&album_id, start, limit).await?);
    Ok(AlbumPage { album, items, next_start: start + limit, has_more: item_count as i64 == limit })
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ArtistPage {
    artist: ArtistMeta,
    items: Vec<Track>,
    albums: Vec<parse::AlbumCard>,
}

#[tauri::command]
pub async fn artist(state: State<'_, AppState>, artist_id: String) -> Result<ArtistPage, AppError> {
    // 歌手详情曲目最多 100 首且不支持分页（精选取前 20），但专辑列表给到 albumNum=100
    // 能一次拿全（实测 41 张），全部歌曲页据此逐张专辑增量加载。
    let (artist, items, albums) = parse::artist_from(&state.client.artist(&artist_id, 100, 100).await?);
    Ok(ArtistPage { artist, items, albums })
}

/// 收藏取样上限：发现页只用前 200 首统计歌手，足以覆盖常听范围，再多只会拖慢首屏。
const DISCOVER_FAVORITES_LIMIT: i64 = 200;
/// 取样歌手数量与每人拉取的歌曲数：30 首 × 6 人 = 180 首候选池，剔除已收藏后仍够挑 30 首新歌。
const DISCOVER_ARTIST_SAMPLE: usize = 6;
const DISCOVER_ARTIST_SONGS: i64 = 30;
/// 每日推荐条数。
const DISCOVER_MIX_SIZE: usize = 30;
/// 精选歌单最多展示这么多张：4 个关键词各搜 12 条，全铺开会把页面拉得很长。
const DISCOVER_PLAYLIST_CAP: usize = 18;

/// 今日推荐不调官方推荐接口（它对任何可推导的请求体都返回拒绝），而是从账号自己的收藏反推：
/// 收藏里出现最多的歌手 → 拉他们的歌 → 剔掉已收藏的 → 按「账号 + 日期 + 轮次」确定性洗牌。
/// 素材不足时用收藏补齐，并把 source 标成 favorites，前端据此换一句说明。
#[tauri::command]
pub async fn discover(state: State<'_, AppState>, refresh: bool) -> Result<DiscoverFeed, AppError> {
    let session = state.session()?;
    let day = parse::local_day_key();
    let account = session.sns_user_id.clone();

    let rotation = {
        let mut guard = state.discover.lock().map_err(|_| AppError::invalid("推荐缓存状态异常"))?;
        // 「今天的」和「这个人的」两个条件都得满足才算命中；跨天或换账号都重算。
        let same = matches!(
            guard.as_ref(),
            Some(cache) if cache.day == day && cache.account == account
        );
        if same && !refresh {
            let feed = guard.as_ref().map(|cache| cache.feed.clone());
            return feed.ok_or_else(|| AppError::invalid("推荐缓存读取失败"));
        }
        if same {
            let cache = guard.as_mut().ok_or_else(|| AppError::invalid("推荐缓存读取失败"))?;
            cache.rotation += 1;
            cache.rotation
        } else {
            // 隔天、换账号（或本次启动第一次进来）：旧缓存作废，轮次归零。
            *guard = None;
            0
        }
    };

    let body = state.client.favorites(&session, 0, DISCOVER_FAVORITES_LIMIT).await?;
    let favorites = parse::tracks_from(parse::array_at(&body, "favoriteInfos"));

    // 收藏里出现次数最多的歌手。没有 id 的艺人不进统计，否则点进去是死链。
    let mut ranked: Vec<DiscoverArtist> = Vec::new();
    let mut at_index: std::collections::HashMap<String, usize> = std::collections::HashMap::new();
    for track in &favorites {
        for artist in &track.artists {
            let Some(id) = artist.id.as_ref() else { continue };
            match at_index.get(id) {
                Some(&at) => ranked[at].count += 1,
                None => {
                    at_index.insert(id.clone(), ranked.len());
                    ranked.push(DiscoverArtist {
                        id: id.clone(),
                        name: artist.name.clone(),
                        cover_url: None,
                        count: 1,
                    });
                }
            }
        }
    }
    // 稳定排序：次数相同的歌手按收藏里先出现的顺序排，结果可预测。
    ranked.sort_by(|a, b| b.count.cmp(&a.count));
    let mut artists: Vec<DiscoverArtist> = ranked.into_iter().take(DISCOVER_ARTIST_SAMPLE).collect();

    // 精选歌单：4 个关键词并发搜，任何一个失败都只是少几张卡片，不影响整页。
    let keywords = parse::pick_playlist_keywords(&day, rotation);
    let searches = futures::future::join_all(
        keywords.iter().map(|keyword| state.client.search_playlists(keyword, 0, 12)),
    )
    .await;
    let mut playlists: Vec<Playlist> = Vec::new();
    let mut seen: std::collections::HashSet<String> = std::collections::HashSet::new();
    for body in searches.into_iter().flatten() {
        for playlist in parse::playlist_cards_from(&body) {
            if seen.insert(playlist.id.clone()) {
                playlists.push(playlist);
            }
        }
    }
    playlists.truncate(DISCOVER_PLAYLIST_CAP);

    // 常听歌手的歌，顺手把头像补上（收藏条目里通常没有艺人头像）。
    let details = futures::future::join_all(
        artists.iter().map(|artist| state.client.artist(&artist.id, DISCOVER_ARTIST_SONGS, 1)),
    )
    .await;
    let mut known: std::collections::HashSet<String> =
        favorites.iter().map(|track| track.id.clone()).collect();
    let mut fresh: Vec<Track> = Vec::new();
    for (at, body) in details.into_iter().enumerate() {
        let Ok(body) = body else { continue };
        let (meta, tracks, _) = parse::artist_from(&body);
        if let (Some(cover), Some(artist)) = (meta.cover_url, artists.get_mut(at)) {
            artist.cover_url = Some(cover);
        }
        for track in tracks {
            if known.insert(track.id.clone()) {
                fresh.push(track);
            }
        }
    }

    let seed = format!(
        "{}:{day}:{rotation}",
        session.sns_user_id.as_deref().unwrap_or("local")
    );
    let mut daily = parse::seeded_shuffle(&fresh, &seed);
    daily.truncate(DISCOVER_MIX_SIZE);
    let mut source = "library";
    if daily.len() < DISCOVER_MIX_SIZE {
        // 新歌不够：用收藏补到 30 首，别让首页出现一个半空的列表。
        let top_up = parse::seeded_shuffle(&favorites, &format!("{day}:topup:{rotation}"));
        for track in top_up {
            if daily.len() >= DISCOVER_MIX_SIZE {
                break;
            }
            if daily.iter().any(|picked| picked.id == track.id) {
                continue;
            }
            daily.push(track);
        }
        if fresh.is_empty() {
            source = "favorites";
        }
    }

    let feed = DiscoverFeed {
        daily: DiscoverDaily { tracks: daily, day: day.clone(), source },
        playlists,
        artists,
    };
    if let Ok(mut guard) = state.discover.lock() {
        *guard = Some(DiscoverCache { day, account, rotation, feed: feed.clone() });
    }
    Ok(feed)
}

/// 仅 debug 构建：把歌词链路的判定过程写到缓存目录，方便定位"没歌词"到底卡在哪一步。
/// 只记录字段名、主机名和数量，不写任何响应内容或完整 URL。
#[cfg(debug_assertions)]
fn lyrics_debug(app: &AppHandle, message: &str) {
    use std::io::Write;
    use tauri::Manager;
    let Ok(dir) = app.path().app_cache_dir() else { return };
    let _ = std::fs::create_dir_all(&dir);
    if let Ok(mut file) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(dir.join("lyrics-debug.log"))
    {
        let _ = writeln!(file, "{message}");
    }
}

#[cfg(not(debug_assertions))]
fn lyrics_debug(_app: &AppHandle, _message: &str) {}

/// 只接受 contentID 完全一致的那一条，绝不按歌名模糊匹配，避免把别人的歌词贴上来。
fn lyrics_from_search(body: &serde_json::Value, track_id: &str) -> Option<(String, String)> {
    let items = body.get("songSimpleInfos")?.as_array()?;
    let hit = items
        .iter()
        .find(|item| item.get("contentID").and_then(|v| v.as_str()) == Some(track_id))?;
    Some((
        lyrics::lyric_address_from(hit).unwrap_or_default(),
        lyrics::inline_lyrics_from(hit).unwrap_or_default(),
    ))
}

/// 从一份响应里按 地址 → 内嵌文本 的顺序取歌词，取到就写缓存。
async fn resolve_lyrics(
    app: &AppHandle,
    state: &State<'_, AppState>,
    track_id: &str,
    body: &serde_json::Value,
) -> Option<LyricsDoc> {
    if let Some(address) = lyrics::lyric_address_from(body) {
        let host = url::Url::parse(&address)
            .ok()
            .and_then(|u| u.host_str().map(str::to_string))
            .unwrap_or_default();
        lyrics_debug(app, &format!("[{track_id}] 歌词地址 host={host}"));
        match state.client.fetch_text(&address, lyrics::max_bytes()).await {
            Ok(raw) => {
                let doc = lyrics::parse(&raw);
                lyrics_debug(
                    app,
                    &format!("[{track_id}] 下载 {} 字节，解析 {} 行，synced={}", raw.len(), doc.lines.len(), doc.synced),
                );
                if doc.synced || !doc.lines.is_empty() {
                    let doc = LyricsDoc { source: Some("online".into()), ..doc };
                    state::write_lyrics(app, track_id, &doc);
                    return Some(doc);
                }
            }
            Err(error) => lyrics_debug(app, &format!("[{track_id}] 下载失败 {:?}", error.message)),
        }
    }
    // 有的响应直接把歌词内嵌在 contentExInfo 里，没有资源地址。
    if let Some(inline) = lyrics::inline_lyrics_from(body) {
        let doc = lyrics::parse(&inline);
        lyrics_debug(app, &format!("[{track_id}] 内嵌歌词 {} 字符，解析 {} 行", inline.len(), doc.lines.len()));
        if doc.synced || !doc.lines.is_empty() {
            let doc = LyricsDoc { source: Some("online".into()), ..doc };
            state::write_lyrics(app, track_id, &doc);
            return Some(doc);
        }
    }
    None
}

#[tauri::command]
pub async fn lyrics(
    app: AppHandle,
    state: State<'_, AppState>,
    track_id: String,
    title: String,
    artist: String,
) -> Result<LyricsDoc, AppError> {
    // 歌词按曲目缓存 90 天，命中就不再走一遍取播放地址 + 下载。
    if let Some(cached) = state::read_lyrics(&app, &track_id) {
        lyrics_debug(&app, &format!("[{track_id}] 命中缓存"));
        return Ok(cached);
    }
    let doc = resolve_track_lyrics(&app, &state, &track_id, &title, &artist).await?;
    if doc.synced || !doc.lines.is_empty() {
        state::write_lyrics(&app, &track_id, &doc);
    }
    Ok(doc)
}

/// 当前歌曲封面主色调。前端 canvas 读不到部分 CDN 的像素，取色放在 Rust。
/// 失败返回 null，由前端决定用什么底色兜底，不弹错。
#[tauri::command]
pub async fn cover_color(
    state: State<'_, AppState>,
    url: String,
) -> Result<Option<cover::CoverColor>, AppError> {
    Ok(cover::dominant_color(&state.client, &url).await)
}

/// 歌词解析主流程，命令与 debug 自检共用。
async fn resolve_track_lyrics(
    app: &AppHandle,
    state: &State<'_, AppState>,
    track_id: &str,
    title: &str,
    artist: &str,
) -> Result<LyricsDoc, AppError> {
    let session = state.session()?;

    // 1) 播放响应。两种音质都试：有的账号只在其中一个音质下回 contentExInfo。
    for quality in ["standard", "lossless"] {
        let body = match state.client.playback(&session, track_id, quality).await {
            Ok(body) => body,
            Err(error) => {
                lyrics_debug(app, &format!("[{track_id}] {quality} 取播放响应失败：{}", error.message));
                continue;
            }
        };
        if let Some(doc) = resolve_lyrics(app, state, track_id, &body).await {
            return Ok(doc);
        }
    }

    // 2) 搜索兜底：列表项里的 contentExInfo 常常带着歌词，按 contentID 精确命中才用。
    let keyword = format!("{} {}", title.trim(), artist.trim()).trim().to_string();
    if !keyword.is_empty() {
        match state.client.search(&keyword, 0, 20).await {
            Ok(body) => match lyrics_from_search(&body, track_id) {
                Some((address, inline)) => {
                    lyrics_debug(
                        app,
                        &format!("[{track_id}] 搜索命中，有地址={} 内嵌={} 字符", !address.is_empty(), inline.len()),
                    );
                    if let Some(doc) = resolve_lyrics_from_parts(app, state, track_id, &address, &inline).await {
                        return Ok(doc);
                    }
                }
                None => lyrics_debug(app, &format!("[{track_id}] 搜索没找到同 ID 条目")),
            },
            Err(error) => lyrics_debug(app, &format!("[{track_id}] 搜索兜底失败：{}", error.message)),
        }
    }

    lyrics_debug(app, &format!("[{track_id}] 全部来源都没有歌词"));
    Ok(LyricsDoc { synced: false, lines: Vec::new(), source: None })
}


async fn resolve_lyrics_from_parts(
    app: &AppHandle,
    state: &State<'_, AppState>,
    track_id: &str,
    address: &str,
    inline: &str,
) -> Option<LyricsDoc> {
    if !address.is_empty() {
        if let Ok(raw) = state.client.fetch_text(address, lyrics::max_bytes()).await {
            let doc = lyrics::parse(&raw);
            if doc.synced || !doc.lines.is_empty() {
                let doc = LyricsDoc { source: Some("online".into()), ..doc };
                state::write_lyrics(app, track_id, &doc);
                return Some(doc);
            }
        }
    }
    if !inline.is_empty() {
        let doc = lyrics::parse(inline);
        if doc.synced || !doc.lines.is_empty() {
            let doc = LyricsDoc { source: Some("online".into()), ..doc };
            state::write_lyrics(app, track_id, &doc);
            return Some(doc);
        }
    }
    None
}

#[tauri::command]
pub async fn load_state(app: AppHandle) -> Result<PersistedState, AppError> {
    Ok(state::load_state(&app))
}

#[tauri::command]
pub async fn save_state(app: AppHandle, snapshot: PersistedState) -> Result<(), AppError> {
    state::save_state(&app, &snapshot).map_err(|message| AppError::invalid(format!("保存状态失败：{message}")))
}

#[tauri::command]
pub async fn lyrics_cache_size(app: AppHandle) -> Result<u64, AppError> {
    Ok(state::lyrics_cache_size(&app))
}

#[tauri::command]
pub async fn clear_lyrics_cache(app: AppHandle) -> Result<u64, AppError> {
    Ok(state::clear_lyrics_cache(&app))
}
