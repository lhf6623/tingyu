import { onBeforeUnmount, onMounted, type Ref } from "vue";

type DismissOptions = {
  /** 监听的事件：浮层 / 抽屉用 pointerdown（比 click 早），菜单类用 click。默认 pointerdown。 */
  event?: "pointerdown" | "click";
  /** 捕获阶段。pointerdown 默认捕获（拖标题栏、点窗口按钮也能立刻收起），click 默认冒泡。 */
  capture?: boolean;
  /** 命中这些选择器的点击不算「点外面」，交给开关按钮自己 toggle。 */
  ignore?: string;
  /** 窗口失焦也收起。 */
  onBlur?: boolean;
  /** Esc 也收起。 */
  onEscape?: boolean;
  /** 右键时也收起（右键菜单打开时再右键别处：先收起，再让新菜单打开）。 */
  onContextMenu?: boolean;
};

/**
 * 「点外面 / 失焦 / Esc 就收起」的浮层关闭逻辑。
 *
 * 播放栏音量面板、队列抽屉、搜索下拉、列表右键菜单、侧栏账号菜单都是这一套。
 * 之前五处各写一份，事件源和判定细节已经对不齐（有的 click、有的 pointerdown 捕获，
 * 有的处理 Esc 有的不处理），统一到这里，差异用参数表达。
 *
 * @param within 浮层内部元素；点它内部不收起。传 undefined 表示任何点击都算外面。
 * @param close 收起回调，调用方自己保证幂等（面板本来就关着时再关一次没副作用）。
 */
export function useDismiss(
  within: Ref<HTMLElement | null> | undefined,
  close: () => void,
  options: DismissOptions = {},
): void {
  const eventName = options.event ?? "pointerdown";
  const capture = options.capture ?? eventName === "pointerdown";

  function onOutside(event: Event) {
    const target = event.target as Node | null;
    if (within?.value?.contains(target)) return;
    if (options.ignore && target instanceof Element && target.closest(options.ignore)) return;
    close();
  }

  function onBlur() {
    close();
  }

  function onKeydown(event: KeyboardEvent) {
    if (event.key === "Escape") close();
  }

  onMounted(() => {
    window.addEventListener(eventName, onOutside, capture);
    if (options.onBlur) window.addEventListener("blur", onBlur);
    if (options.onEscape) window.addEventListener("keydown", onKeydown);
    if (options.onContextMenu) window.addEventListener("contextmenu", onOutside, true);
  });

  onBeforeUnmount(() => {
    window.removeEventListener(eventName, onOutside, capture);
    if (options.onBlur) window.removeEventListener("blur", onBlur);
    if (options.onEscape) window.removeEventListener("keydown", onKeydown);
    if (options.onContextMenu) window.removeEventListener("contextmenu", onOutside, true);
  });
}
