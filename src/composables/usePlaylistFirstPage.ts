import { api, type PlaylistPage } from "../api";
import { sharedFirstPage } from "./useFirstPage";

/** 歌单首屏（start=0）跨实例共享；翻页不走这里，各实例自己翻。 */
export function fetchPlaylistFirstPage(id: string, kind: string): Promise<PlaylistPage> {
  return sharedFirstPage(`playlist:${kind}:${id}`, () => api.playlistDetail(id, kind, 0, 50));
}
