import { createApp } from "vue";
import App from "./App.vue";
import { router } from "./router";
import { installAuth } from "./stores/useAuth";
import { usePlayer } from "./stores/usePlayer";
import { restoreAfterMini } from "./stores/useMini";
import { initTheme } from "./stores/useTheme";
import { installDragFocusGuard } from "./composables/useWindowControls";
import "./styles.css";
// 放在 styles.css 之后：工具类要能盖住全局元素级规则，但改动不到 scoped 样式。
import "virtual:uno.css";

// 挂载前先落主题属性，首屏不会按旧配色闪一下。
initTheme();

// 全局装一次：失焦窗口点拖拽区时只激活、不拖拽，避免 macOS 上窗口跳位。
installDragFocusGuard();

// 会话规则接到路由上：没登录进不了主界面，已登录也不停在登录页。
installAuth(router);

// 恢复上次的队列与播放偏好（只恢复状态，不自动播放）。
void usePlayer().hydrate();

// 上次是在迷你态退出的：窗口尺寸会被 window-state 记成小条，这里先拉回常规尺寸。
// 正常启动没有这个标记，函数直接返回。
void restoreAfterMini();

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

createApp(App).use(router).mount("#app");
