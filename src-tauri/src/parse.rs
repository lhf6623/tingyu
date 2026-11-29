use serde::{Deserialize, Serialize};
use serde_json::Value;

const ALLOWED_SUFFIXES: [&str; 3] = [".dbankcdn.cn", ".tingmall.com", ".kuke.com"];

/// 音频与封面共用的 CDN 白名单：必须 https、无端口、无账号密码。
pub fn is_safe_resource_url(raw: &str) -> bool {
    let Ok(parsed) = url::Url::parse(raw) else {
        return false;
    };
    if parsed.scheme() != "https"
        || !parsed.username().is_empty()
        || parsed.password().is_some()
        || parsed.port().is_some()
    {
        return false;
    }
    match parsed.host_str() {
        Some(host) => {
            let host = host.to_ascii_lowercase();
            ALLOWED_SUFFIXES
                .iter()
                .any(|suffix| host.ends_with(suffix) && host.len() > suffix.len())
        }
        None => false,
    }
}

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Artist {
    pub id: Option<String>,
    pub name: String,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Album {
    pub id: String,
    pub title: String,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Track {
    pub id: String,
    pub title: String,
    pub artists: Vec<Artist>,
    pub album: Option<Album>,
    pub cover_url: Option<String>,
    pub duration_seconds: Option<f64>,
    pub available: bool,
    /// 服务端直接给的收藏标记（`isFavorite`），列表首屏就能据此点亮红心。
    #[serde(default)]
    pub favorite: bool,
}

fn text(value: Option<&Value>) -> Option<String> {
    value
        .and_then(|v| v.as_str())
        .map(|s| s.trim())
        .filter(|s| !s.is_empty())
        .map(|s| s.to_string())
}

fn at<'a>(value: &'a Value, key: &str) -> Option<&'a Value> {
    value.get(key).filter(|v| !v.is_null())
}

fn numeric(value: Option<&Value>) -> Option<f64> {
    let raw = value?;
    if raw.is_boolean() {
        return None;
    }
    let parsed = match raw {
        Value::Number(n) => n.as_f64()?,
        Value::String(s) => s.parse::<f64>().ok()?,
        _ => return None,
    };
    (parsed.is_finite() && parsed >= 0.0).then_some(parsed)
}

/// 艺人优先取 artistNamePairs（带 id），没有才退回 artistName 整体作为一个显示名，
/// 不按逗号硬切，否则会丢掉艺名里的分隔信息。
fn artists_from(value: &Value) -> Vec<Artist> {
    let mut artists: Vec<Artist> = at(value, "artistNamePairs")
        .and_then(|v| v.as_array())
        .map(|pairs| {
            pairs
                .iter()
                .filter_map(|pair| {
                    let name = text(at(pair, "artistName").or_else(|| at(pair, "name")))?;
                    let id = text(at(pair, "artistID").or_else(|| at(pair, "id")));
                    Some(Artist { id, name })
                })
                .collect()
        })
        .unwrap_or_default();

    if artists.is_empty() {
        if let Some(name) = text(at(value, "artistName").or_else(|| at(value, "singerName"))) {
            let ids: Vec<String> = at(value, "artistID")
                .and_then(|v| v.as_array())
                .map(|arr| arr.iter().filter_map(|i| text(Some(i))).collect())
                .unwrap_or_default();
            // 实测没有 artistNamePairs 时，artistName 是 "A/B/C"，artistID 是等长的 ID 数组。
            // 只有两边数量对得上才拆，避免把名字里真的带斜杠的艺人切碎。
            let names: Vec<String> = name
                .split('/')
                .map(|part| part.trim().to_string())
                .filter(|part| !part.is_empty())
                .collect();
            if names.len() > 1 && names.len() == ids.len() {
                artists = names
                    .into_iter()
                    .zip(ids)
                    .map(|(name, id)| Artist { id: Some(id), name })
                    .collect();
            } else {
                let id = if ids.len() == 1 { Some(ids[0].clone()) } else { None };
                artists.push(Artist { id, name });
            }
        }
    }
    artists
}

fn cover_from(value: &Value) -> Option<String> {
    let picture = at(value, "picture");
    let candidates = [
        picture.and_then(|p| at(p, "bigImgURL")),
        picture.and_then(|p| at(p, "middleImgURL")),
        picture.and_then(|p| at(p, "smallImgURL")),
        at(value, "coverUrl"),
        at(value, "cover"),
    ];
    candidates
        .into_iter()
        .filter_map(|v| text(v))
        .find(|url| is_safe_resource_url(url))
}

const DURATION_KEYS: [&str; 12] = [
    "duration", "songDuration", "contentTime", "timeLength", "totalTime", "playTime",
    // 歌单 / 专辑详情里常见的时长字段名，收藏接口用的是前面几个
    "durationMs", "songDurationMs", "timing", "length", "songLength", "musicDuration",
];

/// 10 小时以上的数值按毫秒处理——单曲不可能这么长，但毫秒值几乎必然超过这个门槛。
fn normalize_duration(raw: f64) -> Option<f64> {
    if !raw.is_finite() || raw <= 0.0 {
        return None;
    }
    Some(if raw > 36_000.0 { raw / 1000.0 } else { raw })
}

/// 收藏列表这类响应把时长埋在 `contentExInfo`（JSON 字符串）里，逐层找不到就深搜。
fn deep_duration(value: &Value, depth: usize) -> Option<f64> {
    if depth > 3 {
        return None;
    }
    if let Some(map) = value.as_object() {
        for key in DURATION_KEYS {
            if let Some(seconds) = numeric(map.get(key)).and_then(normalize_duration) {
                return Some(seconds);
            }
        }
        for child in map.values() {
            if let Some(seconds) = deep_duration(child, depth + 1) {
                return Some(seconds);
            }
        }
    }
    None
}

fn content_extra(value: &Value) -> Option<Value> {
    match value.get("contentExInfo") {
        Some(Value::String(raw)) => serde_json::from_str::<Value>(raw).ok(),
        Some(v) if v.is_object() => Some(v.clone()),
        _ => None,
    }
}

fn duration_seconds(value: &Value) -> Option<f64> {
    for key in DURATION_KEYS {
        if let Some(seconds) = numeric(at(value, key)).and_then(normalize_duration) {
            return Some(seconds);
        }
    }
    // 先搜 contentExInfo（收藏列表埋这里），再对整个曲目对象深搜兜底。
    // 歌单详情的时长可能在别的嵌套层，只搜 contentExInfo 会漏。
    if let Some(seconds) = content_extra(value).and_then(|extra| deep_duration(&extra, 0)) {
        return Some(seconds);
    }
    deep_duration(value, 0)
}

fn favorite_flag(value: &Value) -> bool {
    match value.get("isFavorite") {
        Some(Value::Bool(flag)) => *flag,
        Some(Value::Number(num)) => num.as_i64() == Some(1),
        Some(Value::String(text)) => text == "1" || text.eq_ignore_ascii_case("true"),
        _ => false,
    }
}

pub fn track_from(value: &Value) -> Option<Track> {
    let id = text(at(value, "contentID").or_else(|| at(value, "contentId")).or_else(|| at(value, "songCode")))?;
    let title = text(at(value, "contentName").or_else(|| at(value, "songName")))?;
    let album_id = text(
        at(value, "albumID")
            .or_else(|| at(value, "albumId"))
            .or_else(|| at(value, "albumNamePair").and_then(|p| at(p, "id")))
            .or_else(|| at(value, "albumNamePair").and_then(|p| at(p, "albumID"))),
    );
    let album_title = text(
        at(value, "albumName")
            .or_else(|| at(value, "albumNamePair").and_then(|p| at(p, "name")))
            .or_else(|| at(value, "albumNamePair").and_then(|p| at(p, "albumName"))),
    );
    Some(Track {
        id,
        title,
        artists: artists_from(value),
        album: match (album_id, album_title) {
            (Some(id), Some(title)) => Some(Album { id, title }),
            _ => None,
        },
        cover_url: cover_from(value),
        duration_seconds: duration_seconds(value),
        available: true,
        favorite: favorite_flag(value),
    })
}

pub fn tracks_from(value: &Value) -> Vec<Track> {
    value
        .as_array()
        .map(|items| items.iter().filter_map(track_from).collect())
        .unwrap_or_default()
}

pub fn array_at<'a>(value: &'a Value, key: &str) -> &'a Value {
    value.get(key).unwrap_or(&Value::Null)
}

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Playlist {
    pub id: String,
    pub title: String,
    pub cover_url: Option<String>,
    pub count: Option<f64>,
    pub kind: String,
    pub description: Option<String>,
}

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct AlbumCard {
    pub id: String,
    pub title: String,
    pub cover_url: Option<String>,
    pub count: Option<f64>,
}

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct AlbumMeta {
    pub id: String,
    pub title: String,
    pub cover_url: Option<String>,
    pub artists: Vec<Artist>,
    pub count: Option<f64>,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct ArtistMeta {
    pub id: String,
    pub name: String,
    pub cover_url: Option<String>,
    pub count: Option<f64>,
}

/// 1 歌曲、4 收藏歌单、5 自建歌单、7 榜单；其余类型保留但标 unknown，不猜语义。
fn kind_of(content_type: Option<&str>) -> &'static str {
    match content_type {
        Some("4") => "collected",
        Some("5") => "owned",
        Some("7") => "chart",
        _ => "unknown",
    }
}

pub fn content_type_of(value: &Value) -> Option<String> {
    match value.get("contentType") {
        Some(Value::String(s)) => Some(s.clone()),
        Some(Value::Number(n)) => Some(n.to_string()),
        _ => None,
    }
}

fn playlist_with_kind(value: &Value, kind: &'static str) -> Option<Playlist> {
    let id = text(
        at(value, "contentID")
            .or_else(|| at(value, "contentId"))
            .or_else(|| at(value, "musicListID")),
    )?;
    let title = text(at(value, "contentName").or_else(|| at(value, "name")))?;
    Some(Playlist {
        id,
        title,
        cover_url: cover_from(value),
        count: numeric(
            at(value, "totalCount").or_else(|| at(value, "songCount")).or_else(|| at(value, "count")),
        ),
        kind: kind.to_string(),
        description: text(at(value, "listDesc").or_else(|| at(value, "description"))),
    })
}

pub fn playlist_from(value: &Value) -> Option<Playlist> {
    let kind = kind_of(content_type_of(value).as_deref());
    playlist_with_kind(value, kind)
}

/// 歌单发现接口把歌曲和各类歌单混在一页里，这里按 contentType 过滤并去重。
pub fn playlists_from_entries(array: &Value) -> Vec<Playlist> {
    let mut seen = std::collections::HashSet::new();
    array
        .as_array()
        .map(|items| {
            items
                .iter()
                .filter(|item| content_type_of(item).as_deref() != Some("1"))
                .filter_map(|item| {
                    let id = text(
                        at(item, "contentID")
                            .or_else(|| at(item, "contentId"))
                            .or_else(|| at(item, "musicListID")),
                    )?;
                    let key = format!("{}:{id}", content_type_of(item).unwrap_or_default());
                    if !seen.insert(key) {
                        return None;
                    }
                    playlist_from(item)
                })
                .collect()
        })
        .unwrap_or_default()
}

/// 歌单搜索结果（`musicListSimpleInfos`）。搜索结果不带 contentType，若原样交给
/// playlist_detail 会落到「未知的歌单类型」直接报错，所以这里统一按公开歌单（collected）
/// 标注，详情走 public_playlist 那条分支。
pub fn playlist_cards_from(body: &Value) -> Vec<Playlist> {
    let mut seen = std::collections::HashSet::new();
    array_at(body, "musicListSimpleInfos")
        .as_array()
        .map(|items| {
            items
                .iter()
                .filter_map(|item| {
                    let playlist = playlist_with_kind(item, "collected")?;
                    if !seen.insert(playlist.id.clone()) {
                        return None;
                    }
                    Some(playlist)
                })
                .collect()
        })
        .unwrap_or_default()
}

/// 自建歌单详情：playListInfoEx.playListInfo + playListSongInfoList
pub fn owned_playlist_from(body: &Value) -> (Option<Playlist>, Vec<Track>, usize) {
    let detail = body.get("playListInfoEx");
    let playlist = detail
        .and_then(|d| d.get("playListInfo"))
        .and_then(|info| playlist_with_kind(info, "owned"));
    let songs = detail.map(|d| array_at(d, "playListSongInfoList")).unwrap_or(&Value::Null);
    let count = songs.as_array().map(|a| a.len()).unwrap_or(0);
    (playlist, tracks_from(songs), count)
}

/// 公开/收藏歌单详情：musicListInfoEx.musicListDetail + songSimpleInfos
pub fn public_playlist_from(body: &Value) -> (Option<Playlist>, Vec<Track>, usize) {
    let detail = body.get("musicListInfoEx");
    let playlist = detail.and_then(|d| d.get("musicListDetail")).and_then(|info| {
        let kind = kind_of(content_type_of(info).as_deref().or(Some("4")));
        playlist_with_kind(info, kind)
    });
    let songs = detail.map(|d| array_at(d, "songSimpleInfos")).unwrap_or(&Value::Null);
    let count = songs.as_array().map(|a| a.len()).unwrap_or(0);
    (playlist, tracks_from(songs), count)
}

pub fn album_from(body: &Value) -> (AlbumMeta, Vec<Track>, usize) {
    let detail = body.get("albumInfoEx");
    let info = detail.and_then(|d| d.get("albumInfo"));
    let songs = detail.map(|d| array_at(d, "songSimpleInfos")).unwrap_or(&Value::Null);
    let count = songs.as_array().map(|a| a.len()).unwrap_or(0);
    // 实测专辑详情字段是 contentID/contentName，艺人在 artistSimpleInfos（不是 albumCode/albumName/artistName）。
    let artists: Vec<Artist> = info
        .and_then(|i| at(i, "artistSimpleInfos"))
        .and_then(|v| v.as_array())
        .map(|items| {
            items
                .iter()
                .filter_map(|entry| {
                    let name = text(at(entry, "contentName").or_else(|| at(entry, "artistName")))?;
                    Some(Artist {
                        id: text(at(entry, "contentID").or_else(|| at(entry, "artistID"))),
                        name,
                    })
                })
                .collect::<Vec<Artist>>()
        })
        .unwrap_or_else(|| {
            // 老接口没有 artistSimpleInfos 时，退回 artistName（可能是 "A/B" + ID 数组）。
            info.map(artists_from).unwrap_or_default()
        });
    let album = AlbumMeta {
        id: info
            .and_then(|i| {
                text(
                    at(i, "albumCode")
                        .or_else(|| at(i, "contentID"))
                        .or_else(|| at(i, "albumID")),
                )
            })
            .unwrap_or_default(),
        title: info
            .and_then(|i| text(at(i, "albumName").or_else(|| at(i, "contentName"))))
            .unwrap_or_default(),
        cover_url: info.and_then(cover_from),
        artists,
        count: info.and_then(|i| numeric(at(i, "songCount").or_else(|| at(i, "totalCount")))),
    };
    (album, tracks_from(songs), count)
}

/// 搜索候选里的歌手条目。和歌手详情不同：ID 在 contentID（不是 artistCode）、
/// 风格在 subTitle、歌曲数在 onlineCount（不是 songNum），artistID 是空数组。
#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct ArtistHit {
    pub id: String,
    pub name: String,
    pub cover_url: Option<String>,
    /// 风格标签，如「流行」；搜不到就是 None，界面上不占位。
    pub style: Option<String>,
    pub count: Option<f64>,
}

/// 歌手搜索结果（contentType=3 的 `artistSimpleInfos`）。缺 id 或名字的条目直接丢掉：
/// 没有 id 点进去会是一个空白歌手页，比不显示更糟。
pub fn artist_hits_from(body: &Value) -> Vec<ArtistHit> {
    let mut seen = std::collections::HashSet::new();
    array_at(body, "artistSimpleInfos")
        .as_array()
        .map(|items| {
            items
                .iter()
                .filter_map(|item| {
                    let id = text(
                        at(item, "contentID")
                            .or_else(|| at(item, "artistCode"))
                            .or_else(|| at(item, "artistID")),
                    )?;
                    let name = text(at(item, "contentName").or_else(|| at(item, "artistName")))?;
                    if !seen.insert(id.clone()) {
                        return None;
                    }
                    Some(ArtistHit {
                        id,
                        name,
                        cover_url: cover_from(item),
                        style: text(at(item, "subTitle")),
                        count: numeric(at(item, "onlineCount").or_else(|| at(item, "songNum"))),
                    })
                })
                .collect()
        })
        .unwrap_or_default()
}

pub fn artist_from(body: &Value) -> (ArtistMeta, Vec<Track>, Vec<AlbumCard>) {
    let detail = body.get("artistInfoEx");
    let info = detail.and_then(|d| d.get("artistInfo"));
    let artist = ArtistMeta {
        id: info
            .and_then(|i| {
                text(
                    at(i, "artistCode")
                        .or_else(|| at(i, "contentID"))
                        .or_else(|| at(i, "artistID")),
                )
            })
            .unwrap_or_default(),
        name: info.and_then(|i| text(at(i, "artistName"))).unwrap_or_default(),
        cover_url: info.and_then(cover_from),
        count: info.and_then(|i| numeric(at(i, "songNum").or_else(|| at(i, "onlineCount")))),
    };
    let albums = detail
        .map(|d| array_at(d, "albumSimpleInfos"))
        .and_then(|v| v.as_array())
        .map(|items| {
            items
                .iter()
                .filter_map(|entry| {
                    // 实测歌手详情里的专辑只有 contentID/contentName/totalCount，没有 albumCode。
                    let id = text(
                        at(entry, "albumCode")
                            .or_else(|| at(entry, "contentID"))
                            .or_else(|| at(entry, "albumID")),
                    )?;
                    let title = text(
                        at(entry, "albumName").or_else(|| at(entry, "contentName")),
                    )?;
                    Some(AlbumCard {
                        id,
                        title,
                        cover_url: cover_from(entry),
                        count: numeric(at(entry, "songCount").or_else(|| at(entry, "totalCount"))),
                    })
                })
                .collect()
        })
        .unwrap_or_default();
    let tracks = detail
        .map(|d| tracks_from(array_at(d, "songSimpleInfos")))
        .unwrap_or_default();
    (artist, tracks, albums)
}

/// 发现页轮换的关键词池。取 4 个按日期变，用户点「换一批」时再按轮次错开。
const DISCOVER_KEYWORDS: [&str; 20] = [
    "华语流行", "轻音乐", "经典老歌", "民谣", "粤语", "摇滚", "爵士", "电子", "古风", "ACG",
    "器乐", "R&B", "说唱", "影视原声", "怀旧", "治愈", "深夜", "通勤", "运动", "国风",
];

/// 按日期 + 轮次从池子里取 4 个关键词。步长 5 与 20 个词互质，四次取样不会撞在一起。
pub fn pick_playlist_keywords(day: &str, rotation: u64) -> Vec<String> {
    let pool = DISCOVER_KEYWORDS.len() as i64;
    let seed: i64 = day.chars().map(|c| c as i64).sum::<i64>() + rotation as i64 * 7;
    let start = seed.rem_euclid(pool);
    let mut picked: Vec<String> = Vec::with_capacity(4);
    let mut step: i64 = 0;
    while picked.len() < 4 {
        let keyword = DISCOVER_KEYWORDS[((start + step * 5).rem_euclid(pool)) as usize];
        if !picked.iter().any(|item| item == keyword) {
            picked.push(keyword.to_string());
        }
        step += 1;
    }
    picked
}

/// 本地日期（YYYY-MM-DD）。发现页按它决定当天的推荐与缓存。
pub fn local_day_key() -> String {
    chrono::Local::now().format("%Y-%m-%d").to_string()
}

/// 确定性洗牌：同一账号同一天看到的顺序完全一致，隔天或换一批才变。
/// 种子用 FNV-1a，洗牌随机数用 mulberry32——和参考实现同算法，便于两边结果对照。
pub fn seeded_shuffle<T: Clone>(items: &[T], seed: &str) -> Vec<T> {
    let mut state: u32 = 2_166_136_261;
    for byte in seed.as_bytes() {
        state = (state ^ u32::from(*byte)).wrapping_mul(16_777_619);
    }
    let mut next = move || {
        state = state.wrapping_add(0x6d2b_79f5);
        let mut t = state;
        t = (t ^ (t >> 15)).wrapping_mul(t | 1);
        t ^= t.wrapping_add((t ^ (t >> 7)).wrapping_mul(t | 61));
        f64::from(t ^ (t >> 14)) / 4_294_967_296.0
    };
    let mut out = items.to_vec();
    for i in (1..out.len()).rev() {
        let j = (next() * (i + 1) as f64) as usize;
        out.swap(i, j);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn artists_split_joined_name_with_matching_ids() {
        let v = json!({
            "artistName": "赵本山/赵大牛/球球",
            "artistID": ["88143", "5317883", "284477"]
        });
        let artists = artists_from(&v);
        assert_eq!(artists.len(), 3);
        assert_eq!(artists[0].id.as_deref(), Some("88143"));
        assert_eq!(artists[2].name, "球球");

        // 数量对不上时保持整体，不把带斜杠的艺名硬拆。
        let v = json!({ "artistName": "A/B", "artistID": ["1"] });
        let artists = artists_from(&v);
        assert_eq!(artists.len(), 1);
        assert_eq!(artists[0].name, "A/B");
    }

    #[test]
    fn artist_meta_reads_content_id_and_song_count() {
        // 实测歌手详情里 id 在 contentID，总数是字符串 songNum，artistID 是空数组。
        let v = json!({
            "artistInfoEx": {
                "artistInfo": {
                    "contentID": "6478",
                    "artistName": "周杰伦",
                    "songNum": "471",
                    "artistID": []
                },
                "songSimpleInfos": [],
                "albumSimpleInfos": []
            }
        });
        let (artist, _, _) = artist_from(&v);
        assert_eq!(artist.id, "6478");
        assert_eq!(artist.count, Some(471.0));
    }

    #[test]
    fn artist_albums_read_content_id_fields() {
        // 实测歌手详情的专辑条目只有 contentID/contentName/totalCount。
        let v = json!({
            "artistInfoEx": {
                "artistInfo": { "contentID": "6478", "artistName": "周杰伦", "songNum": "471" },
                "songSimpleInfos": [],
                "albumSimpleInfos": [
                    { "contentID": "35239276", "contentName": "太阳之子", "totalCount": "13" }
                ]
            }
        });
        let (_, _, albums) = artist_from(&v);
        assert_eq!(albums.len(), 1);
        assert_eq!(albums[0].id, "35239276");
        assert_eq!(albums[0].title, "太阳之子");
        assert_eq!(albums[0].count, Some(13.0));
    }

    #[test]
    fn artist_hits_read_search_fields() {
        // 实测 contentType=3 的条目：id 在 contentID，风格在 subTitle，歌曲数在 onlineCount，
        // 另外带一个空的 artistID 数组和两层嵌套的 experiment 字符串。
        let v = json!({
            "artistSimpleInfos": [
                {
                    "contentID": "6478",
                    "contentName": "周杰伦",
                    "contentType": "3",
                    "subTitle": "流行",
                    "onlineCount": "471",
                    "artistID": [],
                    "picture": { "middleImgURL": "https://contentcenter-drcn.dbankcdn.cn/a.jpg" }
                },
                { "contentID": "16114", "contentName": "林俊杰", "onlineCount": 380 },
                // 重复 id 只保留第一份
                { "contentID": "6478", "contentName": "周杰伦（重复）" },
                // 没有 id 的条目不可点击，丢掉
                { "contentName": "无 ID 歌手" }
            ]
        });
        let hits = artist_hits_from(&v);
        assert_eq!(hits.len(), 2);
        assert_eq!(hits[0].id, "6478");
        assert_eq!(hits[0].name, "周杰伦");
        assert_eq!(hits[0].style.as_deref(), Some("流行"));
        assert_eq!(hits[0].count, Some(471.0));
        assert!(hits[0].cover_url.is_some());
        assert_eq!(hits[1].count, Some(380.0));
        assert_eq!(hits[1].style, None);
    }

    #[test]
    fn artist_hits_tolerate_missing_list() {
        assert!(artist_hits_from(&json!({})).is_empty());
        assert!(artist_hits_from(&json!({ "artistSimpleInfos": null })).is_empty());
    }

    #[test]
    fn album_from_reads_content_id_fields() {
        // 实测专辑详情只有 contentID/contentName，艺人在 artistSimpleInfos。
        let v = json!({
            "albumInfoEx": {
                "albumInfo": {
                    "contentID": "35239276",
                    "contentName": "太阳之子",
                    "totalCount": "13",
                    "artistSimpleInfos": [
                        { "contentID": "6478", "contentName": "周杰伦" }
                    ]
                },
                "songSimpleInfos": []
            }
        });
        let (album, _, _) = album_from(&v);
        assert_eq!(album.id, "35239276");
        assert_eq!(album.title, "太阳之子");
        assert_eq!(album.count, Some(13.0));
        assert_eq!(album.artists.len(), 1);
        assert_eq!(album.artists[0].name, "周杰伦");
        assert_eq!(album.artists[0].id.as_deref(), Some("6478"));
    }

    #[test]
    fn duration_from_flat_field() {
        let v = json!({ "contentID": "x", "contentName": "t", "duration": 200 });
        assert_eq!(duration_seconds(&v), Some(200.0));
    }

    #[test]
    fn duration_from_nested_field() {
        // 歌单详情可能把时长埋在嵌套层，深搜要能兜住
        let v = json!({
            "contentID": "x", "contentName": "t",
            "songInfo": { "durationMs": 205000 },
            "albumInfo": { "songCount": 12 }
        });
        assert_eq!(duration_seconds(&v), Some(205.0));
    }

    #[test]
    fn duration_from_content_ex_info() {
        let v = json!({
            "contentID": "x", "contentName": "t",
            "contentExInfo": "{\"duration\":198}"
        });
        assert_eq!(duration_seconds(&v), Some(198.0));
    }

    #[test]
    fn duration_ignores_non_duration_numbers() {
        // albumInfo.songCount 这类字段不能被误判成时长
        let v = json!({
            "contentID": "x", "contentName": "t",
            "albumInfo": { "songCount": 12, "contentID": "999" }
        });
        assert_eq!(duration_seconds(&v), None);
    }

    #[test]
    fn playlist_cards_from_marks_search_results_as_collected() {
        // 搜索结果没有 contentType。若按 unknown 传下去，详情接口会直接报错，
        // 所以这里必须落到 collected。
        let v = json!({
            "musicListSimpleInfos": [
                { "contentID": "pl-1", "contentName": "华语流行精选", "totalCount": "88" },
                { "contentID": "pl-1", "contentName": "重复条目", "totalCount": "88" },
                { "contentID": "pl-2", "contentName": "深夜治愈", "songCount": 40 }
            ]
        });
        let cards = playlist_cards_from(&v);
        assert_eq!(cards.len(), 2);
        assert_eq!(cards[0].id, "pl-1");
        assert_eq!(cards[0].kind, "collected");
        assert_eq!(cards[0].count, Some(88.0));
        assert_eq!(cards[1].count, Some(40.0));
    }

    #[test]
    fn playlist_cards_from_tolerates_missing_list() {
        assert!(playlist_cards_from(&json!({})).is_empty());
    }

    #[test]
    fn seeded_shuffle_is_stable_per_seed_and_keeps_items() {
        let items: Vec<i32> = (0..40).collect();
        let a = seeded_shuffle(&items, "acct:2026-11-29:0");
        let b = seeded_shuffle(&items, "acct:2026-11-29:0");
        let c = seeded_shuffle(&items, "acct:2026-11-29:1");
        assert_eq!(a, b);
        assert_ne!(a, c);
        let mut sorted = a.clone();
        sorted.sort_unstable();
        assert_eq!(sorted, items);
        // 基准值来自参考实现的 JS 版本（同一算法）。数值变了说明洗牌算法被改动，
        // 会让所有用户当天的推荐顺序整体翻转，需要明确是有意为之。
        assert_eq!(&a[..8], &[34, 37, 16, 1, 22, 36, 28, 32]);
        assert_eq!(&c[..8], &[3, 25, 33, 4, 28, 15, 19, 36]);
    }

    #[test]
    fn pick_playlist_keywords_rotates_without_repeating() {
        let first = pick_playlist_keywords("2026-11-29", 0);
        assert_eq!(first.len(), 4);
        let mut unique = first.clone();
        unique.sort();
        unique.dedup();
        assert_eq!(unique.len(), 4);
        // 同一天同一轮次必须稳定；换一批（轮次 +1）要换到别的词。
        assert_eq!(first, pick_playlist_keywords("2026-11-29", 0));
        assert_ne!(first, pick_playlist_keywords("2026-11-29", 1));
    }
}
