import { getCurrentWindow } from "@tauri-apps/api/window";

export type AppWindow = ReturnType<typeof getCurrentWindow>;

/**
 * 当前窗口；纯浏览器预览（vite dev 直接开页面）没有 Tauri metadata，取窗口会抛错。
 * 返回 null 时调用方退化成「无操作」，不影响真实 Tauri 窗口里的行为。
 */
export function currentAppWindow(): AppWindow | null {
  try {
    return getCurrentWindow();
  } catch {
    return null;
  }
}
