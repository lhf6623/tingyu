import { invoke } from "@tauri-apps/api/core";

export type Artist = { id?: string; name: string };
export type Album = { id: string; title: string };

export type Track = {
  id: string;
  title: string;
  artists: Artist[];
  album?: Album;
  coverUrl?: string;
  durationSeconds?: number;
  available: boolean;
  favorite?: boolean;
};

export type AuthStatus = {
  authenticated: boolean;
  accountLabel?: string;
  musicExpireTime?: string;
};

export type Page<T> = {
  items: T[];
  nextStart: number;
  hasMore: boolean;
};

export type Playback = {
  url: string;
  actualQuality: "standard" | "lossless" | "unknown";
  contentType?: string;
  durationSeconds?: number;
};

/**
 * Rust 主播放引擎的请求与事件负载。
 * 音源与 Now Playing 都在原生进程：前端只下发编排结果，播放时钟由事件回推。
 * `seq` 用来丢弃在途的旧请求与旧事件（快速连点切歌时 prepare 完成顺序不保证）。
 */
export type PlayerLoadRequest = {
  seq: number;
  track: Track;
  /** 由 playback 现取的直链，有时效，不缓存。 */
  url: string;
  durationHint?: number;
  queueIndex: number;
  queueCount: number;
  volume: number;
};

export type PlayerIdleRequest = {
  seq: number;
  track: Track;
  queueIndex: number;
  queueCount: number;
};

export type PlaybackState = {
  seq: number;
  position: number;
  duration: number | null;
  playing: boolean;
};

export type PlayerErrorEvent = { seq: number; message: string };
export type PlayerEndedEvent = { seq: number };
export type MediaCommandEvent = { action: string; position?: number };

export const PLAYER_EVENTS = {
  ready: "player-ready",
  tick: "player-tick",
  ended: "player-ended",
  error: "player-error",
  mediaCommand: "media-command",
} as const;

export type Playlist = {
  id: string;
  title: string;
  coverUrl?: string;
  count?: number;
  kind: "owned" | "collected" | "chart" | "unknown";
  description?: string;
};

export type PlaylistPage = {
  playlist: Playlist | null;
  items: Track[];
  nextStart: number;
  hasMore: boolean;
};

export type DiscoverArtist = { id: string; name: string; coverUrl?: string; count: number };
export type DiscoverDaily = {
  tracks: Track[];
  /** 本地日期 YYYY-MM-DD，页头直接显示成 "Today · …"。 */
  day: string;
  /** library：主体是常听歌手的新歌；favorites：素材不够，用收藏补齐。 */
  source: "library" | "favorites";
};
export type DiscoverFeed = {
  daily: DiscoverDaily;
  playlists: Playlist[];
  artists: DiscoverArtist[];
};

export type AlbumCard = { id: string; title: string; coverUrl?: string; count?: number };
export type AlbumMeta = {
  id: string;
  title: string;
  coverUrl?: string;
  artists: Artist[];
  count?: number;
};

export type AlbumPage = { album: AlbumMeta; items: Track[]; nextStart: number; hasMore: boolean };

export type ArtistMeta = { id: string; name: string; coverUrl?: string; count?: number };
export type ArtistPage = { artist: ArtistMeta; items: Track[]; albums: AlbumCard[] };

/** 搜索候选里的歌手条目：比 ArtistMeta 多一个风格标签，用于下拉里的副标题。 */
export type ArtistHit = { id: string; name: string; coverUrl?: string; style?: string; count?: number };

export type LyricSegment = { timeMs: number | null; text: string };
export type LyricLine = {
  timeMs: number | null;
  text: string;
  translation?: string;
  segments?: LyricSegment[];
};
export type LyricsDoc = {
  synced: boolean;
  lines: LyricLine[];
  source?: "online" | "local";
};

export type AppError = { kind: string; message: string; retryable: boolean; code?: string };

/** 播放来源：卡片据此判断「这个列表是不是正在播的那个」。 */
export type PlaySource = {
  type: "discover" | "playlist" | "artist" | "album" | "favorites" | "history";
  id: string;
};

export type PersistedState = {
  volume: number;
  mode: string;
  quality: string;
  queueOpen: boolean;
  closeToTray: boolean;
  cursor: number;
  queue: Track[];
  /** 旧版本没有这个字段，读不到就是 null。 */
  source?: PlaySource | null;
};

export function errorText(error: unknown): string {
  if (typeof error === "string") return error;
  const appError = error as AppError | undefined;
  if (appError?.message) return appError.message;
  return (error as Error)?.message ?? "未知错误";
}

export const api = {
  authStatus: () => invoke<AuthStatus>("auth_status"),
  login: () => invoke<AuthStatus>("login"),
  logout: () => invoke<void>("logout"),

  favorites: (start = 0, limit = 50) => invoke<Page<Track>>("favorites", { start, limit }),
  recent: () => invoke<Track[]>("recent"),
  /**
   * 上报一次真实收听，写进账号的播放历史。
   * `listenedSeconds` 必须是实际听过的秒数（前端按真实推进的进度累计），不能拿整曲时长冒充。
   */
  reportPlay: (input: {
    trackId: string;
    title: string;
    listenedSeconds: number;
    songDurationSeconds?: number;
  }) => invoke<void>("report_play", input),
  playlists: () => invoke<Playlist[]>("playlists"),
  playlistDetail: (playlistId: string, kind: string, start = 0, limit = 50) =>
    invoke<PlaylistPage>("playlist_detail", { playlistId, kind, start, limit }),

  search: (query: string, start = 0, limit = 30) =>
    invoke<Page<Track>>("search", { query, start, limit }),

  /**
   * 系统媒体控制（macOS 控制中心 / 媒体键）全部走 Rust：
   * WKWebView 的 Media Session 用的是它自己的 Now Playing 会话，控制中心不认旁路注册的命令，
   * 所以曲目信息也交给原生侧持有。
   */
  nowPlayingUpdate: (info: {
    title: string;
    artist: string;
    album: string;
    duration?: number;
    position?: number;
    playing: boolean;
    queueCount?: number;
    queueIndex?: number;
    coverUrl?: string;
  }) => invoke<void>("now_playing_update", { info }),
  nowPlayingPosition: (position: number, playing: boolean) =>
    invoke<void>("now_playing_position", { position, playing }),
  nowPlayingClear: () => invoke<void>("now_playing_clear"),

  /**
   * 设置页的 A 方案验证：用 Rust 的播放引擎播一串素材。
   * `source` 可以是本地路径，也可以是线上直链（后者会先整段下载再解码）。
   */
  audioTestPlay: (items: { source: string; title?: string; cover?: string }[]) =>
    invoke<void>("audio_test_play", { items }),
  audioTestStep: (delta: number) => invoke<void>("audio_test_step", { delta }),
  audioTestStop: () => invoke<void>("audio_test_stop"),
  mediaProbe: () =>
    invoke<{
      title: string | null;
      playing: boolean;
      hits: number;
      lastCommand: string;
      commandsEnabled: boolean;
    }>("media_probe"),
  searchArtists: (query: string, limit = 6) =>
    invoke<ArtistHit[]>("search_artists", { query, limit }),

  album: (albumId: string, start = 0, limit = 50) =>
    invoke<AlbumPage>("album", { albumId, start, limit }),
  artist: (artistId: string) => invoke<ArtistPage>("artist", { artistId }),

  /** refresh 即「换一批」：轮次 +1 并绕过当天缓存，会重新打十来个上游请求。 */
  discover: (refresh = false) => invoke<DiscoverFeed>("discover", { refresh }),

  playback: (trackId: string, quality: "standard" | "lossless" = "standard") =>
    invoke<Playback>("playback", { trackId, quality }),
  /** 主播放链路：8 个命令，全部由 Rust 的 player.rs 执行。 */
  playerLoad: (req: PlayerLoadRequest) => invoke<void>("player_load", { req }),
  playerPause: (seq: number) => invoke<void>("player_pause", { seq }),
  playerResume: (seq: number) => invoke<void>("player_resume", { seq }),
  playerSeek: (seq: number, seconds: number) => invoke<void>("player_seek", { seq, seconds }),
  playerStop: (seq: number) => invoke<void>("player_stop", { seq }),
  playerSetVolume: (volume: number) => invoke<void>("player_set_volume", { volume }),
  playerIdle: (req: PlayerIdleRequest) => invoke<void>("player_idle", { req }),
  playerQueueMeta: (seq: number, queueIndex: number, queueCount: number) =>
    invoke<void>("player_queue_meta", { seq, queueIndex, queueCount }),
  lyrics: (trackId: string, title: string, artist: string) =>
    invoke<LyricsDoc>("lyrics", { trackId, title, artist }),

  favoriteExist: (trackId: string) => invoke<boolean>("favorite_exist", { trackId }),
  setFavorite: (trackId: string, favorite: boolean) =>
    invoke<void>("set_favorite", { trackId, favorite }),

  setCloseToTray: (enabled: boolean) => invoke<void>("set_close_to_tray", { enabled }),

  loadState: () => invoke<PersistedState>("load_state"),
  saveState: (snapshot: PersistedState) => invoke<void>("save_state", { snapshot }),
  lyricsCacheSize: () => invoke<number>("lyrics_cache_size"),
  clearLyricsCache: () => invoke<number>("clear_lyrics_cache"),
};

export function artistText(track: Pick<Track, "artists">): string {
  return track.artists.map((a) => a.name).join(" / ");
}

export function formatDuration(seconds?: number): string {
  if (!seconds || !Number.isFinite(seconds) || seconds <= 0) return "--:--";
  const total = Math.floor(seconds);
  return `${Math.floor(total / 60)}:${String(total % 60).padStart(2, "0")}`;
}

export function maskDuration(ms: number): string {
  if (!Number.isFinite(ms) || ms < 0) return "0:00";
  const total = Math.floor(ms / 1000);
  return `${Math.floor(total / 60)}:${String(total % 60).padStart(2, "0")}`;
}
