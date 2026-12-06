<script setup lang="ts">
import { computed, ref } from "vue";
import Icon from "./Icon.vue";
import { maskDuration } from "../api";
import { PLAY_MODE_META, usePlayer } from "../stores/usePlayer";

/**
 * 歌词页自己的播放控制。
 *
 * 不复用底部播放栏：那一套是给「一边浏览一边听」设计的，控件小、信息密；
 * 歌词页整屏只有一首歌，只留进度、上一首/播放/下一首、模式和音量，
 * 全部收在居中的一条线上，左右不散。
 */
const player = usePlayer();
const { state, current, progress } = player;

const seekBar = ref<HTMLDivElement | null>(null);
const dragging = ref(false);

const modeIcon = computed(() => PLAY_MODE_META[state.mode].icon);
const modeLabel = computed(() => PLAY_MODE_META[state.mode].label);

function ratioFromEvent(event: PointerEvent): number {
  const element = seekBar.value;
  if (!element) return 0;
  const rect = element.getBoundingClientRect();
  return Math.min(Math.max((event.clientX - rect.left) / rect.width, 0), 1);
}

function onPointerDown(event: PointerEvent) {
  if (!current.value) return;
  dragging.value = true;
  (event.target as HTMLElement).setPointerCapture?.(event.pointerId);
  player.seek(ratioFromEvent(event));
}

function onPointerMove(event: PointerEvent) {
  if (!dragging.value) return;
  player.seek(ratioFromEvent(event));
}

function onPointerUp(event: PointerEvent) {
  if (!dragging.value) return;
  dragging.value = false;
  player.seek(ratioFromEvent(event));
}

function onVolume(event: Event) {
  player.setVolume(Number((event.target as HTMLInputElement).value) / 100);
}
</script>

<template>
  <div class="transport">
    <div class="seek-row">
      <span class="time">{{ maskDuration(state.position * 1000) }}</span>
      <div
        ref="seekBar"
        class="seek"
        :class="{ dragging }"
        @pointerdown="onPointerDown"
        @pointermove="onPointerMove"
        @pointerup="onPointerUp"
        @pointercancel="onPointerUp"
      >
        <div class="rail" />
        <div class="fill" :style="{ width: progress * 100 + '%' }" />
        <div class="knob" :style="{ left: progress * 100 + '%' }" />
      </div>
      <span class="time">{{ maskDuration(state.duration * 1000) }}</span>
    </div>

    <div class="keys">
      <button class="ghost" :title="modeLabel" @click="player.cycleMode()">
        <Icon :name="modeIcon" :size="17" />
      </button>

      <button class="step" title="上一首" :disabled="!current" @click="player.previous()">
        <Icon name="prev" :size="22" />
      </button>
      <button
        class="play"
        :class="{ busy: state.buffering }"
        :disabled="!current"
        :title="state.buffering ? '正在加载…' : '播放 / 暂停'"
        @click="player.toggle()"
      >
        <span v-if="state.buffering" class="play-loading lg" aria-hidden="true"><i /><i /><i /></span>
        <Icon v-else :name="state.playing ? 'pause' : 'play'" :size="24" />
      </button>
      <button class="step" title="下一首" :disabled="!current" @click="player.next()">
        <Icon name="next" :size="22" />
      </button>

      <div class="vol">
        <Icon name="volume" :size="16" />
        <input
          class="volume"
          type="range"
          min="0"
          max="100"
          :value="Math.round(state.volume * 100)"
          aria-label="音量"
          @input="onVolume"
        />
      </div>
    </div>
  </div>
</template>

<style scoped>
.transport {
  flex: none;
}

.seek-row {
  display: flex;
  align-items: center;
  gap: 14px;
}

.time {
  flex: none;
  width: 38px;
  font-size: var(--fs-xs);
  color: var(--muted);
  font-variant-numeric: tabular-nums;
  text-align: center;
  letter-spacing: 0.02em;
}

.seek {
  position: relative;
  flex: 1;
  height: 18px;
  display: flex;
  align-items: center;
  cursor: pointer;
  touch-action: none;
}

.rail,
.fill {
  position: absolute;
  left: 0;
  height: 2px;
  border-radius: var(--r-pill);
}

.rail {
  right: 0;
  background: var(--line-strong);
}

.fill {
  background: var(--lyrics-accent, var(--accent));
  transition: background-color 0.4s ease;
}

.knob {
  position: absolute;
  width: 9px;
  height: 9px;
  margin-left: -4.5px;
  border-radius: 50%;
  background: var(--lyrics-accent, var(--accent));
  opacity: 0;
  transition:
    opacity 0.12s ease,
    background-color 0.4s ease;
}

.seek:hover .knob,
.seek.dragging .knob {
  opacity: 1;
}

/* 一条居中的控制带：模式 — 上一首 — 播放 — 下一首 — 音量，不往两边扯。 */
.keys {
  display: flex;
  align-items: center;
  justify-content: center;
  gap: 22px;
  margin-top: 6px;
}

.step {
  display: flex;
  align-items: center;
  justify-content: center;
  width: 34px;
  height: 34px;
  border-radius: 50%;
  color: var(--muted);
}

.step:hover:not(:disabled) {
  color: var(--text);
  background: var(--surface);
}

.play {
  display: flex;
  align-items: center;
  justify-content: center;
  width: 46px;
  height: 46px;
  border-radius: 50%;
  color: var(--lyrics-accent-ink, var(--bg));
  background: var(--lyrics-accent, var(--accent));
  padding-left: 2px;
  box-shadow: 0 10px 28px color-mix(in srgb, var(--lyrics-accent, var(--accent)) 30%, transparent);
  transition:
    background-color 0.4s ease,
    color 0.4s ease,
    box-shadow 0.4s ease;
}

.play:disabled {
  opacity: 0.4;
}

/* 转圈居中：播放三角才有那 2px 的视觉补偿。 */
.play.busy {
  padding-left: 0;
}

.play:focus-visible,
.step:focus-visible,
.ghost:focus-visible {
  outline: 2px solid var(--lyrics-accent, var(--accent));
  outline-offset: 2px;
}

.ghost {
  display: flex;
  align-items: center;
  justify-content: center;
  width: 28px;
  height: 28px;
  border-radius: var(--r-sm);
  color: var(--muted);
}

.ghost:hover {
  color: var(--text);
}

.vol {
  display: flex;
  align-items: center;
  gap: 8px;
  margin-left: 6px;
  color: var(--muted);
}

/* 和播放栏同一套自定义滑块：Mac 的 WKWebView 会按系统原生样式渲染 range
 * （accent-color 管不到轨道），只有 appearance:none + 自定义 thumb 才跨端一致。 */
.volume {
  width: 76px;
  height: 3px;
  appearance: none;
  background: var(--line-strong);
  border-radius: var(--r-pill);
  cursor: pointer;
}

.volume::-webkit-slider-thumb {
  appearance: none;
  width: 9px;
  height: 9px;
  border-radius: 50%;
  background: var(--text);
}
</style>
