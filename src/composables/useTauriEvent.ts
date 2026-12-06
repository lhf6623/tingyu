import { onBeforeUnmount } from "vue";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";

/**
 * 订阅一个 Tauri 事件，组件卸载时自动解绑。
 *
 * 之前每个地方都手写一遍「let unlisten；listen().then(判断是否已卸载再决定解绑还是存下)」，
 * 加 onBeforeUnmount 清理；既啰嗦，又容易漏掉「监听建立之前组件就卸载了」的竞态。
 * 纯浏览器预览没有事件总线，listen 会 reject，这里吞掉（与原先各处一致）。
 *
 * @param handler 只收 payload，不暴露 Tauri 的 event 包装。
 */
export function useTauriEvent<T>(name: string, handler: (payload: T) => void): void {
  let unlisten: UnlistenFn | undefined;
  let disposed = false;

  void listen<T>(name, (event) => handler(event.payload))
    .then((stop) => {
      if (disposed) stop();
      else unlisten = stop;
    })
    .catch(() => undefined);

  onBeforeUnmount(() => {
    disposed = true;
    unlisten?.();
    unlisten = undefined;
  });
}
