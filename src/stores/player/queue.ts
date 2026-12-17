import { api, type PlaySource, type Track } from "../../api";
import {
  loadAndPlay,
  seekSeconds,
  stopPlayback,
  syncQueueMeta,
  toggle,
} from "./playback";
import { rebuildShuffle, scheduleSave, state, type PlayMode } from "./state";

/** 按当前播放模式算下一首，不负责加载。auto=true 表示是自然播完（区别于手动点下一首）。 */
export function advance(auto: boolean): number | null {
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

/** 播完由 Rust 判定（Sink 队列空），这里只负责按播放模式算出下一首。 */
export function handleEnded(): void {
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

export function playList(tracks: Track[], startIndex = 0, source: PlaySource | null = null): void {
  if (!tracks.length) return;
  state.queue = [...tracks];
  state.cursor = Math.min(Math.max(startIndex, 0), tracks.length - 1);
  state.source = source;
  rebuildShuffle(state.cursor);
  void loadAndPlay(state.cursor);
}

export function playAt(index: number): void {
  if (index < 0 || index >= state.queue.length) return;
  if (index === state.cursor) {
    toggle();
    return;
  }
  void loadAndPlay(index);
}

/** 队列里点当前行不该把歌暂停，只跳转其它曲目。 */
export function selectAt(index: number): void {
  if (index < 0 || index >= state.queue.length || index === state.cursor) return;
  void loadAndPlay(index);
}

export function next(): void {
  const index = advance(false);
  if (index !== null) void loadAndPlay(index);
}

export function previous(): void {
  if (state.position > 3) {
    seekSeconds(0);
    return;
  }
  const total = state.queue.length;
  if (!total) return;
  const index = state.cursor <= 0 ? total - 1 : state.cursor - 1;
  void loadAndPlay(index);
}

/**
 * 移除队列中的一首。删的是正在播的那首就顺位放下一首（末尾则回上一首），
 * 删的是前面的曲目要把游标一起前移，否则 cursor 会指向错的人。
 */
export function removeAt(index: number): void {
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

export function clearQueue(): void {
  state.queue = [];
  state.cursor = -1;
  state.shuffleOrder = [];
  // 队列没了，来源也一起清掉，卡片才会退回「未播放」。
  state.source = null;
  stopPlayback();
  scheduleSave();
}

/** 把一首歌插到当前曲后面，不动正在播的这首。 */
export function playNext(track: Track): void {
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
export function appendToQueue(track: Track): boolean {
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

export function setVolume(value: number): void {
  const clamped = Math.min(Math.max(value, 0), 1);
  state.volume = clamped;
  void api.playerSetVolume(clamped).catch(() => undefined);
  scheduleSave();
}

/** 每次增大 / 减小音量的百分点数，与设置页说明一致。 */
const VOLUME_STEP_PERCENT = 5;

function nudgeVolume(direction: 1 | -1): void {
  // 按整数百分比计算再写回，避免浮点误差累加（0.8 + 0.05 -> 0.8500000000000001）。
  const nextPercent = Math.round(state.volume * 100) + direction * VOLUME_STEP_PERCENT;
  setVolume(nextPercent / 100);
}

/** 快捷键调节音量的唯一入口：每次 5%，由 setVolume 夹在 0–100% 并通知后端。 */
export function volumeUp(): void {
  nudgeVolume(1);
}

export function volumeDown(): void {
  nudgeVolume(-1);
}

export function setQuality(quality: "standard" | "lossless"): void {
  state.quality = quality;
  scheduleSave();
  const index = state.cursor;
  if (index >= 0 && state.playing) void loadAndPlay(index);
}

export function cycleMode(): void {
  const order: PlayMode[] = ["repeat-all", "order", "repeat-one", "shuffle"];
  const at = order.indexOf(state.mode);
  state.mode = order[(at + 1) % order.length];
  if (state.mode === "shuffle") rebuildShuffle(state.cursor >= 0 ? state.cursor : undefined);
  scheduleSave();
}

export function setCloseToTray(enabled: boolean): void {
  state.closeToTray = enabled;
  void api.setCloseToTray(enabled).catch(() => undefined);
  scheduleSave();
}

export function toggleQueue(): void {
  state.queueOpen = !state.queueOpen;
  scheduleSave();
}

export function toggleLyrics(): void {
  state.lyricsOpen = !state.lyricsOpen;
  // 歌词铺满内容区时，队列面板没有立足之地，直接收起。
  if (state.lyricsOpen && state.queueOpen) {
    state.queueOpen = false;
    scheduleSave();
  }
}

export function closeLyrics(): void {
  state.lyricsOpen = false;
}
