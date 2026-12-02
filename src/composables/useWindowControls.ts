import { ref } from "vue";
import { invoke } from "@tauri-apps/api/core";
import { getCurrentWindow } from "@tauri-apps/api/window";

type AppWindow = ReturnType<typeof getCurrentWindow>;

/**
 * 窗口控制（最小化 / 最大化 / 关闭）与最大化状态。
 *
 * 标题栏和歌词覆盖层都要用：歌词盖住整个窗口后，原生标题栏被压在下面，
 * 必须由覆盖层自己提供这几个按钮，否则窗口既关不掉也拖不动。
 * 状态放模块级，两处共用同一份，避免各自维护导致图标状态不一致。
 */

/**
 * macOS 上 acceptFirstMouse + data-tauri-drag-region 会争同一帧：
 * 失焦窗口第一次点拖拽区时，「激活窗口」和 Tauri 的 start_dragging 同时发生，
 * 拖拽拿到的坐标基准还没随激活更新，窗口就会跳一下（严重时会甩出屏幕）。
 *
 * 这里在 window 捕获阶段抢在 Tauri 的 document 冒泡监听之前：
 * 窗口未聚焦时掐断这次点击，只 setFocus 激活，不交给拖拽；
 * 窗口已聚焦时完全放行，拖拽和双击最大化照常。
 * 于是在失焦状态下第一次点击只激活窗口，第二次点击才拖动——正是原生窗口的语义。
 *
 * 焦点判定用 blur 状态 + document.hasFocus() 双重保险：macOS 上激活事件与
 * mousedown 有竞态，单一来源可能已经是 true；两者都为真才判定已聚焦。
 * 宁可多拦一次（只激活、再点一次即可拖动），也不能让窗口跳位。
 */
let guardInstalled = false;
let blurred = false;

/** 这套逻辑只为 macOS 的 acceptFirstMouse 竞态服务。 */
function isMacOS(): boolean {
  return /Macintosh|Mac OS X/.test(navigator.userAgent);
}

export function installDragFocusGuard() {
  if (guardInstalled) return;
  // Windows / Linux 的激活顺序没有这个跳位问题；反过来，这两个平台上一旦
  // blur 之后没等到 focus（切 DevTools、原生菜单、托盘藏窗再显示），
  // 这里的捕获阶段拦截会把 Tauri 的拖拽一直吞掉，标题栏就再也拖不动。
  if (!isMacOS()) return;
  // 纯浏览器预览没有 Tauri IPC，也没有拖拽脚本，没必要装。
  if (!currentWindow()) return;
  guardInstalled = true;

  window.addEventListener("blur", () => {
    blurred = true;
  });
  window.addEventListener("focus", () => {
    blurred = false;
  });

  window.addEventListener(
    "mousedown",
    (event) => {
      if (event.button !== 0) return;
      const target = event.target as HTMLElement | null;
      // 与 Tauri drag.js 的判定一致：只有直接带属性的元素才算拖拽区。
      // 按钮、搜索框等子元素不带属性，它们的首次点击仍由 acceptFirstMouse 正常响应。
      if (!target?.hasAttribute?.("data-tauri-drag-region")) return;
      // 已聚焦 => 交给 Tauri 走正常的拖拽 / 双击最大化。
      if (!blurred && document.hasFocus()) return;
      // 未聚焦 => 这次点击只用来激活窗口，掐断传播以免 Tauri 同时启动拖拽。
      event.stopImmediatePropagation();
      event.preventDefault();
      void currentWindow()?.setFocus().catch(() => {});
    },
    true, // 捕获阶段：早于 Tauri 挂在 document 冒泡阶段的 mousedown 监听
  );
}

// 纯浏览器环境（例如 vite dev 直接预览）没有 Tauri IPC，顶层调用会抛错。
// 延后到真正要用时再取窗口，缺失时窗口按钮退化为无操作，不影响真实 Tauri 窗口。
function currentWindow(): AppWindow | null {
  try {
    return getCurrentWindow();
  } catch {
    return null;
  }
}

const maximized = ref(false);

async function sync() {
  try {
    maximized.value = (await currentWindow()?.isMaximized()) ?? false;
  } catch {
    maximized.value = false;
  }
}

let started = false;

function start() {
  if (started) return;
  started = true;
  void sync();
  // 监听挂到应用生命周期结束：窗口只有一个，没必要反复解绑。
  void currentWindow()?.onResized(() => void sync());
}

async function minimize() {
  await currentWindow()?.minimize();
}

async function toggleMaximize() {
  const win = currentWindow();
  if (!win) return;
  await win.toggleMaximize();
  await sync();
}

/** 走 Tauri 的关闭请求：开了「关闭到托盘」时会被 Rust 侧拦下并隐藏窗口。 */
async function close() {
  await currentWindow()?.close();
}

/** 打开 WebView 调试控制台（release 构建需要 Cargo 的 devtools feature）。 */
async function openDevtools() {
  try {
    await invoke("open_devtools");
  } catch {
    // 纯浏览器预览没有 Tauri IPC，无操作。
  }
}

export function useWindowControls() {
  start();
  return { maximized, minimize, toggleMaximize, close, openDevtools };
}
