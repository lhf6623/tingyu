// 入口分流：主窗口挂路由 / 播放器，桌面歌词窗口只挂歌词视图。
import { createApp } from "vue";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { installDragFocusGuard } from "./composables/useWindowControls";
import "./styles.css";
// 放在 styles.css 之后：工具类要能盖住全局元素级规则，但改动不到 scoped 样式。
import "virtual:uno.css";

/**
 * 两个窗口共用同一份前端构建：
 * - 主窗口：路由 + 登录外壳 + 播放器；
 * - 桌面歌词窗口：只有一个独立的歌词视图，不挂路由 / 会话 / 播放器 store。
 *
 * 用窗口 label 判断，而不是给歌词窗再配一个 URL：Tauri 的 WebviewUrl::App
 * 在 dev / 生产两套协议下都能直接落到 index.html，query 反而多一层解析。
 */
function isDesktopLyricsWindow(): boolean {
  try {
    if (getCurrentWindow().label === "desktop-lyrics") return true;
  } catch {
    // 纯浏览器预览没有 Tauri metadata。
  }
  return new URLSearchParams(window.location.search).get("view") === "desktop-lyrics";
}

async function boot(): Promise<void> {
  // 拖拽区在未聚焦窗口第一次按下时只激活、不拖拽；两个窗口都装同一套守卫。
  installDragFocusGuard();

  // 桌面应用不弹浏览器原生右键菜单（检查元素、返回等），列表里的自定义菜单照常触发。
  // 输入框/可编辑区域保留原生菜单，否则复制粘贴会很难用。
  window.addEventListener("contextmenu", (event) => {
    const target = event.target as HTMLElement | null;
    if (target?.closest("input, textarea, [contenteditable]")) return;
    event.preventDefault();
  });

  // 桌面应用里文字也不该被拖选成高亮；输入框例外，保留选字编辑。
  window.addEventListener("selectstart", (event) => {
    const target = event.target as HTMLElement | null;
    if (target?.closest("input, textarea, [contenteditable]")) return;
    event.preventDefault();
  });

  if (isDesktopLyricsWindow()) {
    // 不把 router / 登录 / 播放器单例带进歌词窗：它只认 player-track / tick 事件。
    document.documentElement.classList.add("desktop-lyrics-window");
    const { default: DesktopLyricsWindow } = await import("./views/DesktopLyricsWindow.vue");
    createApp(DesktopLyricsWindow).mount("#app");
    return;
  }

  const [
    { default: App },
    { router },
    { installAuth },
    { usePlayer },
    { restoreAfterMini },
    { initTheme },
  ] = await Promise.all([
    import("./App.vue"),
    import("./router"),
    import("./stores/useAuth"),
    import("./stores/usePlayer"),
    import("./stores/useMini"),
    import("./stores/useTheme"),
  ]);

  // 挂载前先落主题属性，首屏不会按旧配色闪一下。
  initTheme();
  // 会话规则接到路由上：没登录进不了主界面，已登录也不停在登录页。
  installAuth(router);
  // 恢复上次的队列与播放偏好（只恢复状态，不自动播放）。
  void usePlayer().hydrate();
  // 上次是在迷你态退出的：窗口尺寸会被 window-state 记成小条，这里先拉回常规尺寸。
  // 正常启动没有这个标记，函数直接返回。
  void restoreAfterMini();

  createApp(App).use(router).mount("#app");
}

void boot();
