import { onBeforeUnmount, ref } from "vue";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";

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
 */
export function usePointerInside() {
  const inside = ref(false);
  let unlisten: (() => void) | undefined;
  let disposed = false;
  let watching = false;

  // 监听只建一次。start 时先清空旧状态，Rust 第一轮检查会把真实状态发回来，
  // 不会出现「上一轮 true 残留」。
  void listen<boolean>("window-pointer", (event) => {
    inside.value = event.payload;
  })
    .then((fn) => {
      if (disposed) fn();
      else unlisten = fn;
    })
    .catch(() => {
      // 浏览器预览没有事件总线。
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
    disposed = true;
    unlisten?.();
    unlisten = undefined;
    stop();
  });

  return { inside, start, stop };
}
