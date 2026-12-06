import { api } from "../../api";
import { current, state } from "./state";

/**
 * 播放历史上报用的几个变量。
 *
 * `listenedSeconds` 只累加**真实推进**的播放进度：暂停不推进，拖动进度条会产生大跳变，
 * 用 `seekingUntil` 与单次增量上限挡掉。上报的秒数宁可少也不能虚报，否则账号历史会失真。
 * `reported` 保证同一首歌（同一次加载）只上报一次，单曲循环不会刷出一串重复记录。
 */
const REPORT_MIN_SECONDS = 30;
let listenedSeconds = 0;
let lastListenAt = 0;
/** 拖动进度条后的静默截止时间：这期间的时间跳变不算收听。 */
let seekingUntil = 0;
let reported = false;

/** 每次换歌重新计数。 */
export function resetListening(): void {
  listenedSeconds = 0;
  lastListenAt = 0;
  seekingUntil = 0;
  reported = false;
}

/** ready 时把进度基准对到实际起播点，避免第一帧被算成一次巨大跳变。 */
export function anchorListening(position: number): void {
  lastListenAt = position;
}

/** 拖动进度条后 500ms 内的时间跳变不计入收听。 */
export function noteSeek(): void {
  seekingUntil = performance.now() + 500;
}

/**
 * 累计真实收听的秒数：只认两次 tick 之间正向且合理的增量。
 * 暂停时进度不推进，拖动进度会跳变，单曲循环归零则是负值——都被这里挡在外面。
 */
export function accrueListening(position: number): void {
  const delta = position - lastListenAt;
  lastListenAt = position;
  if (performance.now() < seekingUntil) return;
  if (delta > 0 && delta < 5) listenedSeconds += delta;
  maybeReportPlay();
}

/** 达阈值后每首歌只报一次；失败静默——它只影响账号历史，不该打断播放。 */
function maybeReportPlay(): void {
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
