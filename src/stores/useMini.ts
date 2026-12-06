import { ref } from "vue";
import { LogicalPosition, LogicalSize, PhysicalPosition, PhysicalSize } from "@tauri-apps/api/dpi";
import {
  currentMonitor,
  getCurrentWindow,
  monitorFromPoint,
  type Monitor,
} from "@tauri-apps/api/window";

/**
 * 迷你播放器：把同一个窗口缩成一条常驻小条。
 *
 * 不做第二个 WebviewWindow：队列 / 歌词 / 收藏这些都是前端模块级单例，
 * 开第二个窗口就得同步两份状态，成本远大于收益。这里只改窗口尺寸、最小尺寸
 * 和置顶，界面由 MiniPlayer 作为整页浮层接管（与歌词页同一模式）。
 *
 * 关窗（关闭到托盘）不退出迷你；退出迷你（或按 Esc）才恢复原尺寸。
 * 如果用户在迷你态直接退出应用，normal bounds 已写进 localStorage，
 * 下次启动由 restoreAfterMini() 把窗口拉回正常尺寸，避免一直以胶囊高度启动。
 */
const MINI_ON_KEY = "tingyu.mini.on";
const MINI_BOUNDS_KEY = "tingyu.mini.bounds";

export const MINI_WIDTH = 300;
export const MINI_HEIGHT = 64;
const MINI_MIN_WIDTH = 260;
const MINI_MIN_HEIGHT = 56;
const NORMAL_MIN_WIDTH = 900;
const NORMAL_MIN_HEIGHT = 560;
const NORMAL_WIDTH = 1100;
const NORMAL_HEIGHT = 720;
const SCREEN_MARGIN = 24;
/** 最大化窗口先还原再量尺寸；unmaximize 是异步动画，给一帧多一点时间落定。 */
const UNMAXIMIZE_SETTLE_MS = 320;
/** 退出迷你时窗口先还原，等尺寸落进 WebView 布局再切主界面。 */
const RESTORE_SETTLE_MS = 40;

type Bounds = {
  x: number;
  y: number;
  width: number;
  height: number;
  maximized: boolean;
};

export const isMini = ref(false);

/** 退出迷你时先留胶囊当遮罩，等窗口恢复成大窗后再切主界面。 */
export const isRestoring = ref(false);

/** 浏览器预览没有 Tauri IPC，取窗口会抛错；返回 null 让调用退化成只切布局。 */
function currentWindow() {
  try {
    return getCurrentWindow();
  } catch {
    return null;
  }
}

function saveBounds(bounds: Bounds): void {
  try {
    localStorage.setItem(MINI_BOUNDS_KEY, JSON.stringify(bounds));
  } catch {
    // 隐私模式 / 配额满：恢复不了尺寸也不该挡住进入迷你。
  }
}

function readBounds(): Bounds | null {
  try {
    const raw = localStorage.getItem(MINI_BOUNDS_KEY);
    if (!raw) return null;
    const value = JSON.parse(raw) as Partial<Bounds>;
    if (![value.x, value.y, value.width, value.height].every((n) => Number.isFinite(n))) {
      return null;
    }
    return {
      x: value.x as number,
      y: value.y as number,
      width: value.width as number,
      height: value.height as number,
      maximized: Boolean(value.maximized),
    };
  } catch {
    return null;
  }
}

async function applyMini(win: NonNullable<ReturnType<typeof currentWindow>>): Promise<void> {
  // 先切布局再缩窗口：否则缩的那一刻还是三栏外壳，会闪一下被压扁的主界面。
  isMini.value = true;
  // 以窗口中心定位它所在的显示器。currentMonitor() 在多屏下按光标 / 主屏判断，
  // 不保证给到窗口所在那块；monitorFromPoint 更直接。
  const [position, size] = await Promise.all([win.outerPosition(), win.outerSize()]);
  const center = new PhysicalPosition(
    Math.round(position.x + size.width / 2),
    Math.round(position.y + size.height / 2),
  );
  let monitor: Monitor | null = null;
  try {
    monitor = await monitorFromPoint(center.x, center.y);
  } catch {
    monitor = null;
  }
  if (!monitor) monitor = await currentMonitor().catch(() => null);
  await win.setMinSize(new LogicalSize(MINI_MIN_WIDTH, MINI_MIN_HEIGHT));
  if (monitor) {
    const width = Math.round(MINI_WIDTH * monitor.scaleFactor);
    const height = Math.round(MINI_HEIGHT * monitor.scaleFactor);
    const margin = Math.round(SCREEN_MARGIN * monitor.scaleFactor);
    const x = monitor.position.x + monitor.size.width - width - margin;
    const y = monitor.position.y + monitor.size.height - height - margin;
    await win.setSize(new PhysicalSize(width, height));
    await win.setPosition(new PhysicalPosition(x, y));
  } else {
    await win.setSize(new LogicalSize(MINI_WIDTH, MINI_HEIGHT));
  }
  await win.setAlwaysOnTop(true);
  await win.setResizable(false);
  await win.setFocus();
}

export async function enterMini(): Promise<void> {
  if (isMini.value) return;
  const win = currentWindow();
  if (!win) {
    isMini.value = true;
    return;
  }
  let normal: Bounds | null = null;
  try {
    const maximized = await win.isMaximized();
    if (maximized) {
      await win.unmaximize();
      await new Promise((resolve) => setTimeout(resolve, UNMAXIMIZE_SETTLE_MS));
    }
    // 存逻辑坐标，不存 physical：窗口可能在 2x / 1x 两块屏之间移动，
    // 拿旧屏的 physical 去新屏 setSize 会正好缩一半（实测 1100×720 变 550×360）。
    const [position, size, scale] = await Promise.all([
      win.outerPosition(),
      win.outerSize(),
      win.scaleFactor(),
    ]);
    const origin = position.toLogical(scale);
    const logical = size.toLogical(scale);
    normal = {
      x: origin.x,
      y: origin.y,
      width: logical.width,
      height: logical.height,
      maximized,
    };
    saveBounds(normal);
    try {
      localStorage.setItem(MINI_ON_KEY, "1");
    } catch {
      // 同上：标记写不进去只影响退出迷你后的启动兜底。
    }
    await applyMini(win);
  } catch {
    // 任何一步失败都退回常规态，别留一个胶囊高的半成品窗口。
    isMini.value = false;
    try {
      localStorage.removeItem(MINI_ON_KEY);
    } catch {
      /* ignore */
    }
    await win.setMinSize(new LogicalSize(NORMAL_MIN_WIDTH, NORMAL_MIN_HEIGHT)).catch(() => undefined);
    await win.setResizable(true).catch(() => undefined);
    await win.setAlwaysOnTop(false).catch(() => undefined);
    if (normal) {
      await win.setSize(new LogicalSize(normal.width, normal.height)).catch(() => undefined);
      await win.setPosition(new LogicalPosition(normal.x, normal.y)).catch(() => undefined);
      if (normal.maximized) await win.maximize().catch(() => undefined);
    } else {
      await win.setSize(new LogicalSize(NORMAL_WIDTH, NORMAL_HEIGHT)).catch(() => undefined);
    }
  }
}

export async function exitMini(): Promise<void> {
  if (!isMini.value || isRestoring.value) return;
  try {
    localStorage.removeItem(MINI_ON_KEY);
  } catch {
    /* ignore */
  }
  const win = currentWindow();
  if (!win) {
    // 浏览器预览只有布局：直接切回主界面。
    isMini.value = false;
    return;
  }

  // 关键顺序：先把窗口还原到正常尺寸，迷你层继续盖着，等尺寸落进 WebView
  // 布局后再把 isMini 置 false。反过来（先切布局再拉窗口）主界面会先按
  // 300×64 排一遍，然后被窗口拉大，看起来就是「还原时界面已经开始变形」。
  const saved = readBounds();
  isRestoring.value = true;
  try {
    await win.setAlwaysOnTop(false);
    await win.setResizable(true);
    await win.setMinSize(new LogicalSize(NORMAL_MIN_WIDTH, NORMAL_MIN_HEIGHT));
    if (saved) {
      await win.setSize(new LogicalSize(saved.width, saved.height));
      await win.setPosition(new LogicalPosition(saved.x, saved.y));
      if (saved.maximized) await win.maximize();
    } else {
      await win.setSize(new LogicalSize(NORMAL_WIDTH, NORMAL_HEIGHT));
    }
    // 等一帧多一点，确保 WebView 已经按新尺寸完成布局；隐藏窗口下没有可靠
    // 的 rAF，用定时器兜底。
    await new Promise((resolve) => setTimeout(resolve, RESTORE_SETTLE_MS));
  } catch {
    // 恢复失败时窗口至少还是可用尺寸（最小尺寸已放回 900×560）。
    await win.setSize(new LogicalSize(NORMAL_WIDTH, NORMAL_HEIGHT)).catch(() => undefined);
  } finally {
    isMini.value = false;
    isRestoring.value = false;
  }
}

export function toggleMini(): void {
  if (isMini.value) void exitMini();
  else void enterMini();
}

/**
 * 启动兜底：上次是在迷你态退出的，插件会记住胶囊尺寸。
 * 这里把窗口拉回进入迷你前的 bounds，并把「迷你中」标记清掉；
 * 正常启动不受影响。
 */
export async function restoreAfterMini(): Promise<void> {
  let wasMini = false;
  try {
    wasMini = localStorage.getItem(MINI_ON_KEY) === "1";
    if (wasMini) localStorage.removeItem(MINI_ON_KEY);
  } catch {
    return;
  }
  if (!wasMini) return;
  const win = currentWindow();
  if (!win) return;
  const saved = readBounds();
  try {
    await win.setMinSize(new LogicalSize(NORMAL_MIN_WIDTH, NORMAL_MIN_HEIGHT));
    await win.setResizable(true);
    await win.setAlwaysOnTop(false);
    if (saved) {
      await win.setSize(new LogicalSize(saved.width, saved.height));
      await win.setPosition(new LogicalPosition(saved.x, saved.y));
      if (saved.maximized) await win.maximize();
    } else {
      await win.setSize(new LogicalSize(NORMAL_WIDTH, NORMAL_HEIGHT));
    }
  } catch {
    /* 恢复失败就交给 Rust 侧 ensure_window_size 的常规兜底 */
  }
}

export function useMini() {
  return { isMini, enter: enterMini, exit: exitMini, toggle: toggleMini };
}
