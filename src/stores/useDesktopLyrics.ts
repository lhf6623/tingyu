import { reactive, ref } from "vue";
import { listen } from "@tauri-apps/api/event";
import {
  api,
  DESKTOP_LYRICS_EVENTS,
  type DesktopLyricsSettings,
  type DesktopLyricsStatus,
} from "../api";
import { DEFAULT_DESKTOP_LYRICS_SETTINGS } from "../lyricsStyle";

/**
 * 桌面歌词窗口的开关 / 锁定 / 样式（模块级单例）。
 *
 * 窗口由 Rust 按需创建，主窗口这里只当遥控器：显示状态、锁定状态和外观设置
 * 都以 Rust 为准，任何一边改动都会收到事件。设置页改完先在本地实时预览，
 * 160ms 防抖后写入 Rust，再由事件同步给歌词窗。
 */
export const isDesktopLyricsOpen = ref(false);
export const isDesktopLyricsLocked = ref(false);
export const desktopLyricsSettings = reactive<DesktopLyricsSettings>({
  ...DEFAULT_DESKTOP_LYRICS_SETTINGS,
});

let initialized: Promise<void> | null = null;
let settingsDirty = false;
let settingsRevision = 0;
let saveTimer: number | undefined;
/** 同一时刻只允许一个 save 在途：命令是异步的，交错会让旧快照后落盘。 */
let saveInFlight = false;
let saveQueued = false;

function applyStatus(status: DesktopLyricsStatus): void {
  isDesktopLyricsOpen.value = status.open;
  isDesktopLyricsLocked.value = status.locked;
}

/** 只注册一次；模块被多个组件引用也不会重复接事件。 */
export function initDesktopLyrics(): Promise<void> {
  if (initialized) return initialized;
  initialized = (async () => {
    try {
      await listen<DesktopLyricsStatus>(DESKTOP_LYRICS_EVENTS.state, (event) => applyStatus(event.payload));
    } catch {
      // 纯浏览器预览没有事件总线。
    }
    // 设置页是这个 store 的唯一写入方；保存响应已经带回 Rust 校正后的值。
    // 不再监听 settings 事件，避免迟到的事件把更新的本地值改回去。
    try {
      applyStatus(await api.desktopLyricsStatus());
    } catch {
      // 没有 Tauri IPC 时保持关闭态即可。
    }
    try {
      const loaded = await api.desktopLyricsSettings();
      if (!settingsDirty && saveTimer === undefined) {
        Object.assign(desktopLyricsSettings, loaded);
        settingsRevision += 1;
      }
    } catch {
      // 读取失败就用默认样式，不影响打开歌词窗。
    }
  })();
  return initialized;
}

function persistSettings(): void {
  if (saveInFlight) {
    // 有 save 在途时只记「还有新值」，等它落盘后再发最新快照，保证写入顺序。
    saveQueued = true;
    return;
  }
  saveInFlight = true;
  const revision = settingsRevision;
  const snapshot = { ...desktopLyricsSettings };
  void api
    .desktopLyricsSaveSettings(snapshot)
    .then((saved) => {
      if (revision === settingsRevision) {
        Object.assign(desktopLyricsSettings, saved);
        settingsDirty = false;
      }
    })
    .catch(() => {
      // 保存失败保留本地值，下一次修改会再试；不回滚用户刚调好的样式。
      if (revision === settingsRevision) settingsDirty = false;
    })
    .finally(() => {
      saveInFlight = false;
      if (saveQueued) {
        saveQueued = false;
        if (settingsDirty) persistSettings();
      }
    });
}

function scheduleSettingsSave(): void {
  if (saveTimer !== undefined) window.clearTimeout(saveTimer);
  saveTimer = window.setTimeout(() => {
    saveTimer = undefined;
    persistSettings();
  }, 160);
}

export function updateDesktopLyricsSettings(patch: Partial<DesktopLyricsSettings>): void {
  Object.assign(desktopLyricsSettings, patch);
  settingsDirty = true;
  settingsRevision += 1;
  scheduleSettingsSave();
}

export function resetDesktopLyricsSettings(): void {
  updateDesktopLyricsSettings({ ...DEFAULT_DESKTOP_LYRICS_SETTINGS });
}

export async function toggleDesktopLyrics(): Promise<void> {
  await initDesktopLyrics();
  try {
    applyStatus(isDesktopLyricsOpen.value ? await api.desktopLyricsClose() : await api.desktopLyricsOpen());
  } catch {
    // 窗口创建失败不把主界面拖进错误态；用户再点一次即可重试。
  }
}

export async function closeDesktopLyrics(): Promise<void> {
  await initDesktopLyrics();
  try {
    applyStatus(await api.desktopLyricsClose());
  } catch {
    /* 窗口可能已被系统销毁，保持关闭态 */
  }
}

export async function setDesktopLyricsLocked(locked: boolean): Promise<void> {
  await initDesktopLyrics();
  try {
    // 设置页在关窗时禁用锁定开关；这里仍兜住「先锁再开」的调用顺序。
    if (locked && !isDesktopLyricsOpen.value) applyStatus(await api.desktopLyricsOpen());
    applyStatus(await api.desktopLyricsSetLocked(locked));
  } catch {
    /* 同 toggle：失败不改变现有状态 */
  }
}

export function useDesktopLyrics() {
  void initDesktopLyrics();
  return {
    open: isDesktopLyricsOpen,
    locked: isDesktopLyricsLocked,
    settings: desktopLyricsSettings,
    toggle: toggleDesktopLyrics,
    close: closeDesktopLyrics,
    setLocked: setDesktopLyricsLocked,
    updateSettings: updateDesktopLyricsSettings,
    resetSettings: resetDesktopLyricsSettings,
  };
}
