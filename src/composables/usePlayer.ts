import { computed, reactive } from "vue";
import { api, artistText, errorText, type LyricsDoc, type PersistedState, type PlaySource, type Track } from "../api";
import { useToast } from "./useToast";

export type PlayMode = "order" | "repeat-all" | "repeat-one" | "shuffle";

/** 播放模式的图标与文案，播放栏和歌词页共用，避免两处各写一份对照表。 */
export const PLAY_MODE_META: Record<PlayMode, { icon: string; label: string }> = {
  "repeat-all": { icon: "repeat", label: "列表循环" },
  order: { icon: "order", label: "顺序播放" },
  "repeat-one": { icon: "repeat-one", label: "单曲循环" },
  shuffle: { icon: "shuffle", label: "随机播放" },
};

const toast = useToast();
const audio = new Audio();
audio.preload = "auto";

const lyricCache = new Map<string, LyricsDoc | null>();

const state = reactive({
  queue: [] as Track[],
  cursor: -1,
  playing: false,
  buffering: false,
  position: 0,
  duration: 0,
  volume: 0.8,
  mode: "repeat-all" as PlayMode,
  quality: "standard" as "standard" | "lossless",
  actualQuality: "unknown" as "standard" | "lossless" | "unknown",
  shuffleOrder: [] as number[],
  lyrics: null as LyricsDoc | null,
  lyricsLoading: false,
  queueOpen: false,
  /** 歌词覆盖层是否展开。不持久化——每次启动都是收起的。 */
  lyricsOpen: false,
  closeToTray: true,
  /** 队列来自哪张卡片 / 哪个页面。卡片据此显示播放、暂停还是未播。 */
  source: null as PlaySource | null,
});

audio.volume = state.volume;

/** hydrate 之前不改写磁盘，否则默认值会覆盖上一次真正的现场。 */
let hydrated = false;
let saveTimer: number | undefined;

/**
 * 播放历史上报用的几个变量。
 *
 * `listenedSeconds` 只累加**真实推进**的播放进度：暂停不推进，拖动进度条会产生大跳变，
 * 用 `seekingUntil` 与单次增量上限挡掉。上报的秒数宁可少也不能虚报，否则账号历史会失真。
 * `reported` 保证同一首歌（同一次加载）只上报一次，单曲循环不会刷出一串重复记录。
 */
let listenedSeconds = 0;
let lastListenAt = 0;
/** 拖动进度条后的静默截止时间：这期间的时间跳变不算收听。 */
let seekingUntil = 0;
let reported = false;
/** 达阈值即上报：30 秒与整曲一半取小，短歌也能记上。 */
const REPORT_MIN_SECONDS = 30;
/** 系统控制条的进度同步不能跟着 timeupdate 跑满 4Hz，一秒一次足够。 */
let lastPositionSync = 0;

function snapshot(): PersistedState {
  return {
    volume: state.volume,
    mode: state.mode,
    quality: state.quality,
    queueOpen: state.queueOpen,
    closeToTray: state.closeToTray,
    cursor: state.cursor,
    queue: state.queue,
    source: state.source,
  };
}

function scheduleSave() {
  if (!hydrated) return;
  if (saveTimer) window.clearTimeout(saveTimer);
  saveTimer = window.setTimeout(() => {
    void api.saveState(snapshot()).catch(() => undefined);
  }, 400);
}

/** 系统控制中心的命令由 Rust 侧发事件过来（见 src-tauri/src/media.rs），这里接回播放器。 */
let mediaCommandsListening = false;
async function listenMediaCommands() {
  if (mediaCommandsListening) return;
  mediaCommandsListening = true;
  try {
    const { listen } = await import("@tauri-apps/api/event");
    await listen<{ action: string; position?: number }>("media-command", (event) => {
      const { action, position } = event.payload;
      if (action === "next") next();
      else if (action === "previous") previous();
      else if (action === "toggle") void toggle();
      else if (action === "play") {
        if (audio.paused) void toggle();
      } else if (action === "pause") {
        audio.pause();
      } else if (action === "seek" && typeof position === "number" && Number.isFinite(position)) {
        const duration = Number.isFinite(audio.duration) ? audio.duration : position;
        audio.currentTime = Math.min(Math.max(position, 0), duration);
        state.position = audio.currentTime;
      }
    });
  } catch {
    // 浏览器预览没有事件总线，忽略即可。
    mediaCommandsListening = false;
  }
}

/** 恢复上次的队列、当前曲和播放偏好。不自动播放，避免一开软件就出声。 */
async function hydrate() {
  // 媒体键的桥接不依赖播放状态，越早接上越好。
  void listenMediaCommands();
  if (hydrated) return;
  try {
    const saved = await api.loadState();
    // 用户在读取返回前就点了播放，就别用旧现场覆盖他刚建的新队列。
    if (state.queue.length === 0 && state.cursor === -1) {
      state.volume = saved.volume;
      state.mode = saved.mode as PlayMode;
      state.quality = saved.quality as "standard" | "lossless";
      state.queueOpen = saved.queueOpen;
      state.closeToTray = saved.closeToTray !== false;
      state.queue = saved.queue;
      state.cursor = saved.cursor >= 0 && saved.cursor < saved.queue.length ? saved.cursor : -1;
      // 恢复来源，卡片刷新后仍能显示「正在播放 / 已暂停」，而不是回到未播状态。
      state.source = saved.source ?? null;
      audio.volume = state.volume;
      // 随机模式依赖洗牌表，不重建的话恢复后按"下一首"会没有反应。
      rebuildShuffle(state.cursor >= 0 ? state.cursor : undefined);
      const track = state.cursor >= 0 ? saved.queue[state.cursor] : null;
      if (track) state.duration = track.durationSeconds ?? 0;
      // 启动时就把「上次听到哪首」推给系统：控制中心显示成暂停态，
      // 按那里的播放键也能接着放（原生命令会转成前端的 toggle）。
      pushNowPlaying();
    }
  } catch {
    // 配置缺失或损坏就按默认值启动。
  }
  hydrated = true;
}

const current = computed<Track | null>(() =>
  state.cursor >= 0 && state.cursor < state.queue.length ? state.queue[state.cursor] : null,
);

const progress = computed(() => (state.duration > 0 ? state.position / state.duration : 0));

function rebuildShuffle(keep?: number) {
  const order = state.queue.map((_, index) => index);
  for (let i = order.length - 1; i > 0; i -= 1) {
    const j = Math.floor(Math.random() * (i + 1));
    [order[i], order[j]] = [order[j], order[i]];
  }
  if (keep !== undefined) {
    const at = order.indexOf(keep);
    if (at > 0) [order[0], order[at]] = [order[at], order[0]];
  }
  state.shuffleOrder = order;
}

async function loadLyrics(track: Track) {
  const cached = lyricCache.get(track.id);
  if (cached !== undefined) {
    state.lyrics = cached;
    return;
  }
  state.lyricsLoading = true;
  state.lyrics = null;
  try {
    const doc = await api.lyrics(track.id, track.title, artistText(track));
    const value = doc.lines.length ? doc : null;
    lyricCache.set(track.id, value);
    if (current.value?.id === track.id) state.lyrics = value;
  } catch {
    // 歌词拿不到不影响播放，也不弹错。
    lyricCache.set(track.id, null);
  } finally {
    state.lyricsLoading = false;
  }
}

async function loadAndPlay(index: number) {
  const track = state.queue[index];
  if (!track) return;
  state.cursor = index;
  state.position = 0;
  state.duration = track.durationSeconds ?? 0;
  state.buffering = true;
  // 每换一首歌重新开始计收听时长。
  listenedSeconds = 0;
  lastListenAt = 0;
  seekingUntil = 0;
  reported = false;
  scheduleSave();
  void loadLyrics(track);
  // 曲目信息先推给系统，哪怕这次加载失败，控制中心也不该继续显示上一首。
  pushNowPlaying();
  try {
    const result = await api.playback(track.id, state.quality);
    // 请求期间用户可能已经切歌，过期的响应直接丢掉。
    if (state.cursor !== index) return;
    state.actualQuality = result.actualQuality;
    audio.src = result.url;
    if (result.durationSeconds) state.duration = result.durationSeconds;
    await audio.play();
  } catch (error) {
    state.buffering = false;
    toast.error(`播放失败：${errorText(error)}`);
  }
}

function playList(tracks: Track[], startIndex = 0, source: PlaySource | null = null) {
  if (!tracks.length) return;
  state.queue = [...tracks];
  state.cursor = Math.min(Math.max(startIndex, 0), tracks.length - 1);
  state.source = source;
  rebuildShuffle(state.cursor);
  void loadAndPlay(state.cursor);
}

function playAt(index: number) {
  if (index < 0 || index >= state.queue.length) return;
  if (index === state.cursor) {
    void toggle();
    return;
  }
  void loadAndPlay(index);
}

/** 队列里点当前行不该把歌暂停，只跳转其它曲目。 */
function selectAt(index: number) {
  if (index < 0 || index >= state.queue.length || index === state.cursor) return;
  void loadAndPlay(index);
}

function stopPlayback() {
  audio.pause();
  audio.removeAttribute("src");
  state.playing = false;
  state.position = 0;
  state.duration = 0;
  // 队列被清空时 current 已经是空，这里会直接清掉系统里的曲目。
  pushNowPlaying();
}

/**
 * 移除队列中的一首。删的是正在播的那首就顺位放下一首（末尾则回上一首），
 * 删的是前面的曲目要把游标一起前移，否则 cursor 会指向错的人。
 */
function removeAt(index: number) {
  if (index < 0 || index >= state.queue.length) return;
  const wasCurrent = index === state.cursor;
  state.queue.splice(index, 1);
  if (wasCurrent) {
    if (!state.queue.length) {
      state.cursor = -1;
      stopPlayback();
    } else {
      rebuildShuffle();
      void loadAndPlay(Math.min(index, state.queue.length - 1));
    }
  } else if (index < state.cursor) {
    state.cursor -= 1;
    rebuildShuffle(state.cursor);
  }
  scheduleSave();
}

function clearQueue() {
  state.queue = [];
  state.cursor = -1;
  state.shuffleOrder = [];
  // 队列没了，来源也一起清掉，卡片才会退回「未播放」。
  state.source = null;
  stopPlayback();
  scheduleSave();
}

/** 把一首歌插到当前曲后面，不动正在播的这首。 */
function playNext(track: Track) {
  if (!state.queue.length) {
    playList([track], 0);
    return;
  }
  const already = state.queue.findIndex((item) => item.id === track.id);
  if (already >= 0) {
    // 已在队列里就把它挪到当前曲后面，避免重复入队。
    state.queue.splice(already, 1);
    if (already <= state.cursor) state.cursor -= 1;
  }
  const insertAt = Math.min(state.cursor + 1, state.queue.length);
  state.queue.splice(insertAt, 0, track);
  rebuildShuffle(state.cursor);
  scheduleSave();
}

/** 返回是否真的加进去了：已在队列时不动，调用方据此给出准确的提示。 */
function appendToQueue(track: Track): boolean {
  if (state.queue.some((item) => item.id === track.id)) return false;
  state.queue.push(track);
  if (state.cursor < 0) {
    void loadAndPlay(state.queue.length - 1);
  } else {
    rebuildShuffle(state.cursor);
  }
  scheduleSave();
  return true;
}

function advance(auto: boolean): number | null {
  const total = state.queue.length;
  if (!total) return null;
  if (state.mode === "repeat-one" && auto) return state.cursor;
  if (state.mode === "shuffle") {
    const at = state.shuffleOrder.indexOf(state.cursor);
    if (at + 1 < state.shuffleOrder.length) return state.shuffleOrder[at + 1];
    if (auto) {
      rebuildShuffle();
      return state.shuffleOrder[0] ?? null;
    }
    return state.shuffleOrder[0] ?? null;
  }
  const next = state.cursor + 1;
  if (next < total) return next;
  return auto && state.mode === "order" ? null : 0;
}

function next() {
  const index = advance(false);
  if (index !== null) void loadAndPlay(index);
}

function previous() {
  if (state.position > 3) {
    audio.currentTime = 0;
    return;
  }
  const total = state.queue.length;
  if (!total) return;
  const index = state.cursor <= 0 ? total - 1 : state.cursor - 1;
  void loadAndPlay(index);
}

async function toggle() {
  if (!current.value) return;
  if (!audio.src) {
    void loadAndPlay(state.cursor);
    return;
  }
  if (audio.paused) {
    try {
      await audio.play();
    } catch (error) {
      toast.error(`播放失败：${errorText(error)}`);
    }
  } else {
    audio.pause();
  }
}

function seek(ratio: number) {
  if (!Number.isFinite(audio.duration) || audio.duration <= 0) return;
  // 拖动期间产生的进度跳变不能算进收听时长。
  seekingUntil = performance.now() + 500;
  audio.currentTime = Math.min(Math.max(ratio, 0), 1) * audio.duration;
  state.position = audio.currentTime;
}

function setVolume(value: number) {
  const clamped = Math.min(Math.max(value, 0), 1);
  state.volume = clamped;
  audio.volume = clamped;
  scheduleSave();
}

function setQuality(quality: "standard" | "lossless") {
  state.quality = quality;
  scheduleSave();
  const index = state.cursor;
  if (index >= 0 && !audio.paused) void loadAndPlay(index);
}

function cycleMode() {
  const order: PlayMode[] = ["repeat-all", "order", "repeat-one", "shuffle"];
  const at = order.indexOf(state.mode);
  state.mode = order[(at + 1) % order.length];
  if (state.mode === "shuffle") rebuildShuffle(state.cursor >= 0 ? state.cursor : undefined);
  scheduleSave();
}

function setCloseToTray(enabled: boolean) {
  state.closeToTray = enabled;
  void api.setCloseToTray(enabled).catch(() => undefined);
  scheduleSave();
}

function toggleQueue() {
  state.queueOpen = !state.queueOpen;
  scheduleSave();
}

function toggleLyrics() {
  state.lyricsOpen = !state.lyricsOpen;
  // 歌词铺满内容区时，队列面板没有立足之地，直接收起。
  if (state.lyricsOpen && state.queueOpen) {
    state.queueOpen = false;
    scheduleSave();
  }
}

function closeLyrics() {
  state.lyricsOpen = false;
}

/**
 * 把当前曲目推给系统「正在播放」（macOS 控制中心 / 键盘媒体键）。
 *
 * 全部走 Rust：WKWebView 的 Media Session 用的是它自己的 Now Playing 会话，
 * 控制中心只认那个会话给出的按钮集，旁路注册的上一首/下一首根本不会显示。
 * 所以曲目信息也交给原生侧持有，前端只负责上报。
 */
function pushNowPlaying() {
  const track = current.value;
  if (!track) {
    void api.nowPlayingClear().catch(() => undefined);
    return;
  }
  void api
    .nowPlayingUpdate({
      title: track.title,
      artist: artistText(track),
      album: track.album?.title ?? "",
      duration: state.duration > 0 ? state.duration : (track.durationSeconds ?? undefined),
      position: state.position,
      playing: state.playing,
      // 系统没有可展开的队列列表，只能给出「第几首 / 共几首」。
      queueCount: state.queue.length,
      queueIndex: state.cursor >= 0 ? state.cursor : undefined,
      coverUrl: track.coverUrl ?? undefined,
    })
    .catch(() => undefined);
}

/** 只更新进度：系统控制条的进度条与拖动靠它，一秒一次足够。 */
function pushNowPlayingPosition() {
  if (!current.value) return;
  void api.nowPlayingPosition(audio.currentTime, state.playing).catch(() => undefined);
}

/**
 * 累计真实收听的秒数：只认两次 timeupdate 之间正向且合理的增量。
 * 暂停时没有事件，拖动进度会跳变，单曲循环归零则是负值——都被这里挡在外面。
 */
function accrueListening() {
  const delta = audio.currentTime - lastListenAt;
  lastListenAt = audio.currentTime;
  // 500ms 内的跳变当作拖动进度条。用时间窗口而不是等 seeked 事件，避免事件没来被永久卡死。
  if (performance.now() < seekingUntil) return;
  if (delta > 0 && delta < 5) listenedSeconds += delta;
  maybeReportPlay();
}

/** 达阈值后每首歌只报一次；失败静默——它只影响账号历史，不该打断播放。 */function maybeReportPlay() {
  if (reported) return;
  const track = current.value;
  if (!track) return;
  const duration = state.duration > 0 ? state.duration : 0;
  const threshold =
    duration > 0
      ? Math.min(REPORT_MIN_SECONDS, Math.max(1, Math.ceil(duration * 0.5)))
      : REPORT_MIN_SECONDS;
  const listened = Math.floor(listenedSeconds);
  if (listened < threshold) return;
  // 先置位再发请求：连续的 timeupdate 不会重复上报同一次播放。
  reported = true;
  const seconds = duration > 0 ? Math.min(listened, Math.ceil(duration)) : listened;
  void api
    .reportPlay({
      trackId: track.id,
      title: track.title,
      listenedSeconds: seconds,
      ...(duration > 0 ? { songDurationSeconds: Math.ceil(duration) } : {}),
    })
    .catch(() => {
      // 静默：写历史失败不影响播放，也不重试。
    });
}

audio.addEventListener("timeupdate", () => {
  state.position = audio.currentTime;
  accrueListening();
  // 系统控制条的进度条靠它，节流到一秒一次。
  const now = performance.now();
  if (now - lastPositionSync >= 1000) {
    lastPositionSync = now;
    pushNowPlayingPosition();
  }
});
audio.addEventListener("loadedmetadata", () => {
  if (Number.isFinite(audio.duration)) state.duration = audio.duration;
  // 换了源之后进度基准要跟着重置，否则第一帧就是一个巨大的跳变。
  lastListenAt = audio.currentTime;
  pushNowPlayingPosition();
});
audio.addEventListener("play", () => {
  state.playing = true;
  state.buffering = false;
  pushNowPlaying();
  pushNowPlayingPosition();
});
audio.addEventListener("pause", () => {
  state.playing = false;
  pushNowPlaying();
});
audio.addEventListener("waiting", () => {
  state.buffering = true;
});
audio.addEventListener("playing", () => {
  state.buffering = false;
});
audio.addEventListener("ended", () => {
  if (state.mode === "repeat-one") {
    audio.currentTime = 0;
    void audio.play();
    return;
  }
  const index = advance(true);
  if (index === null) {
    state.playing = false;
    return;
  }
  void loadAndPlay(index);
});
audio.addEventListener("error", () => {
  if (!audio.src) return;
  state.buffering = false;
  toast.error("音频加载失败，可能是网络或资源地址已过期");
});

export function usePlayer() {
  return {
    state,
    current,
    progress,
    hydrate,
    playList,
    playAt,
    selectAt,
    playNext,
    appendToQueue,
    removeAt,
    clearQueue,
    toggle,
    next,
    previous,
    seek,
    setVolume,
    setQuality,
    cycleMode,
    toggleQueue,
    toggleLyrics,
    closeLyrics,
    setCloseToTray,
  };
}
