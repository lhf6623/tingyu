import { listen } from "@tauri-apps/api/event";
import {
  api,
  PLAYER_EVENTS,
  type MediaCommandEvent,
  type PlaybackState,
  type PlayerEndedEvent,
  type PlayerErrorEvent,
} from "../api";
import { useToast } from "./useToast";
import { anchorListening, accrueListening } from "./player/listening";
import {
  isCurrentSeq,
  markSourceReady,
  nextSeq,
  resetSource,
  seek,
  seekSeconds,
  stopPlayback,
  toggle,
} from "./player/playback";
import {
  appendToQueue,
  clearQueue,
  closeLyrics,
  cycleMode,
  handleEnded,
  next,
  playAt,
  playList,
  playNext,
  previous,
  removeAt,
  selectAt,
  setCloseToTray,
  setQuality,
  setVolume,
  toggleLyrics,
  toggleQueue,
  volumeDown,
  volumeUp,
} from "./player/queue";
import {
  current,
  isLoadingSource,
  isLoadingTrack,
  isHydrated,
  markHydrated,
  progress,
  rebuildShuffle,
  state,
} from "./player/state";

export { PLAY_MODE_META } from "./player/state";
export type { PlayMode } from "./player/state";

/**
 * 播放器的对外入口（模块级单例）。
 *
 * 内部按职责拆在 `player/` 下：state 只放数据与持久化，playback 管与 Rust 的取流/控制，
 * queue 管队列编排与播放偏好，lyrics / listening 各自独立。组件只认这里的方法，
 * 不直接改 state；拆模块不改变任何调用点。
 */
const toast = useToast();

/** 恢复上次的队列、当前曲和播放偏好。不自动播放，避免一开软件就出声。 */
async function hydrate(): Promise<void> {
  void listenPlayerEvents();
  if (isHydrated()) return;
  try {
    const saved = await api.loadState();
    // 用户在读取返回前就点了播放，就别用旧现场覆盖他刚建的新队列。
    if (state.queue.length === 0 && state.cursor === -1) {
      state.volume = saved.volume;
      state.mode = saved.mode as typeof state.mode;
      state.quality = saved.quality as typeof state.quality;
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
        resetSource();
        // 启动时就把「上次听到哪首」推给系统：控制中心显示成暂停态，
        // 按那里的播放键会转成一次真正的 load。
        void api
          .playerIdle({
            seq: nextSeq(),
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
  markHydrated();
}

/**
 * 注册 Rust 推来的全部事件。模块加载时就注册（不等 hydrate），
 * 否则用户开屏立刻点播放时 ready 事件可能还没人接，状态会永远停在 buffering。
 */
async function registerPlayerEvents(): Promise<void> {
  await Promise.all([
    listen<PlaybackState>(PLAYER_EVENTS.ready, (event) => {
      const payload = event.payload;
      if (!isCurrentSeq(payload.seq)) return;
      markSourceReady();
      state.playing = payload.playing;
      state.buffering = false;
      state.position = payload.position;
      // 解码器给的时长比列表里的可靠，歌单没带时长时也能有进度条。
      if (payload.duration && payload.duration > 0) state.duration = payload.duration;
      // 换歌后进度基准归零，避免第一帧被算成一次巨大的收听跳变。
      anchorListening(payload.position);
    }),
    listen<PlaybackState>(PLAYER_EVENTS.tick, (event) => {
      const payload = event.payload;
      if (!isCurrentSeq(payload.seq)) return;
      state.position = payload.position;
      state.playing = payload.playing;
      if (payload.duration && payload.duration > 0) state.duration = payload.duration;
      accrueListening(payload.position);
    }),
    listen<PlayerEndedEvent>(PLAYER_EVENTS.ended, (event) => {
      if (!isCurrentSeq(event.payload.seq)) return;
      handleEnded();
    }),
    listen<PlayerErrorEvent>(PLAYER_EVENTS.error, (event) => {
      const payload = event.payload;
      if (!isCurrentSeq(payload.seq)) return;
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
    volumeUp,
    volumeDown,
    setQuality,
    cycleMode,
    toggleQueue,
    toggleLyrics,
    closeLyrics,
    setCloseToTray,
  };
}
