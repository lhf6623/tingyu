<script setup lang="ts">
import { onBeforeUnmount, onMounted, ref } from "vue";
import { getCurrentWindow } from "@tauri-apps/api/window";
import Icon from "./Icon.vue";
import { artistText, maskDuration } from "../api";
import { useWindowControls } from "../composables/useWindowControls";
import { exitMini, isMini } from "../stores/useMini";
import { usePlayer } from "../stores/usePlayer";

/**
 * 迷你播放器窗口的内容。
 *
 * 窗口本身还是主窗口（见 stores/useMini.ts），这里只负责 420×96 的紧凑布局：
 * 封面 / 曲目 / 上一下一 / 退出 / 关闭，底部一条可拖的进度线。
 * 不要 import PlayerBar —— 那边的音量面板、收藏、音质、队列在迷你尺寸里放不下，
 * 迷你条只复用 usePlayer 的 state 与动作。
 */
const player = usePlayer();
const { state, current, progress } = player;
const { close } = useWindowControls();

const bar = ref<HTMLDivElement | null>(null);
const seeking = ref(false);

/**
 * macOS 上 acceptFirstMouse 与 start_dragging 会在同一帧抢事件：
 * 窗口未聚焦时第一次按下，激活与拖拽同时发生，拖拽用的坐标基准还没更新，
 * 窗口会跳到别处（主界面标题栏也踩过，见 useWindowControls.installDragFocusGuard）。
 * 这里用同一套策略：未聚焦时这次按下只激活，下一次才真正拖。
 */
let blurred = false;

function onWindowBlur() {
  blurred = true;
}

function onWindowFocus() {
  blurred = false;
}

function ratioFromEvent(event: PointerEvent): number {
  const element = bar.value;
  if (!element) return 0;
  const rect = element.getBoundingClientRect();
  return Math.min(Math.max((event.clientX - rect.left) / rect.width, 0), 1);
}

function onSeekDown(event: PointerEvent) {
  if (event.button !== 0 || !current.value) return;
  (event.currentTarget as HTMLElement).setPointerCapture?.(event.pointerId);
  seeking.value = true;
  player.seek(ratioFromEvent(event));
}

function onSeekMove(event: PointerEvent) {
  if (seeking.value) player.seek(ratioFromEvent(event));
}

function onSeekUp(event: PointerEvent) {
  if (!seeking.value) return;
  seeking.value = false;
  player.seek(ratioFromEvent(event));
}

/**
 * 整条空白处都能拖窗。不用 data-tauri-drag-region：Tauri 会在那个属性上
 * 顺手接管双击最大化，而迷你条是不可缩放的，双击把它拉大很突兀。
 * 按钮、进度条、封面有自己的点击语义，不参与拖拽。
 */
async function onBarPointerDown(event: PointerEvent) {
  if (event.button !== 0) return;
  const target = event.target as HTMLElement | null;
  if (target?.closest("button, .progress")) return;
  if (blurred || !document.hasFocus()) {
    // 第一次按下只负责激活；交给下一次拖动，避免窗口跳位。
    try {
      await getCurrentWindow().setFocus();
    } catch {
      /* 浏览器预览没有窗口 */
    }
    return;
  }
  try {
    await getCurrentWindow().startDragging();
  } catch {
    // 浏览器预览没有 Tauri 窗口；忽略即可。
  }
}

function onKeydown(event: KeyboardEvent) {
  if (event.key === "Escape") void exitMini();
}

onMounted(() => {
  window.addEventListener("keydown", onKeydown);
  window.addEventListener("blur", onWindowBlur);
  window.addEventListener("focus", onWindowFocus);
});

onBeforeUnmount(() => {
  window.removeEventListener("keydown", onKeydown);
  window.removeEventListener("blur", onWindowBlur);
  window.removeEventListener("focus", onWindowFocus);
});
</script>

<template>
  <Transition name="mini-sheet">
    <div v-if="isMini" class="mini" @pointerdown="onBarPointerDown">
    <button class="cover-btn" title="退出迷你播放器" aria-label="退出迷你播放器" @click="exitMini">
      <img v-if="current?.coverUrl" class="cover" :src="current.coverUrl" alt="" />
      <span v-else class="cover" />
      <span class="cover-hint"><Icon name="win-restore" :size="14" /></span>
    </button>

    <div class="meta">
      <div class="title">{{ current?.title ?? "未在播放" }}</div>
      <div class="sub">{{ current ? artistText(current) : "" }}</div>
      <div class="times">
        {{ maskDuration(state.position * 1000) }} / {{ maskDuration(state.duration * 1000) }}
      </div>
    </div>

    <div class="controls">
      <button class="icon-btn" title="上一首" :disabled="!current" @click="player.previous()">
        <Icon name="prev" :size="15" />
      </button>
      <button
        class="play"
        :disabled="!current"
        :title="state.buffering ? '正在加载…' : '播放 / 暂停'"
        @click="player.toggle()"
      >
        <span v-if="state.buffering" class="play-loading" aria-hidden="true"><i /><i /><i /></span>
        <Icon v-else :name="state.playing ? 'pause' : 'play'" :size="14" />
      </button>
      <button class="icon-btn" title="下一首" :disabled="!current" @click="player.next()">
        <Icon name="next" :size="15" />
      </button>
      <span class="divider" aria-hidden="true" />
      <button class="icon-btn narrow" title="退出迷你播放器" @click="exitMini">
        <Icon name="win-restore" :size="13" />
      </button>
      <button class="icon-btn narrow" title="关闭到托盘" @click="close">
        <Icon name="close" :size="13" />
      </button>
    </div>

    <div
      ref="bar"
      class="progress"
      @pointerdown.stop="onSeekDown"
      @pointermove="onSeekMove"
      @pointerup="onSeekUp"
      @pointercancel="onSeekUp"
    >
        <div class="fill" :style="{ width: progress * 100 + '%' }" />
      </div>
    </div>
  </Transition>
</template>

<style scoped>
/* 和歌词页同一个模式：同一个窗口里的一层整页浮层，盖住主界面。
 * 窗口本身是透明的，圆角要自己画，不能指望 #app 裁剪 position: fixed。 */
.mini {
  position: fixed;
  inset: 0;
  z-index: 60;
  border-radius: var(--win-radius);
  display: grid;
  grid-template-columns: 64px minmax(0, 1fr) auto;
  align-items: center;
  gap: 12px;
  padding: 0 12px 12px 14px;
  overflow: hidden;
  background: var(--bg);
  color: var(--text);
  user-select: none;
}

.cover-btn {
  position: relative;
  width: 64px;
  height: 64px;
  border-radius: var(--r-md);
  overflow: hidden;
  background: var(--surface);
  flex: none;
}

.cover {
  display: block;
  width: 100%;
  height: 100%;
  object-fit: cover;
}

.cover-hint {
  position: absolute;
  inset: 0;
  display: flex;
  align-items: center;
  justify-content: center;
  color: #fff;
  background: rgba(0, 0, 0, 0.42);
  opacity: 0;
  transition: opacity 0.15s ease;
}

.cover-btn:hover .cover-hint,
.cover-btn:focus-visible .cover-hint {
  opacity: 1;
}

.meta {
  min-width: 0;
  align-self: center;
}

.title {
  font-size: 13px;
  line-height: 1.35;
  font-weight: 500;
  white-space: nowrap;
  overflow: hidden;
  text-overflow: ellipsis;
}

.sub {
  margin-top: 1px;
  font-size: 11px;
  line-height: 1.35;
  color: var(--muted);
  white-space: nowrap;
  overflow: hidden;
  text-overflow: ellipsis;
}

.times {
  margin-top: 1px;
  font-size: 10px;
  line-height: 1.2;
  color: var(--faint);
  font-variant-numeric: tabular-nums;
}

.controls {
  display: flex;
  align-items: center;
  gap: 2px;
  flex: none;
}

.icon-btn {
  display: flex;
  align-items: center;
  justify-content: center;
  width: 26px;
  height: 26px;
  border-radius: var(--r-sm);
  color: var(--muted);
}

.icon-btn:hover {
  color: var(--text);
  background: var(--surface);
}

.icon-btn:disabled {
  opacity: 0.3;
  background: none;
}

.icon-btn.narrow {
  width: 22px;
  height: 22px;
  color: var(--faint);
}

.icon-btn.narrow:hover {
  color: var(--text);
}

.play {
  display: flex;
  align-items: center;
  justify-content: center;
  width: 32px;
  height: 32px;
  margin: 0 2px;
  border-radius: 50%;
  background: var(--accent);
  color: var(--bg);
  flex: none;
}

.play:disabled {
  opacity: 0.3;
}

.divider {
  width: 1px;
  height: 14px;
  margin: 0 3px;
  background: var(--line-strong);
}

/* 进度条贴窗口底边：3px 视觉，12px 命中区，免得迷你条上还要精确瞄准。 */
.progress {
  position: absolute;
  left: 0;
  right: 0;
  bottom: 0;
  height: 12px;
  cursor: pointer;
}

.progress::before {
  content: "";
  position: absolute;
  left: 0;
  right: 0;
  bottom: 0;
  height: 3px;
  background: var(--line-strong);
  transition: height 0.12s ease;
}

.fill {
  position: absolute;
  left: 0;
  bottom: 0;
  height: 3px;
  background: var(--accent);
  transition: height 0.12s ease;
}

.progress:hover::before,
.progress:hover .fill {
  height: 5px;
}

.mini-sheet-enter-active,
.mini-sheet-leave-active {
  transition:
    opacity 0.16s ease,
    transform 0.16s ease;
}

.mini-sheet-enter-from,
.mini-sheet-leave-to {
  opacity: 0;
  transform: translateY(7px);
}
</style>
