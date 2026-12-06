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
  <div class="flex-none">
    <div class="flex items-center gap-3.5">
      <span class="w-[38px] flex-none text-center text-xs tabular-nums tracking-[0.02em] text-muted">
        {{ maskDuration(state.position * 1000) }}
      </span>
      <div
        ref="seekBar"
        class="group relative flex h-[18px] flex-1 cursor-pointer touch-none items-center"
        @pointerdown="onPointerDown"
        @pointermove="onPointerMove"
        @pointerup="onPointerUp"
        @pointercancel="onPointerUp"
      >
        <div class="absolute left-0 right-0 h-0.5 rounded-pill bg-line" />
        <div
          class="absolute left-0 h-0.5 rounded-pill bg-[var(--lyrics-accent,var(--accent))] transition-[background-color] duration-500"
          :style="{ width: progress * 100 + '%' }"
        />
        <div
          class="absolute -ml-[4.5px] h-[9px] w-[9px] rounded-full bg-[var(--lyrics-accent,var(--accent))] transition-[opacity,background-color] duration-150"
          :class="dragging ? 'opacity-100' : 'opacity-0 group-hover:opacity-100'"
          :style="{ left: progress * 100 + '%' }"
        />
      </div>
      <span class="w-[38px] flex-none text-center text-xs tabular-nums tracking-[0.02em] text-muted">
        {{ maskDuration(state.duration * 1000) }}
      </span>
    </div>

    <div class="mt-1.5 flex items-center justify-center gap-5.5">
      <button
        class="flex h-7 w-7 items-center justify-center rounded-sm text-muted hover:text-ink focus-visible:outline focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-[var(--lyrics-accent,var(--accent))]"
        :title="modeLabel"
        @click="player.cycleMode()"
      >
        <Icon :name="modeIcon" :size="17" />
      </button>

      <button
        class="flex h-[34px] w-[34px] items-center justify-center rounded-full text-muted enabled:hover:bg-surface enabled:hover:text-ink focus-visible:outline focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-[var(--lyrics-accent,var(--accent))]"
        title="上一首"
        :disabled="!current"
        @click="player.previous()"
      >
        <Icon name="prev" :size="22" />
      </button>
      <button
        class="flex h-[46px] w-[46px] items-center justify-center rounded-full bg-[var(--lyrics-accent,var(--accent))] text-[var(--lyrics-accent-ink,var(--bg))] shadow-[0_10px_28px_color-mix(in_srgb,var(--lyrics-accent,var(--accent))_30%,transparent)] transition-[background-color,color,box-shadow] duration-500 disabled:opacity-40 focus-visible:outline focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-[var(--lyrics-accent,var(--accent))]"
        :class="state.buffering ? 'pl-0' : 'pl-0.5'"
        :disabled="!current"
        :title="state.buffering ? '正在加载…' : '播放 / 暂停'"
        @click="player.toggle()"
      >
        <span v-if="state.buffering" class="play-loading lg" aria-hidden="true"><i /><i /><i /></span>
        <Icon v-else :name="state.playing ? 'pause' : 'play'" :size="24" />
      </button>
      <button
        class="flex h-[34px] w-[34px] items-center justify-center rounded-full text-muted enabled:hover:bg-surface enabled:hover:text-ink focus-visible:outline focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-[var(--lyrics-accent,var(--accent))]"
        title="下一首"
        :disabled="!current"
        @click="player.next()"
      >
        <Icon name="next" :size="22" />
      </button>

      <div class="ml-1.5 flex items-center gap-2 text-muted">
        <Icon name="volume" :size="16" />
        <input
          class="volume h-[3px] w-[76px] cursor-pointer appearance-none rounded-pill bg-line"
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
/* 和播放栏同一套自定义滑块：Mac 的 WKWebView 会按系统原生样式渲染 range
 * （accent-color 管不到轨道），只有 appearance:none + 自定义 thumb 才跨端一致。
 * 除伪元素外都已走工具类。 */
.volume::-webkit-slider-thumb {
  appearance: none;
  width: 9px;
  height: 9px;
  border-radius: 50%;
  background: var(--text);
}
</style>
