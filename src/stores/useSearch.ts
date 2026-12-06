import { ref } from "vue";
import { api, errorText, type ArtistHit, type Page, type Track } from "../api";
import { useCache } from "./useCache";
import { useToast } from "./useToast";

/**
 * 搜索相关的共享状态。
 *
 * 标题栏输入框、下拉候选、结果页要读写同一份数据，靠路由参数传会丢：
 * 同一个路由重复进入不会重建组件，`onMounted` 也不会再跑。
 * 所以关键词、结果、分页、历史全部收敛到这里，组件只负责渲染和触发。
 */
const HISTORY_KEY = "search-history";
const HISTORY_LIMIT = 8;
const SUGGEST_LIMIT = 6;

const toast = useToast();
const pageCacheOwner = useCache();

/**
 * 结果页缓存：同一关键词 + 同一页在 TTL 内直接复用。
 * 上下切页面、删一个字再打回来都是高频重复查询，重复打请求没意义。
 * 缓存键里带上 `useCache().version`，设置页点「刷新」时自动整体失效。
 */
const CACHE_TTL_MS = 5 * 60 * 1000;
const CACHE_MAX = 40;

/**
 * 带 TTL + LRU 的小缓存。歌曲分页和歌手候选各一份实例，
 * 键空间天然隔离——否则 `6:0:周杰伦` 这种键会让歌手候选命中歌曲分页。
 */
class TtlCache<T> {
  private entries = new Map<string, { at: number; version: number; value: T }>();

  constructor(private readonly max: number) {}

  get(key: string): T | null {
    const hit = this.entries.get(key);
    if (!hit) return null;
    if (hit.version !== pageCacheOwner.version.value || Date.now() - hit.at > CACHE_TTL_MS) {
      this.entries.delete(key);
      return null;
    }
    // 命中后挪到队尾，实现 LRU 淘汰。
    this.entries.delete(key);
    this.entries.set(key, hit);
    return hit.value;
  }

  set(key: string, value: T) {
    this.entries.set(key, { at: Date.now(), version: pageCacheOwner.version.value, value });
    while (this.entries.size > this.max) {
      const oldest = this.entries.keys().next().value;
      if (oldest === undefined) break;
      this.entries.delete(oldest);
    }
  }
}

const pageCache = new TtlCache<Page<Track>>(CACHE_MAX);
const artistCache = new TtlCache<ArtistHit[]>(CACHE_MAX);

function cacheKey(query: string, start: number, limit: number) {
  return `${limit}:${start}:${query}`;
}

const keyword = ref("");
const submitted = ref("");
const results = ref<Track[]>([]);
const loading = ref(false);
const nextStart = ref(0);
const hasMore = ref(false);
const suggestions = ref<Track[]>([]);
const artistSuggestions = ref<ArtistHit[]>([]);
const suggesting = ref(false);
const history = ref<string[]>(readHistory());

// 候选请求会乱序返回，用序号丢弃过期响应。
let suggestSeq = 0;

function readHistory(): string[] {
  try {
    const raw = JSON.parse(localStorage.getItem(HISTORY_KEY) ?? "[]");
    return Array.isArray(raw)
      ? raw.filter((item): item is string => typeof item === "string").slice(0, HISTORY_LIMIT)
      : [];
  } catch {
    return [];
  }
}

function persistHistory() {
  try {
    localStorage.setItem(HISTORY_KEY, JSON.stringify(history.value));
  } catch {
    // 存不进去不影响搜索。
  }
}

function remember(query: string) {
  const text = query.trim();
  if (!text) return;
  history.value = [text, ...history.value.filter((item) => item !== text)].slice(0, HISTORY_LIMIT);
  persistHistory();
}

function clearHistory() {
  history.value = [];
  persistHistory();
}

/** 结果请求序号：候选点击和页面兜底可能连着发两次，旧响应必须丢弃。 */
let searchSeq = 0;

async function runSearch(query?: string, reset = true) {
  const text = (query ?? keyword.value).trim();
  if (!text) return;
  keyword.value = text;

  const start = reset ? 0 : nextStart.value;
  const key = cacheKey(text, start, 30);
  const cached = pageCache.get(key);
  if (cached) {
    // 命中也走同一套赋值逻辑，保证分页游标、当前关键词一致。
    applyPage(text, cached, reset);
    return;
  }

  const seq = ++searchSeq;
  loading.value = true;
  try {
    const page = await api.search(text, start, 30);
    // 已经有更新的请求在跑：这份结果作废，否则会把新关键词的列表覆盖掉。
    if (seq !== searchSeq) return;
    pageCache.set(key, page);
    applyPage(text, page, reset);
  } catch (error) {
    if (seq === searchSeq) toast.error(`搜索失败：${errorText(error)}`);
  } finally {
    if (seq === searchSeq) loading.value = false;
  }
}

function applyPage(text: string, page: Page<Track>, reset: boolean) {
  results.value = reset ? page.items : [...results.value, ...page.items];
  nextStart.value = page.nextStart;
  hasMore.value = page.hasMore;
  submitted.value = text;
  if (reset) remember(text);
}

/**
 * 下拉候选：防抖在调用方做，这里只保证响应顺序。
 * 歌曲和歌手并发拉，任一路失败都只是少一组，不影响另一组显示。
 */
async function suggest(query: string) {
  const text = query.trim();
  const seq = ++suggestSeq;
  if (!text) {
    suggestions.value = [];
    artistSuggestions.value = [];
    suggesting.value = false;
    return;
  }

  const songKey = cacheKey(text, 0, SUGGEST_LIMIT);
  const artistKey = `${SUGGEST_LIMIT}:${text}`;
  const cachedSongs = pageCache.get(songKey);
  const cachedArtists = artistCache.get(artistKey);

  if (cachedSongs && cachedArtists) {
    if (seq === suggestSeq) {
      suggestions.value = cachedSongs.items;
      artistSuggestions.value = cachedArtists;
      suggesting.value = false;
    }
    return;
  }

  suggesting.value = true;
  const [songs, artists] = await Promise.all([
    cachedSongs
      ? Promise.resolve(cachedSongs)
      : api
          .search(text, 0, SUGGEST_LIMIT)
          .then((page) => {
            pageCache.set(songKey, page);
            return page;
          })
          .catch(() => null),
    cachedArtists
      ? Promise.resolve(cachedArtists)
      : api
          .searchArtists(text, SUGGEST_LIMIT)
          .then((hits) => {
            artistCache.set(artistKey, hits);
            return hits;
          })
          .catch(() => null),
  ]);

  // 过期响应直接丢弃：新的一轮已接管 suggestions/artistSuggestions。
  if (seq !== suggestSeq) return;
  suggestions.value = songs?.items ?? [];
  artistSuggestions.value = artists ?? [];
  suggesting.value = false;
}

/** 回到空白搜索页：清掉关键词、结果和候选，历史保留。 */
function reset() {
  keyword.value = "";
  submitted.value = "";
  results.value = [];
  nextStart.value = 0;
  hasMore.value = false;
  suggestions.value = [];
  artistSuggestions.value = [];
  suggestSeq += 1;
}

export function useSearch() {
  return {
    keyword,
    submitted,
    results,
    loading,
    hasMore,
    suggestions,
    artistSuggestions,
    suggesting,
    history,
    runSearch,
    suggest,
    remember,
    clearHistory,
    reset,
  };
}
