import type { PlaySource, Track } from "../api";
import { usePlayer } from "../stores/usePlayer";

/**
 * 列表页的「播放全部 / 播放第 N 首」。
 *
 * 七个页面本来各写一遍同一件事：整张列表进队列、带上来源；
 * 来源有的是常量（收藏 / 历史），有的跟着页面变（专辑 / 歌单 / 歌手 / 今日推荐），
 * 所以传 getter 而不是值。列表为空时直接不播。
 */
export function useListPlayback(tracks: () => Track[], source: () => PlaySource) {
  const player = usePlayer();

  function playAll(): void {
    const list = tracks();
    if (list.length) player.playList(list, 0, source());
  }

  function play(_track: Track, index: number): void {
    player.playList(tracks(), index, source());
  }

  return { playAll, play };
}
