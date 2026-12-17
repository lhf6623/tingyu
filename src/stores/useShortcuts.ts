import { ref } from "vue";
import { register, unregisterAll } from "@tauri-apps/plugin-global-shortcut";

/**
 * 快捷键（模块级单例）。每个动作一套键位 + 一个「全局」开关：
 *
 * - 未勾选全局：窗口聚焦时经 usePlaybackShortcuts 的 keydown 查表执行；
 * - 勾选全局：注册为系统级快捷键（tauri-plugin-global-shortcut），
 *   未聚焦也生效；聚焦时同样由系统回调触发，所以应用内查表会跳过
 *   已勾选全局的动作，避免一次按键执行两遍。
 *
 * 绑定存 localStorage（与主题同一路数）；组合串格式固定为
 * 「Ctrl+Alt+Shift+Meta+键」按此顺序拼接。设置页录制新键时由本模块的
 * 窗口捕获监听接管按键并 stopPropagation，usePlaybackShortcuts 见到 recording
 * 标志也会让路，双保险避免录制时误触发播放。
 */
export type ShortcutAction = "toggle" | "next" | "previous" | "volumeUp" | "volumeDown";

/** 设置页展示顺序与文案。 */
export const SHORTCUT_ORDER: ShortcutAction[] = [
  "toggle",
  "next",
  "previous",
  "volumeUp",
  "volumeDown",
];

export const SHORTCUT_LABELS: Record<ShortcutAction, string> = {
  toggle: "播放 / 暂停",
  next: "下一首",
  previous: "上一首",
  volumeUp: "增大音量",
  volumeDown: "减小音量",
};

/** 空串表示该动作未绑定快捷键。三键组合（Ctrl+Alt+…）比两键更不容易被别的软件占用。 */
export const DEFAULT_BINDINGS: Record<ShortcutAction, string> = {
  toggle: "Ctrl+Alt+Space",
  next: "Ctrl+Alt+ArrowRight",
  previous: "Ctrl+Alt+ArrowLeft",
  volumeUp: "Ctrl+Alt+ArrowUp",
  volumeDown: "Ctrl+Alt+ArrowDown",
};

const APP_STORAGE_KEY = "tingyu.shortcuts";
const GLOBAL_FLAGS_KEY = "tingyu.shortcuts.globalOn";
const MODIFIER_KEYS = new Set(["Control", "Shift", "Alt", "Meta"]);

/** 展示时把方向键等长名换成符号，其余原样。 */
const DISPLAY: Record<string, string> = {
  ArrowRight: "→",
  ArrowLeft: "←",
  ArrowUp: "↑",
  ArrowDown: "↓",
};

/**
 * 把按键事件归一化成组合串。只按了修饰键返回 null（不构成可绑定的组合）。
 * 单字符统一转大写，空格与 Esc 用固定名，保证录制与执行两侧串法一致。
 */
export function comboFromEvent(event: KeyboardEvent): string | null {
  let key = event.key;
  if (MODIFIER_KEYS.has(key)) return null;
  if (key === " ") key = "Space";
  else if (key === "Escape") key = "Esc";
  else if (key.length === 1) key = key.toUpperCase();
  const parts: string[] = [];
  if (event.ctrlKey) parts.push("Ctrl");
  if (event.altKey) parts.push("Alt");
  if (event.shiftKey) parts.push("Shift");
  if (event.metaKey) parts.push("Meta");
  parts.push(key);
  return parts.join("+");
}

/** 组合串转展示文案：Ctrl+ArrowRight → 「Ctrl + →」，空串显示「未设置」。 */
export function formatCombo(combo: string): string {
  if (!combo) return "未设置";
  return combo
    .split("+")
    .map((part) => DISPLAY[part] ?? part)
    .join(" + ");
}

/**
 * 组合串转插件加速器串。插件按 keyboard_types::Code 解析：
 * 字母要 KeyL、数字要 Digit1、Esc 要 Escape；方向键与 Space 本身就是 Code 名。
 * 解析不了返回 null（不注册）。
 */
function toAccelerator(combo: string): string | null {
  if (!combo) return null;
  const parts = combo.split("+");
  const key = parts.pop();
  if (!key || parts.some((part) => !["Ctrl", "Alt", "Shift", "Meta"].includes(part))) return null;
  let code = key;
  if (/^[a-z]$/i.test(code)) code = `Key${code.toUpperCase()}`;
  else if (/^[0-9]$/.test(code)) code = `Digit${code}`;
  else if (code === "Esc") code = "Escape";
  return [...parts, code].join("+");
}

function emptyBindings(): Record<ShortcutAction, string> {
  return Object.fromEntries(SHORTCUT_ORDER.map((action) => [action, ""])) as Record<
    ShortcutAction,
    string
  >;
}

/** 读存档并按 defaults 兜底；存档里多余的键忽略，坏档整体回落。 */
function loadMap(storageKey: string, defaults: Record<ShortcutAction, string>) {
  const base = { ...defaults };
  try {
    const raw = localStorage.getItem(storageKey);
    if (raw) {
      const parsed = JSON.parse(raw) as Partial<Record<ShortcutAction, unknown>>;
      for (const action of SHORTCUT_ORDER) {
        const value = parsed[action];
        if (typeof value === "string") base[action] = value;
      }
    }
  } catch {
    // 存档坏了就整体回落默认，不阻塞启动。
  }
  // 新增动作的默认键位可能恰好是旧存档里用户已经配给别的动作的组合。
  // 同键位只保留先出现的动作，后来者置空，避免一次按键触发两个动作或重复注册全局键。
  const assigned = new Set<string>();
  for (const action of SHORTCUT_ORDER) {
    const combo = base[action];
    if (!combo) continue;
    if (assigned.has(combo)) base[action] = "";
    else assigned.add(combo);
  }
  return base;
}

/** 全局开关默认全开。 */
function loadGlobalFlags(): Record<ShortcutAction, boolean> {
  const base = Object.fromEntries(SHORTCUT_ORDER.map((action) => [action, true])) as Record<
    ShortcutAction,
    boolean
  >;
  try {
    const raw = localStorage.getItem(GLOBAL_FLAGS_KEY);
    if (!raw) return base;
    const parsed = JSON.parse(raw) as Partial<Record<ShortcutAction, unknown>>;
    for (const action of SHORTCUT_ORDER) {
      const value = parsed[action];
      if (typeof value === "boolean") base[action] = value;
    }
  } catch {
    return base;
  }
  return base;
}

const bindings = ref(loadMap(APP_STORAGE_KEY, DEFAULT_BINDINGS));
const globalOn = ref(loadGlobalFlags());
const recording = ref<ShortcutAction | null>(null);
const error = ref("");

/** 动作分发：应用内 keydown 与全局回调都汇到这里，由 usePlaybackShortcuts 注册真正执行。 */
type ActionHandler = (action: ShortcutAction) => void;
const handlers = new Set<ActionHandler>();

function dispatch(action: ShortcutAction) {
  for (const handler of handlers) handler(action);
}

function save() {
  try {
    localStorage.setItem(APP_STORAGE_KEY, JSON.stringify(bindings.value));
  } catch {
    // 存不进去不影响当前会话的使用。
  }
}

function saveGlobalFlags() {
  try {
    localStorage.setItem(GLOBAL_FLAGS_KEY, JSON.stringify(globalOn.value));
  } catch {
    // 同上，存不进就算了。
  }
}

/**
 * 应用内查表。已勾选全局的动作被跳过——系统注册的快捷键在聚焦时也会触发，
 * 这里再执行一次就变成一次按键切两首歌。
 */
function findAction(combo: string): ShortcutAction | null {
  if (!combo) return null;
  for (const action of SHORTCUT_ORDER) {
    if (bindings.value[action] === combo && !globalOn.value[action]) return action;
  }
  return null;
}

function startRecording(action: ShortcutAction) {
  recording.value = action;
  error.value = "";
}

function cancelRecording() {
  recording.value = null;
}

function resetAll() {
  bindings.value = { ...DEFAULT_BINDINGS };
  globalOn.value = Object.fromEntries(SHORTCUT_ORDER.map((action) => [action, true])) as Record<
    ShortcutAction,
    boolean
  >;
  save();
  saveGlobalFlags();
  recording.value = null;
  error.value = "";
  void syncGlobal();
}

function onRecordKeydown(event: KeyboardEvent) {
  const action = recording.value;
  if (!action) return;
  event.preventDefault();
  event.stopPropagation();
  if (event.key === "Escape") {
    recording.value = null;
    return;
  }
  if (event.key === "Delete" || event.key === "Backspace") {
    bindings.value = { ...bindings.value, [action]: "" };
    save();
    recording.value = null;
    if (globalOn.value[action]) void syncGlobal();
    return;
  }
  const combo = comboFromEvent(event);
  if (!combo) return; // 只按了修饰键，继续等完整组合。
  const owner = SHORTCUT_ORDER.find((item) => item !== action && bindings.value[item] === combo);
  if (owner) {
    error.value = `${formatCombo(combo)} 已被「${SHORTCUT_LABELS[owner]}」占用，请换一个组合`;
    recording.value = null;
    return;
  }
  bindings.value = { ...bindings.value, [action]: combo };
  save();
  error.value = "";
  recording.value = null;
  if (globalOn.value[action]) void syncGlobal();
}

/** 勾选/取消全局开关后重新同步注册。 */
function setGlobal(action: ShortcutAction, on: boolean) {
  if (globalOn.value[action] === on) return;
  globalOn.value = { ...globalOn.value, [action]: on };
  saveGlobalFlags();
  void syncGlobal();
}

let syncing = false;

/** 按当前绑定与开关重放注册：先全注销再逐个注册，失败的报出来但不影响其他键。 */
async function syncGlobal() {
  if (syncing) return;
  syncing = true;
  try {
    await unregisterAll();
  } catch {
    // 插件不可用（浏览器预览等环境），整个同步作罢。
    syncing = false;
    return;
  }
  for (const action of SHORTCUT_ORDER) {
    if (!globalOn.value[action]) continue;
    const accel = toAccelerator(bindings.value[action]);
    if (!accel) continue;
    try {
      await register(accel, (event) => {
        if (event.state !== "Pressed") return;
        dispatch(action);
      });
    } catch {
      error.value = `全局快捷键 ${formatCombo(bindings.value[action])}（${SHORTCUT_LABELS[action]}）注册失败，可能被其他应用占用`;
    }
  }
  syncing = false;
}

let installed = false;

function install() {
  if (installed) return;
  installed = true;
  // 捕获阶段挂 window，先于主界面的冒泡监听；配合 stopPropagation
  // 保证录制中的按键不会被快捷键执行层吃掉。
  window.addEventListener("keydown", onRecordKeydown, true);
  // 启动即按存档恢复全局注册；失败静默，设置页改动时会再次同步。
  void syncGlobal();
}

export function useShortcuts() {
  install();
  return {
    bindings,
    globalOn,
    recording,
    error,
    findAction,
    comboFromEvent,
    dispatch,
    onAction(handler: ActionHandler) {
      handlers.add(handler);
      return () => handlers.delete(handler);
    },
    startRecording,
    cancelRecording,
    setGlobal,
    resetAll,
  };
}
