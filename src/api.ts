import { invoke } from "@tauri-apps/api/core";
import { normalizeLyricsDoc } from "./lyricsDoc";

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
  /** 钥匙串里有保存的会话（包括还没授权读取的情况）。 */
  hasSession: boolean;
  /** 有会话，但当前构建还没成功读过钥匙串：应停在应用内授权页。 */
  needsAuthorization: boolean;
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

/** 换歌 / 停播 / 恢复现场时广播的完整现场，桌面歌词窗口据此追平当前曲。 */
export type PlayerSnapshot = {
  seq: number;
  track: Track | null;
  position: number;
  duration: number | null;
  playing: boolean;
  buffering: boolean;
};

export const PLAYER_EVENTS = {
  ready: "player-ready",
  tick: "player-tick",
  ended: "player-ended",
  error: "player-error",
  track: "player-track",
  mediaCommand: "media-command",
} as const;

/** 桌面歌词窗口的开关 / 锁定，以及窗口显示 / 隐藏 / 样式事件。 */
export const DESKTOP_LYRICS_EVENTS = {
  state: "desktop-lyrics-state",
  settings: "desktop-lyrics-settings",
  shown: "desktop-lyrics-shown",
  hidden: "desktop-lyrics-hidden",
} as const;

export type DesktopLyricsStatus = { open: boolean; locked: boolean };

export type LyricDisplayMode = "single" | "double";
export type LyricOrientation = "horizontal" | "vertical";
export type LyricFontFamily = "system" | "serif" | "kai" | "rounded" | "mono";

/** 桌面歌词外观。字段名与 Rust desktop_lyrics::Settings 一一对应。 */
export type DesktopLyricsSettings = {
  /** 横向：宽条；竖向：窄高条，文字竖排。 */
  orientation: LyricOrientation;
  mode: LyricDisplayMode;
  fontFamily: LyricFontFamily;
  /** 当前句字号，px；Rust 侧收敛到 14–40。 */
  fontSize: number;
  /** #rrggbb */
  textColor: string;
  /** #rrggbb */
  backgroundColor: string;
  /** 0–1；0 表示背景完全透明。 */
  backgroundOpacity: number;
  showTranslation: boolean;
};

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

/**
 * 封面主色调。取色在 Rust 侧完成：tingmall 的封面不带 CORS 头，
 * 前端 canvas 读不到像素，只能在原生侧下载解码。
 */
export type CoverColor = { hex: string; rgb: [number, number, number] };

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

/** 会话缺失 / 失效：登出与切换账号时的正常竞态，不该按接口失败弹提示。 */
export function isAuthError(error: unknown): boolean {
  return typeof error === "object" && error !== null && (error as AppError).kind === "auth";
}

export const api = {
  authStatus: () => invoke<AuthStatus>("auth_status"),
  /** 用户点「授权并登录」后才调用：这里可能弹 macOS 钥匙串授权框。 */
  restoreSession: () => invoke<AuthStatus>("restore_session"),
  /** 放弃本机保存的会话提示，改用扫码登录；不会删除钥匙串条目。 */
  forgetSession: () => invoke<AuthStatus>("forget_session"),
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
  /** 新曲开始取流时立刻调用：让旧曲闭嘴，不等解码器。 */
  playerInterrupt: (seq: number) => invoke<void>("player_interrupt", { seq }),
  playerPause: (seq: number) => invoke<void>("player_pause", { seq }),
  playerResume: (seq: number) => invoke<void>("player_resume", { seq }),
  playerSeek: (seq: number, seconds: number) => invoke<void>("player_seek", { seq, seconds }),
  playerStop: (seq: number) => invoke<void>("player_stop", { seq }),
  playerSetVolume: (volume: number) => invoke<void>("player_set_volume", { volume }),
  playerIdle: (req: PlayerIdleRequest) => invoke<void>("player_idle", { req }),
  playerQueueMeta: (seq: number, queueIndex: number, queueCount: number) =>
    invoke<void>("player_queue_meta", { seq, queueIndex, queueCount }),
  lyrics: async (trackId: string, title: string, artist: string) =>
    normalizeLyricsDoc(await invoke<LyricsDoc>("lyrics", { trackId, title, artist })),
  /** 封面主色调；拿不到返回 null（不抛错，纯装饰用途）。 */
  coverColor: (url: string) => invoke<CoverColor | null>("cover_color", { url }),

  favoriteExist: (trackId: string) => invoke<boolean>("favorite_exist", { trackId }),
  setFavorite: (trackId: string, favorite: boolean) =>
    invoke<void>("set_favorite", { trackId, favorite }),

  setCloseToTray: (enabled: boolean) => invoke<void>("set_close_to_tray", { enabled }),
  openDevtools: () => invoke<void>("open_devtools"),
  /** 音频诊断日志：只记录播放时间线与缓冲状态，用于回溯偶发卡顿。 */
  openAudioLogFolder: () => invoke<string>("open_audio_log_folder"),
  markAudioStutter: () => invoke<void>("mark_audio_stutter"),

  /** 桌面歌词窗口：按需创建、隐藏而不是销毁，状态由 Rust 持有。 */
  desktopLyricsOpen: () => invoke<DesktopLyricsStatus>("desktop_lyrics_open"),
  desktopLyricsClose: () => invoke<DesktopLyricsStatus>("desktop_lyrics_close"),
  desktopLyricsSetLocked: (locked: boolean) =>
    invoke<DesktopLyricsStatus>("desktop_lyrics_set_locked", { locked }),
  desktopLyricsStatus: () => invoke<DesktopLyricsStatus>("desktop_lyrics_status"),
  desktopLyricsSettings: () => invoke<DesktopLyricsSettings>("desktop_lyrics_settings"),
  desktopLyricsSaveSettings: (settings: DesktopLyricsSettings) =>
    invoke<DesktopLyricsSettings>("desktop_lyrics_save_settings", { settings }),
  /** 歌词窗里的设置按钮：唤回主窗口并让主窗口切到设置页。 */
  desktopLyricsOpenSettings: () => invoke<void>("desktop_lyrics_open_settings"),
  /** 打开 / 重新显示歌词窗时追平当前曲与时钟。 */
  playerSnapshot: () => invoke<PlayerSnapshot>("player_snapshot"),

  loadState: () => invoke<PersistedState>("load_state"),
  saveState: (snapshot: PersistedState) => invoke<void>("save_state", { snapshot }),
  lyricsCacheSize: () => invoke<number>("lyrics_cache_size"),
  clearLyricsCache: () => invoke<number>("clear_lyrics_cache"),
};

export function artistText(track: Pick<Track, "artists">): string {
  return track.artists.map((a) => a.name).join(" / ");
}

/** 秒数 → m:ss；两个时长格式化函数共用的那一段。 */
function clock(totalSeconds: number): string {
  const total = Math.floor(totalSeconds);
  return `${Math.floor(total / 60)}:${String(total % 60).padStart(2, "0")}`;
}

/** 曲目时长（秒）；缺失或非法时给占位符，列表里不会出现 0:00 的假时长。 */
export function formatDuration(seconds?: number): string {
  if (!seconds || !Number.isFinite(seconds) || seconds <= 0) return "--:--";
  return clock(seconds);
}

/** 播放进度（毫秒）；负数 / 非法值按 0:00 处理，进度条和歌词页都读它。 */
export function maskDuration(ms: number): string {
  if (!Number.isFinite(ms) || ms < 0) return "0:00";
  return clock(ms / 1000);
}
