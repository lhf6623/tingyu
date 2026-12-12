<script setup lang="ts">
import { onActivated, onBeforeUnmount, onDeactivated, onMounted, ref, shallowRef } from "vue";

/**
 * 带自绘滚动条的滚动区。
 *
 * 用法：把它套在**原本就负责滚动**的元素外面，滚动仍然归里面那个元素管：
 *
 *   <ScrollArea class="sa-page">
 *     <section class="page">…</section>
 *   </ScrollArea>
 *
 * 之所以不把滚动挪进组件：页面被 KeepAlive 缓存，滚动位置是跟着页面实例走的；
 * 外面再套一层真正的滚动容器，就会变成所有页面共用一个滚动区，缓存位置也就丢了。
 *
 * 组件做三件事：
 * 1. 把子元素的原生滚动条整条隐藏（不占槽位，内容按完整宽度排版）；
 * 2. 在右侧浮一条自绘滑块，只在指针移进滚动区、滚动进行中或拖动时出现；
 * 3. 滚到底（提前 loadMargin 像素）时发 load-more，要不要续页由调用方决定。
 */
const props = withDefaults(
  defineProps<{
    /** 滑块最短长度（px）：内容再长也留得住一个能抓的把手。 */
    minThumb?: number;
    /** 滚动停下后多久淡出（ms）。指针还停在滚动区上时不淡出。 */
    idleHideMs?: number;
    /** 距底多少 px 算「到底」；内容比视口还矮时也算到底，正好补上「一页没装满」。 */
    loadMargin?: number;
    /** 调用方的门：只有它为 true 才发 load-more，用来挡加载中 / 已到末页 / 上次失败。 */
    canLoad?: boolean;
  }>(),
  { minThumb: 32, idleHideMs: 700, loadMargin: 300, canLoad: true },
);

const emit = defineEmits<{ "load-more": [] }>();

/** 挂到真正的滚动元素上：原生滚动条只在 JS 绑定成功后才隐藏，绑定失败仍有兜底。 */
const HOST_CLASS = "sa-host";

const root = ref<HTMLElement | null>(null);
/** 真正的滚动元素，即 root 的第一个元素子节点（页面根 / 列表容器）。 */
const scroller = shallowRef<HTMLElement | null>(null);

const visible = ref(false);
const dragging = ref(false);
const thumbHeight = ref(0);
const thumbTop = ref(0);

/** 指针是否停在滚动区里。只参与可见性计算，不需要触发渲染，所以不放 ref。 */
let hovering = false;
let raf = 0;
let hideTimer: number | undefined;
let resizeObserver: ResizeObserver | undefined;
let mutationObserver: MutationObserver | undefined;
let dragPointer: number | null = null;
let dragStartY = 0;
let dragStartScroll = 0;
/** 子元素真的是滚动容器才接管；overflow: hidden 的页面（登录门）不画条。 */
let hostScrollable = true;
/** 触底续页的闸门：一次触底只发一次，等滚回底部之外（或换滚动元素）才重新上膛。 */
let armed = true;

function directChild(): HTMLElement | null {
  const child = root.value?.firstElementChild;
  if (!(child instanceof HTMLElement)) return null;
  return child.classList.contains("sa-rail") ? null : child;
}

/**
 * 约定「root 的第一个元素子节点」就是滚动元素。
 * 一页一个 ScrollArea 时它不会变；条件渲染换根、热更新这类情况仍按变化处理：
 * 换人时解绑旧监听、重新观察，避免监听挂在已经不在文档里的元素上。
 */
function bindScroller() {
  const next = directChild();
  if (next !== scroller.value) {
    scroller.value?.classList.remove(HOST_CLASS);
    scroller.value?.removeEventListener("scroll", onScroll);
    scroller.value = next;
    scroller.value?.classList.add(HOST_CLASS);
    scroller.value?.addEventListener("scroll", onScroll, { passive: true });
    hostScrollable = scroller.value
      ? ["auto", "scroll", "overlay"].includes(getComputedStyle(scroller.value).overflowY)
      : false;
    resizeObserver?.disconnect();
    if (scroller.value) resizeObserver?.observe(scroller.value);
    visible.value = false;
    dragging.value = false;
    armed = true;
  }
  measure();
}

function measure() {
  const el = scroller.value;
  if (!el) return;
  // 内容比视口矮时下面会提前 return，但那正是「一页没装满、该续页」的情况，先判。
  checkReach();
  if (!hostScrollable) {
    visible.value = false;
    thumbHeight.value = 0;
    return;
  }
  const viewport = el.clientHeight;
  const content = el.scrollHeight;
  // 内容没溢出就根本没有滚动条，连槽位都不该有存在感。
  if (viewport <= 0 || content <= viewport + 1) {
    visible.value = false;
    thumbHeight.value = 0;
    return;
  }
  const natural = (viewport / content) * viewport;
  const height = Math.min(Math.max(natural, props.minThumb), viewport);
  const maxScroll = Math.max(content - viewport, 1);
  const maxTop = Math.max(viewport - height, 0);
  thumbHeight.value = height;
  thumbTop.value = (el.scrollTop / maxScroll) * maxTop;
  // 指针已经停在页面上、内容这时才撑出滚动条的情况（首屏数据 / 图片加载完）：直接露面。
  if (hovering) reveal();
}

/**
 * 触底续页：真正的滚动元素就在这儿，直接按几何位置判断，不用再挂哨兵元素。
 * 也不能换成带 rootMargin 的 IntersectionObserver——margin 只扩展 root 的框，
 * 穿不过这层滚动容器自己的裁剪，等哨兵真的露头时已经晚了一步。
 */
function checkReach() {
  const el = scroller.value;
  if (!el || !hostScrollable) return;
  const atEnd = el.scrollTop + el.clientHeight >= el.scrollHeight - props.loadMargin;
  // 滚出底部才重新上膛：一次触底只发一次，不能每帧滚动都发。
  if (!atEnd) {
    armed = true;
    return;
  }
  if (!armed || !props.canLoad) return;
  armed = false;
  emit("load-more");
}

function scheduleMeasure() {
  if (raf) return;
  raf = requestAnimationFrame(() => {
    raf = 0;
    measure();
  });
}

function reveal() {
  if (!thumbHeight.value) return;
  window.clearTimeout(hideTimer);
  hideTimer = undefined;
  visible.value = true;
}

function scheduleHide(delay = props.idleHideMs) {
  window.clearTimeout(hideTimer);
  hideTimer = window.setTimeout(() => {
    hideTimer = undefined;
    if (!hovering && dragPointer === null) visible.value = false;
  }, delay);
}

function onScroll() {
  measure();
  if (dragPointer !== null) return;
  // 键盘 / 触控板滚动时指针可能不在滚动区上，也短暂露一下。
  if (!hovering) {
    reveal();
    scheduleHide();
  }
}

function onPointerEnter() {
  hovering = true;
  reveal();
}

function onPointerLeave() {
  hovering = false;
  if (dragPointer !== null) return;
  scheduleHide(120);
}

/** 切到别的应用时指针状态不会再更新，主动收起，免得回来时还挂着一条。 */
function onWindowBlur() {
  hovering = false;
  if (dragPointer === null) visible.value = false;
}

/**
 * 自绘滑块浮在滚动元素外面，滚轮落在滑块上时浏览器不会去滚里面的元素。
 * 指针正好停在滚动条上还要继续滚，是很常见的动作，这里手动转发。
 */
function onThumbWheel(event: WheelEvent) {
  const el = scroller.value;
  if (!el) return;
  event.preventDefault();
  el.scrollTop += event.deltaY;
  reveal();
  scheduleHide();
}

function onThumbDown(event: PointerEvent) {
  const el = scroller.value;
  if (!el) return;
  event.preventDefault();
  dragPointer = event.pointerId;
  dragging.value = true;
  dragStartY = event.clientY;
  dragStartScroll = el.scrollTop;
  window.clearTimeout(hideTimer);
  hideTimer = undefined;
  (event.currentTarget as HTMLElement).setPointerCapture(event.pointerId);
}

function onThumbMove(event: PointerEvent) {
  if (dragPointer === null || event.pointerId !== dragPointer) return;
  const el = scroller.value;
  if (!el) return;
  const range = Math.max(el.clientHeight - thumbHeight.value, 1);
  const maxScroll = Math.max(el.scrollHeight - el.clientHeight, 1);
  el.scrollTop = dragStartScroll + ((event.clientY - dragStartY) / range) * maxScroll;
}

function onThumbUp(event: PointerEvent) {
  if (dragPointer === null || event.pointerId !== dragPointer) return;
  dragPointer = null;
  dragging.value = false;
  const target = event.currentTarget as HTMLElement;
  if (target.hasPointerCapture?.(event.pointerId)) {
    target.releasePointerCapture(event.pointerId);
  }
  scheduleHide(260);
}

onMounted(() => {
  resizeObserver = new ResizeObserver(scheduleMeasure);
  // 内容高度经常在首屏请求/翻页/图片加载后才定下来，光靠 ResizeObserver 看不到。
  mutationObserver = new MutationObserver(bindScroller);
  if (root.value) {
    mutationObserver.observe(root.value, { childList: true, subtree: true });
    // 封面等图片撑高内容时不会触发 DOM 变更，补一个捕获阶段的 load。
    root.value.addEventListener("load", scheduleMeasure, true);
  }
  window.addEventListener("resize", scheduleMeasure);
  window.addEventListener("blur", onWindowBlur);
  bindScroller();
  void document.fonts?.ready.then(scheduleMeasure).catch(() => undefined);
  scheduleMeasure();
});

onActivated(() => {
  scheduleMeasure();
});

/** KeepAlive 把页面摘下来时指针可能还停在上面，别把「悬停中」的状态带回来。 */
onDeactivated(() => {
  // 离开页面时重新上膛：回到页面若停在底部，就再续一页，和原来哨兵重新进入视口的效果一致。
  // 放在 deactivated 而不是 activated，是为了避开首次挂载时 onMounted 已经发过一次的情况。
  armed = true;
  hovering = false;
  dragPointer = null;
  dragging.value = false;
  visible.value = false;
  window.clearTimeout(hideTimer);
});

onBeforeUnmount(() => {
  scroller.value?.classList.remove(HOST_CLASS);
  scroller.value?.removeEventListener("scroll", onScroll);
  resizeObserver?.disconnect();
  mutationObserver?.disconnect();
  window.removeEventListener("resize", scheduleMeasure);
  window.removeEventListener("blur", onWindowBlur);
  root.value?.removeEventListener("load", scheduleMeasure, true);
  window.clearTimeout(hideTimer);
  if (raf) cancelAnimationFrame(raf);
});
</script>

<template>
  <div
    ref="root"
    class="scroll-area relative flex min-h-0 min-w-0 flex-col"
    @pointerenter="onPointerEnter"
    @pointerleave="onPointerLeave"
  >
    <slot />

    <div
      class="sa-rail pointer-events-none absolute inset-y-0 right-0 z-20 w-2.5 transition-opacity duration-150"
      :class="visible ? 'opacity-100' : 'opacity-0'"
      aria-hidden="true"
    >
      <div
        class="sa-thumb absolute left-[3px] w-1 rounded-pill transition-colors duration-150 will-change-transform"
        :class="[
          visible ? 'pointer-events-auto' : 'pointer-events-none',
          dragging ? 'bg-scroll-thumb-hover' : 'bg-scroll-thumb hover:bg-scroll-thumb-hover',
        ]"
        :style="{ height: `${thumbHeight}px`, transform: `translateY(${thumbTop}px)` }"
        @pointerdown="onThumbDown"
        @pointermove="onThumbMove"
        @pointerup="onThumbUp"
        @pointercancel="onThumbUp"
        @lostpointercapture="onThumbUp"
        @wheel="onThumbWheel"
      />
    </div>
  </div>
</template>

<style>
/* 滑块的定位/尺寸已经走工具类；原生滚动条的伪元素只能留在这里。
 * 自绘轨道的 10px 宽度和 z-index 20（低于队列抽屉的 25）由模板上的 w-2.5 / z-20 保证。 */
/* 原生滚动条整条隐藏、width/height 归零：滚动条不再占槽位，内容按完整宽度排版，
 * 左右留白对称；实际能滚的仍是这个元素，自绘滑块浮在右缘。
 * 只作用在 ScrollArea 的直接子元素上，不碰嵌套滚动区。 */
.scroll-area > :not(.sa-rail) {
  flex: 1 1 auto;
  min-width: 0;
  min-height: 0;
}

.scroll-area > .sa-host {
  scrollbar-width: none;
}

.scroll-area > .sa-host::-webkit-scrollbar {
  width: 0;
  height: 0;
}

.scroll-area > .sa-host::-webkit-scrollbar-track,
.scroll-area > .sa-host::-webkit-scrollbar-corner {
  background: transparent;
}

.scroll-area > .sa-host::-webkit-scrollbar-button {
  display: none;
}

/* 原生滑块始终透明，避免和自绘滑块叠成一条更深的线。 */
.scroll-area > .sa-host::-webkit-scrollbar-thumb,
.scroll-area > .sa-host::-webkit-scrollbar-thumb:hover {
  background-color: transparent;
}
</style>
