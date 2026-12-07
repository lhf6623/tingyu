import { onBeforeUnmount, ref } from "vue";
import { invoke } from "@tauri-apps/api/core";
import { useTauriEvent } from "./useTauriEvent";

/**
 * 窗口未聚焦时的「光标是否在窗口内」状态。
 *
 * macOS 的 AppKit 只把鼠标移动交给 key window，WKWebView 的 :hover 在窗口
 * 失焦后就不再更新；Tauri 也还没有 inactive window 的鼠标事件
 * （tauri-apps/tauri#11386）。这里由 Rust 侧低频读光标位置，只在进出窗口时
 * 发一个布尔事件，前端拿它给迷你胶囊 / 歌词页补一份 hover 状态。
 *
 * 调用方只在真正需要补丁时 start()：迷你态失焦、歌词页失焦。窗口重新聚焦
 * 立刻 stop()，交回给原生 :hover，不额外跑轮询。
 *
 * 迷你条和歌词页都常驻挂载（没显示也在），两边的 focus 监听都会在窗口聚焦时
 * 跑一遍 stop()。这里用 watching 挡住「没 start 过也发 stop」的 IPC：否则每次
 * 焦点回来都会各发一次 stop_window_pointer_watch，而 Rust 侧根本没在轮询。
 *
 * 两个平台都需要：macOS 是 AppKit 只给 key window 发鼠标事件；Windows 上
 * WebView2 失焦后同样不更新 :hover（2026-12-07 试着关掉，迷你胶囊换键和
 * 歌词页悬停唤回都会失效）。
 */
export function usePointerInside() {
  const inside = ref(false);
  let watching = false;

  // 监听只建一次（组件卸载时由 useTauriEvent 解绑）。start 时先清空旧状态，
  // Rust 第一轮检查会把真实状态发回来，不会出现「上一轮 true 残留」。
  useTauriEvent<boolean>("window-pointer", (payload) => {
    inside.value = payload;
  });

  function start() {
    if (watching) return;
    watching = true;
    inside.value = false;
    void invoke("start_window_pointer_watch").catch(() => {
      // 浏览器预览没有 Tauri IPC：保持 CSS :hover 即可。
    });
  }

  function stop() {
    if (!watching) return;
    watching = false;
    inside.value = false;
    void invoke("stop_window_pointer_watch").catch(() => {
      /* 同上 */
    });
  }

  onBeforeUnmount(() => {
    stop();
  });

  return { inside, start, stop };
}
