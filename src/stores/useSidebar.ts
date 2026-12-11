import { ref } from "vue";
import { comboFromEvent } from "./useShortcuts";

/**
 * 左栏收起状态（模块级单例）。
 *
 * 只做三件事：读存档、写存档、接管应用内的 Ctrl+B。
 * 不注册系统级快捷键——这个键只在听屿窗口聚焦时生效，不去抢别的软件，
 * 设置页的快捷键列表里也只是展示，没有「全局」开关。
 * 存 localStorage 而不是设置页：这是「窗口形态」而不是业务偏好，
 * 刷新 / 重开窗口都应该保持上次的样子。
 */
const STORAGE_KEY = "tingyu.sidebar.collapsed";

/** 展开 / 收起侧栏的键位；设置页只读展示用，实际判定见下面的 keydown 监听。 */
export const SIDEBAR_TOGGLE_COMBO = "Ctrl+B";

function loadCollapsed(): boolean {
  try {
    return localStorage.getItem(STORAGE_KEY) === "1";
  } catch {
    // 隐私模式 / 存档损坏：展开态是更安全的默认值。
    return false;
  }
}

const collapsed = ref(loadCollapsed());

function toggle() {
  collapsed.value = !collapsed.value;
  try {
    localStorage.setItem(STORAGE_KEY, collapsed.value ? "1" : "0");
  } catch {
    // 存不进去不影响当前会话的切换。
  }
}

/** 焦点在输入框里时不劫持按键：搜索框、设置页录制快捷键都走自己的键盘逻辑。 */
function isEditable(target: EventTarget | null) {
  if (!(target instanceof HTMLElement)) return false;
  return (
    target.isContentEditable ||
    target.closest("input, textarea, select, [contenteditable='true']") !== null
  );
}

let installed = false;

function install() {
  if (installed) return;
  installed = true;
  window.addEventListener("keydown", (event) => {
    if (event.defaultPrevented || event.repeat || event.isComposing) return;
    if (isEditable(event.target)) return;
    if (comboFromEvent(event) !== SIDEBAR_TOGGLE_COMBO) return;
    event.preventDefault();
    toggle();
  });
}

export function useSidebar() {
  install();
  return { collapsed, toggle };
}
