import { watch } from "vue";
import { api, artistText, type LyricsDoc, type Track } from "../../api";
import { current, state } from "./state";

const lyricCache = new Map<string, LyricsDoc | null>();

/** 歌词按 track.id 缓存，null 表示确认没有，避免反复请求。 */
export async function loadLyrics(track: Track): Promise<void> {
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
 * 展开歌词层时补一次。
 *
 * loadLyrics 原本只跟着换歌走：恢复上次队列后没按过播放时，current 有歌、
 * state.lyrics 却是空的，展开歌词层会被误判成「没有可用歌词」。
 * 已加载、正在加载或确实没歌词（缓存为 null）都不重复请求。
 */
export function ensureLyrics(): void {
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
