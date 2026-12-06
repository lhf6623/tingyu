import { computed, reactive, watch } from "vue";
import { listen } from "@tauri-apps/api/event";
import {
  api,
  artistText,
  errorText,
  PLAYER_EVENTS,
  type LyricsDoc,
  type MediaCommandEvent,
  type PersistedState,
  type PlaybackState,
  type PlayerEndedEvent,
  type PlayerErrorEvent,
  type PlaySource,
  type Track,
} from "../api";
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

/**
 * 主播放链路的序号与源状态。
 *
 * 音源与 Now Playing 都在 Rust 进程（见 src-tauri/src/player.rs、media.rs）：
 * 这里只负责队列编排与 UI，播放时钟全部由 `player-tick` 回推，不再自行推进。
 * `loadSeq` 每次换歌 / 停止 / 恢复现场自增，前端与 Rust 双向校验，
 * 用来丢弃在途的旧请求与旧事件（快速连点切歌时 prepare 完成顺序不保证）。
 * `hasSource` 表示 Rust 侧已有解码器：为 false 时 toggle() 要先 load，而不是 pause/resume。
 */
/**
 * 序号从当前时间起步，而不是 0。
 *
 * Rust 的 CURRENT_SEQ 只增不减（fetch_max），而前端可能被「重新加载界面」
 * 或 HMR 整页重启。若新实例从 0 重新计数，前几次 load 的 seq 会小于 Rust
 * 记住的值，被 is_current 全部丢掉——界面就永远停在「正在加载」。
 * 用时间戳做起点，保证新实例的序号一定大于上一个实例。
 */
let loadSeq = Date.now();
let hasSource = false;
/**
 * 连点切歌只保留最后一次意图：请求在途时新的点击只更新 `pendingIndex`，
 * 等当前这次结束再取最新那一首。否则每点一次都会发一遍 api.playback、开一条音频流，
 * 互相抢带宽，越点越慢——这正是「排队累积」的来源之一。
 */
let pendingIndex: number | null = null;
let loading = false;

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

/** 队列增删后更新系统里的「第 N / M 首」；换歌本身由 player_load 带过去，不用重复发。 */
function syncQueueMeta() {
  if (!hasSource) return;
  void api.playerQueueMeta(loadSeq, state.cursor, state.queue.length).catch(() => undefined);
}

/**
 * 注册 Rust 推来的全部事件。模块加载时就注册（不等 hydrate），
 * 否则用户开屏立刻点播放时 ready 事件可能还没人接，状态会永远停在 buffering。
 */
async function registerPlayerEvents() {
  await Promise.all([
    listen<PlaybackState>(PLAYER_EVENTS.ready, (event) => {
      const payload = event.payload;
      if (payload.seq !== loadSeq) return;
      hasSource = true;
      state.playing = payload.playing;
      state.buffering = false;
      state.position = payload.position;
      // 解码器给的时长比列表里的可靠，歌单没带时长时也能有进度条。
      if (payload.duration && payload.duration > 0) state.duration = payload.duration;
      // 换歌后进度基准归零，避免第一帧被算成一次巨大的收听跳变。
      lastListenAt = payload.position;
    }),
    listen<PlaybackState>(PLAYER_EVENTS.tick, (event) => {
      const payload = event.payload;
      if (payload.seq !== loadSeq) return;
      state.position = payload.position;
      state.playing = payload.playing;
      if (payload.duration && payload.duration > 0) state.duration = payload.duration;
      accrueListening(payload.position);
    }),
    listen<PlayerEndedEvent>(PLAYER_EVENTS.ended, (event) => {
      if (event.payload.seq !== loadSeq) return;
      handleEnded();
    }),
    listen<PlayerErrorEvent>(PLAYER_EVENTS.error, (event) => {
      const payload = event.payload;
      if (payload.seq !== loadSeq) return;
      state.buffering = false;
      toast.error(payload.message);
    }),
    // 系统控制中心的命令由 Rust 注册后转过来，和托盘、UI 走同一组编排函数。
    listen<MediaCommandEvent>(PLAYER_EVENTS.mediaCommand, (event) => {
      const { action, position } = event.payload;
      if (action === "next") next();
      else if (action === "previous") previous();
      else if (action === "toggle") toggle();
      else if (action === "play") {
        if (!state.playing) toggle();
      } else if (action === "pause") {
        if (state.playing) toggle();
      } else if (action === "seek" && typeof position === "number" && Number.isFinite(position)) {
        seekSeconds(position);
      }
    }),
  ]);
}

let eventsReady: Promise<void> | undefined;
function listenPlayerEvents(): Promise<void> {
  if (!eventsReady) {
    // 注册失败（例如纯浏览器预览没有 Tauri 事件总线）就保持已解析，不重试：
    // 重试会把已经注册成功的监听再注册一遍，导致同一个事件被处理两次。
    eventsReady = registerPlayerEvents().catch(() => undefined);
  }
  return eventsReady;
}

/** 恢复上次的队列、当前曲和播放偏好。不自动播放，避免一开软件就出声。 */
async function hydrate() {
  void listenPlayerEvents();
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
      // 随机模式依赖洗牌表，不重建的话恢复后按"下一首"会没有反应。
      rebuildShuffle(state.cursor >= 0 ? state.cursor : undefined);
      const track = state.cursor >= 0 ? saved.queue[state.cursor] : null;
      if (track) {
        state.duration = track.durationSeconds ?? 0;
        hasSource = false;
        // 启动时就把「上次听到哪首」推给系统：控制中心显示成暂停态，
        // 按那里的播放键会转成一次真正的 load。
        void api
          .playerIdle({
            seq: ++loadSeq,
            track,
            queueIndex: state.cursor,
            queueCount: state.queue.length,
          })
          .catch(() => undefined);
      }
      void api.playerSetVolume(state.volume).catch(() => undefined);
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

/**
 * 取流态全局只有一份：`state.buffering` 表示「现在有一首在取流」，
 * 再配合 current / source 才知道是不是「这一个」在取流。
 *
 * 所有播放按钮（播放栏、歌词页、列表行、队列行、卡片、播放全部）都读这两个函数，
 * 不再各自维护 loading 标志——否则同一时刻会出现好几个按钮同时转圈 / 都不转。
 */
function isLoadingTrack(trackId?: string | null): boolean {
  return state.buffering && !!trackId && current.value?.id === trackId;
}

function isLoadingSource(source: PlaySource | null | undefined): boolean {
  if (!state.buffering || !source) return false;
  const now = state.source;
  return !!now && now.type === source.type && now.id === source.id;
}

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

/**
 * 点歌 / 切歌入口：立刻切 UI，请求串行化，在途期间只记最后一次意图。
 * 注意这里只登记意图，真正的取流在 pumpLoads 里串行执行。
 */
function loadAndPlay(index: number) {
  if (index < 0 || index >= state.queue.length) return;
  pendingIndex = index;
  // 立刻把游标推到最新意图：连点时 advance() 要基于最后一次点击，
  // 否则「快速点 5 次下一首」只会前进一首（都从在途那次重算）。
  const track = state.queue[index];
  state.cursor = index;
  state.position = 0;
  state.duration = track?.durationSeconds ?? 0;
  scheduleSave();
  void pumpLoads();
}

async function pumpLoads() {
  if (loading) return;
  loading = true;
  try {
    while (pendingIndex !== null) {
      const index = pendingIndex;
      pendingIndex = null;
      await runLoad(index);
    }
  } finally {
    loading = false;
  }
}

async function runLoad(index: number) {
  const track = state.queue[index];
  if (!track) return;
  const seq = ++loadSeq;
  state.cursor = index;
  state.position = 0;
  state.duration = track.durationSeconds ?? 0;
  state.buffering = true;
  state.playing = false;
  hasSource = false;
  // 每换一首歌重新开始计收听时长。
  listenedSeconds = 0;
  lastListenAt = 0;
  seekingUntil = 0;
  reported = false;
  scheduleSave();
  void loadLyrics(track);
  // 旧曲立刻闭嘴：解码器还要等几百毫秒，不能让上一首继续响着而界面已经换了歌。
  void api.playerInterrupt(seq).catch(() => undefined);
  try {
    const result = await api.playback(track.id, state.quality);
    // 取地址期间用户又点了别的：这一首不必再取流，交给下一轮。
    if (loadSeq !== seq || pendingIndex !== null) return;
    state.actualQuality = result.actualQuality;
    await api.playerLoad({
      seq,
      track,
      url: result.url,
      durationHint: result.durationSeconds ?? track.durationSeconds,
      queueIndex: index,
      queueCount: state.queue.length,
      volume: state.volume,
    });
    // 取流期间用户又点了：下一轮会 claim 新序号并打断这次加载。
    if (loadSeq !== seq || pendingIndex !== null) return;
  } catch (error) {
    if (pendingIndex !== null) return;
    state.buffering = false;
    state.playing = false;
    toast.error(`播放失败：${errorText(error)}`);
  }
}

/** 播完由 Rust 判定（Sink 队列空），这里只负责按播放模式算出下一首。 */
function handleEnded() {
  if (state.mode === "repeat-one") {
    // Decoder 拿走 source 的所有权，单曲循环也得重新打开素材。
    void loadAndPlay(state.cursor);
    return;
  }
  const index = advance(true);
  if (index === null) {
    state.playing = false;
    return;
  }
  void loadAndPlay(index);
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
    toggle();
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
  const seq = ++loadSeq;
  // 停播会作废在途的加载：清掉意图，pumpLoads 自然退出。
  pendingIndex = null;
  hasSource = false;
  state.buffering = false;
  state.playing = false;
  state.position = 0;
  state.duration = 0;
  void api.playerStop(seq).catch(() => undefined);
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
    syncQueueMeta();
  } else {
    // 删的是后面的曲目，总数变了，系统的「第 N / M 首」要跟着更新。
    syncQueueMeta();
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
  syncQueueMeta();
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
    syncQueueMeta();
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
    seekSeconds(0);
    return;
  }
  const total = state.queue.length;
  if (!total) return;
  const index = state.cursor <= 0 ? total - 1 : state.cursor - 1;
  void loadAndPlay(index);
}

function toggle() {
  if (!current.value) return;
  // 正在取流：已经有一首在路上，再点不该再发一遍取流请求。
  // 以前这里会退化成又一次 loadAndPlay，于是「以为暂停了、再点一下」变成越点越乱。
  if (state.buffering) return;
  if (!hasSource) {
    loadAndPlay(state.cursor);
    return;
  }
  if (state.playing) void api.playerPause(loadSeq).catch(() => undefined);
  else void api.playerResume(loadSeq).catch(() => undefined);
}

/**
 * 进度条每 pointermove 都会调 seek：全都发出去的话，音频线程要逐个 try_seek
 * （每次都可能重连 Range），主线程也要逐个重写 nowPlayingInfo。
 * 限流到 100ms 一次，尾部再补发一次，拖动结束时落点仍然准确。
 */
const SEEK_THROTTLE_MS = 100;
let lastSeekSent = 0;
let pendingSeek: number | null = null;
/** 挂起的那次 seek 属于哪一次加载；晚到时若已换歌就不能再发。 */
let pendingSeekSeq = 0;
let seekTimer: number | undefined;

function sendSeek(seconds: number, seq: number) {
  lastSeekSent = performance.now();
  pendingSeek = null;
  void api.playerSeek(seq, seconds).catch(() => undefined);
}

/** 跳到绝对秒数。控制中心的 seek 带的是秒，UI 进度条传比例，都汇到这里。 */
function seekSeconds(seconds: number) {
  if (!hasSource || !Number.isFinite(seconds)) return;
  const clamped = Math.min(
    Math.max(seconds, 0),
    state.duration > 0 ? state.duration : seconds,
  );
  // 拖动期间产生的进度跳变不能算进收听时长。
  seekingUntil = performance.now() + 500;
  state.position = clamped;
  const now = performance.now();
  const wait = SEEK_THROTTLE_MS - (now - lastSeekSent);
  if (wait <= 0) {
    if (seekTimer) {
      window.clearTimeout(seekTimer);
      seekTimer = undefined;
    }
    sendSeek(clamped, loadSeq);
    return;
  }
  pendingSeek = clamped;
  pendingSeekSeq = loadSeq;
  if (!seekTimer) {
    seekTimer = window.setTimeout(() => {
      seekTimer = undefined;
      if (pendingSeek !== null && pendingSeekSeq === loadSeq) sendSeek(pendingSeek, pendingSeekSeq);
    }, wait);
  }
}

function seek(ratio: number) {
  if (!Number.isFinite(state.duration) || state.duration <= 0) return;
  seekSeconds(Math.min(Math.max(ratio, 0), 1) * state.duration);
}

function setVolume(value: number) {
  const clamped = Math.min(Math.max(value, 0), 1);
  state.volume = clamped;
  void api.playerSetVolume(clamped).catch(() => undefined);
  scheduleSave();
}

function setQuality(quality: "standard" | "lossless") {
  state.quality = quality;
  scheduleSave();
  const index = state.cursor;
  if (index >= 0 && state.playing) void loadAndPlay(index);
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
 * 歌词按需加载。
 *
 * loadLyrics 原本只跟着 loadAndPlay 走：恢复上次队列后没按过播放时，
 * current 有歌、state.lyrics 却是空的，展开歌词层会被误判成「没有可用歌词」。
 * 这里在展开时补一次；已加载、正在加载或确实没歌词（缓存为 null）都不重复请求。
 */
function ensureLyrics() {
  const track = current.value;
  if (!track || state.lyrics || state.lyricsLoading) return;
  void loadLyrics(track);
}

watch(
  () => state.lyricsOpen,
  (open) => {
    if (open) ensureLyrics();
  },
);

/**
 * 累计真实收听的秒数：只认两次 tick 之间正向且合理的增量。
 * 暂停时进度不推进，拖动进度会跳变，单曲循环归零则是负值——都被这里挡在外面。
 */
function accrueListening(position: number) {
  const delta = position - lastListenAt;
  lastListenAt = position;
  // 500ms 内的跳变当作拖动进度条。用时间窗口而不是等 seeked 事件，避免事件没来被永久卡死。
  if (performance.now() < seekingUntil) return;
  if (delta > 0 && delta < 5) listenedSeconds += delta;
  maybeReportPlay();
}

/** 达阈值后每首歌只报一次；失败静默——它只影响账号历史，不该打断播放。 */
function maybeReportPlay() {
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
  // 先置位再发请求：连续的 tick 不会重复上报同一次播放。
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

// 事件总线与播放状态无关，模块一加载就接上。
void listenPlayerEvents();

export function usePlayer() {
  return {
    state,
    current,
    progress,
    isLoadingTrack,
    isLoadingSource,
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
    stopPlayback,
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
