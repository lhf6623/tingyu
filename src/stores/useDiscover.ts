import { ref } from "vue";
import { api, errorText, type DiscoverFeed } from "../api";
import { useToast } from "./useToast";

/**
 * 今日推荐的共享状态。
 *
 * 发现页只展示摘要，完整列表在二级页（DailyView）。两处必须看到同一份数据，
 * 否则「换一批」之后点进去还是旧的那 30 首。所以和 usePlaylists 一样放模块级单例，
 * 谁先加载谁负责请求，后进来的直接复用。
 */
const feed = ref<DiscoverFeed | null>(null);
/**
 * 当前这批推荐的稳定 id：`day@序号`。写进播放来源的 id，
 * 换一批后序号递增，卡片据此判断「在播的是不是我这一批」。
 */
const feedId = ref("");
const loading = ref(false);
/** 连点「换一批」时丢掉过期响应。 */
let requestId = 0;
/** feed 成功加载序号，和 day 拼成 feedId；每次换一批 +1。 */
let feedSeq = 0;
/** 跨零点的自动重算只保留一个定时器。 */
let dayTimer: number | undefined;
/** 唤醒监听是模块级单例，只装一次。 */
let wakeWatching = false;
/**
 * 登录态开关：未登录时 ensure/load 一律短路。
 * 唤醒监听装上后不卸载，退出登录后仍会触发 ensure()，
 * 不拦住的话登录页上会弹「读取今日推荐失败：尚未登录」。
 */
let authed = false;

/** 距离下一个本地零点还有多久，多留 1 秒避开边界抖动。 */
function msUntilTomorrow(): number {
  const now = new Date();
  const next = new Date(now.getFullYear(), now.getMonth(), now.getDate() + 1, 0, 0, 1);
  return Math.max(1_000, next.getTime() - now.getTime());
}

/**
 * 今日推荐封面 2×2 拼贴素材：取前四首有封面的歌，缺位留空用底色补，避免拼贴缺角。
 * 发现页 hero 和今日推荐详情页用的是同一份，两处必须一致。
 */
export function dailyCovers(feed: DiscoverFeed | null): string[] {
  const covers = (feed?.daily.tracks ?? [])
    .map((track) => track.coverUrl)
    .filter((url): url is string => Boolean(url))
    .slice(0, 4);
  return Array.from({ length: 4 }, (_, at) => covers[at] ?? "");
}

export function useDiscover() {
  const toast = useToast();

  async function load(refresh = false): Promise<void> {
    const id = ++requestId;
    loading.value = true;
    try {
      const result = await api.discover(refresh);
      if (id !== requestId) return;
      feed.value = result;
      feedId.value = `${result.daily.day}@${++feedSeq}`;
    } catch (error) {
      if (id !== requestId) return;
      toast.error(`读取今日推荐失败：${errorText(error)}`);
    } finally {
      if (id === requestId) loading.value = false;
    }
  }

  /** 本地日期，和 Rust 侧 `local_day_key` 的格式一致。 */
  function todayKey(): string {
    const now = new Date();
    const pad = (value: number) => String(value).padStart(2, "0");
    return `${now.getFullYear()}-${pad(now.getMonth() + 1)}-${pad(now.getDate())}`;
  }

  /**
   * 排到下一个零点：用户可能整晚都停在发现页，「今日推荐」跨天就该换一批。
   * 这里只负责到点触发，日期判断仍由 Rust 侧（day + 账号）和 ensure 把关。
   */
  function scheduleRollover(): void {
    window.clearTimeout(dayTimer);
    dayTimer = window.setTimeout(() => {
      void load();
      scheduleRollover();
    }, msUntilTomorrow());
  }

  /**
   * 合盖、切后台再回来时补一次校验：休眠期间定时器会被推迟，
   * 恢复的瞬间要确认屏幕上还是「今天」的推荐。
   */
  function watchWake(): void {
    if (wakeWatching) return;
    wakeWatching = true;
    const check = () => {
      if (document.visibilityState === "visible") void ensure();
    };
    document.addEventListener("visibilitychange", check);
    window.addEventListener("focus", check);
  }

  /** 进入页面时调用：当天已有数据就直接用；跨天则重新拉（Rust 侧也按日期重算）。 */
  async function ensure(): Promise<void> {
    if (!authed) return;
    watchWake();
    scheduleRollover();
    if (loading.value) return;
    if (feed.value && feed.value.daily.day === todayKey()) return;
    await load();
  }

  /** 登录/登出后清空，别把上一个账号的推荐留在内存里。 */
  function reset() {
    feed.value = null;
    feedId.value = "";
    loading.value = false;
    // 让在途请求的响应作废。
    requestId += 1;
    window.clearTimeout(dayTimer);
    dayTimer = undefined;
  }

  /** useAuth 在登录状态变化时同步进来，唤醒监听据此决定要不要拉数据。 */
  function setAuthed(value: boolean): void {
    authed = value;
  }

  return { feed, feedId, loading, load, ensure, reset, setAuthed };
}
