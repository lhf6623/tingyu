import { listen } from "@tauri-apps/api/event";
import { onBeforeUnmount, onMounted } from "vue";
import { usePlayer } from "../stores/usePlayer";
import { useShortcuts, type ShortcutAction } from "../stores/useShortcuts";

/**
 * 快捷键与托盘菜单的「播放控制」接线。
 *
 * 只在主界面（已登录）挂载：没有会话就没有这层接线，看不见的播放器不会被驱动。
 * 应用内 keydown、全局快捷键回调、托盘事件都汇到同一个 run()，
 * 键位表与录制逻辑仍归 useShortcuts，这里只负责把它们接到播放器上。
 */
export function usePlaybackShortcuts() {
  const player = usePlayer();
  const shortcuts = useShortcuts();

  /** 播放控制动作的唯一执行入口；具体键位由 useShortcuts 的绑定表决定。 */
  function run(action: ShortcutAction) {
    switch (action) {
      case "toggle":
        player.toggle();
        break;
      case "next":
        player.next();
        break;
      case "previous":
        player.previous();
        break;
    }
  }

  // 全局快捷键的系统回调经 dispatch 也走到这里。
  const stopListening = shortcuts.onAction(run);

  function onKeydown(event: KeyboardEvent) {
    // 设置页正在录制新快捷键，捕获层已拦下事件，这里再让路一次。
    if (shortcuts.recording.value) return;
    const target = event.target as HTMLElement | null;
    if (target && ["INPUT", "TEXTAREA", "SELECT"].includes(target.tagName)) return;

    // 未绑定的组合不 preventDefault，浏览器/系统默认行为（Ctrl+R 等）不受影响。
    const action = shortcuts.findAction(shortcuts.comboFromEvent(event) ?? "");
    if (!action) return;
    event.preventDefault();
    shortcuts.dispatch(action);
  }

  let unlistenTray: (() => void) | undefined;
  let disposed = false;

  /** 注销托盘监听。事件总线可能已经不可用，注销失败不该冒成未处理的 rejection。 */
  function stopTray() {
    const stop = unlistenTray;
    unlistenTray = undefined;
    if (stop) void Promise.resolve(stop()).catch(() => undefined);
  }

  onMounted(async () => {
    window.addEventListener("keydown", onKeydown);
    try {
      // 托盘菜单的播放控制由 Rust 侧发事件过来，音频元素只在前端。
      unlistenTray = await listen<string>("tray-player", (event) => {
        if (event.payload === "toggle") run("toggle");
        else if (event.payload === "next") run("next");
        else if (event.payload === "previous") run("previous");
      });
    } catch {
      // 没有事件总线（浏览器预览）就只保留键盘这一路，不抛未处理的 rejection。
      return;
    }
    // 等事件总线的这段时间里可能已经退出登录，别把监听留成孤儿。
    if (disposed) stopTray();
  });

  onBeforeUnmount(() => {
    disposed = true;
    stopListening();
    window.removeEventListener("keydown", onKeydown);
    stopTray();
  });
}
