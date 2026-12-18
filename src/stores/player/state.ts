import { computed, reactive } from "vue";
import { api, type LyricsDoc, type PersistedState, type PlaySource, type Track } from "../../api";

export type PlayMode = "order" | "repeat-all" | "repeat-one" | "shuffle";

/** 播放模式的图标与文案，播放栏和歌词页共用，避免两处各写一份对照表。 */
export const PLAY_MODE_META: Record<PlayMode, { icon: string; label: string }> = {
  "repeat-all": { icon: "repeat", label: "列表循环" },
  order: { icon: "order", label: "顺序播放" },
  "repeat-one": { icon: "repeat-one", label: "单曲循环" },
  shuffle: { icon: "shuffle", label: "随机播放" },
};

/**
 * 播放器的全部可观察状态。
 *
 * 写入口只在本目录的模块里，组件一律只读（实际调用点也确实只有方法调用）。
 * 这里只管「数据」，取流、队列编排、歌词、收听上报分别在 playback / queue / lyrics / listening。
 */
export const state = reactive({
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

export function isHydrated(): boolean {
  return hydrated;
}

export function markHydrated(): void {
  hydrated = true;
}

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

/** 400ms 防抖落盘。hydrate 之前一律不写。 */
export function scheduleSave(): void {
  if (!hydrated) return;
  if (saveTimer) window.clearTimeout(saveTimer);
  saveTimer = window.setTimeout(() => {
    void api.saveState(snapshot()).catch(() => undefined);
  }, 400);
}

export function rebuildShuffle(keep?: number): void {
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

export const current = computed<Track | null>(() =>
  state.cursor >= 0 && state.cursor < state.queue.length ? state.queue[state.cursor] : null,
);

/** 进度条比例始终夹在 0–1：异常情况下位置越过时长，也不能把填充条和滑块撑出轨道。 */
export const progress = computed(() => {
  if (!(state.duration > 0)) return 0;
  const ratio = state.position / state.duration;
  return Number.isFinite(ratio) ? Math.min(Math.max(ratio, 0), 1) : 0;
});

/**
 * 取流态全局只有一份：`state.buffering` 表示「现在有一首在取流」，
 * 再配合 current / source 才知道是不是「这一个」在取流。
 *
 * 所有播放按钮（播放栏、歌词页、列表行、队列行、卡片、播放全部）都读这两个函数，
 * 不再各自维护 loading 标志——否则同一时刻会出现好几个按钮同时转圈 / 都不转。
 */
export function isLoadingTrack(trackId?: string | null): boolean {
  return state.buffering && !!trackId && current.value?.id === trackId;
}

export function isLoadingSource(source: PlaySource | null | undefined): boolean {
  if (!state.buffering || !source) return false;
  const now = state.source;
  return !!now && now.type === source.type && now.id === source.id;
}
