import { ref } from "vue";
import { api, errorText } from "../api";
import { useLibrary } from "../stores/useLibrary";
import { useToast } from "../stores/useToast";

/**
 * 收藏 / 取消收藏。
 *
 * 列表行、队列、播放栏、迷你条四处入口的交互完全一致：先查服务端真实状态再取反，
 * 成功后同步会话内覆盖（心形和列表不会各说各话），失败时提示并保持原状。
 * 真正在变的只有「弹不弹 toast」和「按什么粒度去重」，所以收在这里，用参数区分。
 *
 * 去重集合按组件实例各一份：列表行按曲目、播放栏和迷你条只有一个当前曲。
 */
export function useFavoriteToggle() {
  const library = useLibrary();
  const toast = useToast();
  const pending = ref(new Set<string>());

  function isPending(trackId: string): boolean {
    return pending.value.has(trackId);
  }

  /**
   * @param options.silent 不弹 toast（迷你胶囊只有 340×64，弹层会糊满整条）
   */
  async function toggle(trackId: string, options: { silent?: boolean } = {}): Promise<void> {
    if (pending.value.has(trackId)) return;
    pending.value = new Set(pending.value).add(trackId);
    try {
      // 先查真实状态再取反，不盲切布尔值。
      const exists = await api.favoriteExist(trackId);
      await api.setFavorite(trackId, !exists);
      library.setFavorite(trackId, !exists);
      if (!options.silent) toast.info(exists ? "已取消收藏" : "已收藏");
    } catch (error) {
      if (!options.silent) toast.error(`操作失败：${errorText(error)}`);
    } finally {
      const next = new Set(pending.value);
      next.delete(trackId);
      pending.value = next;
    }
  }

  return { toggle, isPending };
}
