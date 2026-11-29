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
const loading = ref(false);
/** 连点「换一批」时丢掉过期响应。 */
let requestId = 0;

export function useDiscover() {
  const toast = useToast();

  async function load(refresh = false): Promise<void> {
    const id = ++requestId;
    loading.value = true;
    try {
      const result = await api.discover(refresh);
      if (id !== requestId) return;
      feed.value = result;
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

  /** 进入页面时调用：当天已有数据就直接用；跨天则重新拉（Rust 侧也按日期重算）。 */
  async function ensure(): Promise<void> {
    if (loading.value) return;
    if (feed.value && feed.value.daily.day === todayKey()) return;
    await load();
  }

  /** 登录/登出后清空，别把上一个账号的推荐留在内存里。 */
  function reset() {
    feed.value = null;
    loading.value = false;
    // 让在途请求的响应作废。
    requestId += 1;
  }

  return { feed, loading, load, ensure, reset };
}
