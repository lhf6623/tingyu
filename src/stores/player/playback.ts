import { api, errorText } from "../../api";
import { useToast } from "../useToast";
import { clearLyrics, loadLyrics } from "./lyrics";
import { noteSeek, resetListening } from "./listening";
import { current, scheduleSave, state } from "./state";

/**
 * 与 Rust 播放引擎的取流 / 控制通道。
 *
 * 音源与 Now Playing 都在 Rust 进程（见 src-tauri/src/player.rs、media.rs）：
 * 这里只负责把「要播哪首」变成 player_load，并把控制命令转过去。
 * 播放时钟全部由 player-tick 回推，前端不自行推进。
 */
const toast = useToast();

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

/** 供 hydrate 起序号：恢复现场也要占据一个序号。 */
export function nextSeq(): number {
  return ++loadSeq;
}

/** 事件是否属于当前这次加载。 */
export function isCurrentSeq(seq: number): boolean {
  return seq === loadSeq;
}

/** Rust 侧已有解码器（ready 之后）。 */
export function markSourceReady(): void {
  hasSource = true;
}

/** 冷启动 / 停播后清掉「已有解码器」的标记。 */
export function resetSource(): void {
  hasSource = false;
}

/**
 * 点歌 / 切歌入口：立刻切 UI，请求串行化，在途期间只记最后一次意图。
 * 注意这里只登记意图，真正的取流在 pumpLoads 里串行执行。
 */
export function loadAndPlay(index: number): void {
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

async function pumpLoads(): Promise<void> {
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

async function runLoad(index: number): Promise<void> {
  const track = state.queue[index];
  if (!track) return;
  const seq = ++loadSeq;
  state.cursor = index;
  state.position = 0;
  state.duration = track.durationSeconds ?? 0;
  state.buffering = true;
  state.playing = false;
  hasSource = false;
  resetListening();
  scheduleSave();
  // 歌词只服务歌词页：没展开就不预取，省掉一次没必要的上游请求；
  // 展开时由 lyrics.ts 的 ensureLyrics 补上。展开状态下换歌才继续跟着取。
  if (state.lyricsOpen) void loadLyrics(track);
  else clearLyrics();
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

/** 停播并作废在途加载。清队列、退出登录都走这里。 */
export function stopPlayback(): void {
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

/** 队列增删后更新系统里的「第 N / M 首」；换歌本身由 player_load 带过去，不用重复发。 */
export function syncQueueMeta(): void {
  if (!hasSource) return;
  void api.playerQueueMeta(loadSeq, state.cursor, state.queue.length).catch(() => undefined);
}

/** 播放 / 暂停。没有解码器（冷启动、刚失败）就先加载当前曲，而不是发 pause/resume。 */
export function toggle(): void {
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

function sendSeek(seconds: number, seq: number): void {
  lastSeekSent = performance.now();
  pendingSeek = null;
  void api.playerSeek(seq, seconds).catch(() => undefined);
}

/** 跳到绝对秒数。控制中心的 seek 带的是秒，UI 进度条传比例，都汇到这里。 */
export function seekSeconds(seconds: number): void {
  if (!hasSource || !Number.isFinite(seconds)) return;
  const clamped = Math.min(
    Math.max(seconds, 0),
    state.duration > 0 ? state.duration : seconds,
  );
  // 拖动期间产生的进度跳变不能算进收听时长。
  noteSeek();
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

/** 进度条比例 → 秒。 */
export function seek(ratio: number): void {
  if (!Number.isFinite(state.duration) || state.duration <= 0) return;
  seekSeconds(Math.min(Math.max(ratio, 0), 1) * state.duration);
}
