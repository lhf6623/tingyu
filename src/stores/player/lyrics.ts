import { watch } from "vue";
import { api, artistText, type LyricsDoc, type Track } from "../../api";
import { normalizeLyricsDoc } from "../../lyricsDoc";
import { current, state } from "./state";

const lyricCache = new Map<string, LyricsDoc | null>();

/**
 * 只认最后一次歌词请求：快速切歌时，旧请求的 loading / 结果不能落到新歌上。
 * 展开歌词页后马上切下一首，最容易撞上这个竞态。
 */
let lyricsSeq = 0;

/** 歌词按 track.id 缓存，null 表示确认没有，避免反复请求。 */
export async function loadLyrics(track: Track): Promise<void> {
  const seq = ++lyricsSeq;
  const cached = lyricCache.get(track.id);
  if (cached !== undefined) {
    // 旧缓存可能还带着 "原文^译文"，命中缓存时也统一拆开。
    const value = cached ? normalizeLyricsDoc(cached) : null;
    if (value !== cached) lyricCache.set(track.id, value);
    state.lyricsLoading = false;
    state.lyrics = value;
    return;
  }
  state.lyricsLoading = true;
  state.lyrics = null;
  try {
    const doc = await api.lyrics(track.id, track.title, artistText(track));
    const value = doc.lines.length ? normalizeLyricsDoc(doc) : null;
    lyricCache.set(track.id, value);
    if (seq === lyricsSeq && current.value?.id === track.id) state.lyrics = value;
  } catch {
    // 歌词拿不到不影响播放，也不弹错。
    lyricCache.set(track.id, null);
  } finally {
    if (seq === lyricsSeq) state.lyricsLoading = false;
  }
}

/**
 * 歌词页没开时换歌：只丢掉上一首的歌词，不预取。
 * 展开歌词层时 ensureLyrics() 会按需加载——歌词只服务歌词页，
 * 后台没人看的页面不该为每首歌拉一次。
 */
export function clearLyrics(): void {
  lyricsSeq += 1;
  state.lyrics = null;
  state.lyricsLoading = false;
}

/**
 * 展开歌词层时按需加载。
 *
 * 换歌时不预取（见 clearLyrics），所以展开这一刻要补上；恢复上次队列后
 * 没按过播放、current 有歌但还没取过歌词，也走这里。
 * 已加载、正在加载或确认没歌词（缓存为 null）都由 loadLyrics 自己挡住重复请求。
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
