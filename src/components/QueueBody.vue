<script setup lang="ts">
import Icon from "./Icon.vue";
import { artistText, formatDuration } from "../api";
import { usePlayer } from "../stores/usePlayer";

const player = usePlayer();
const { state } = player;

/** 点非当前曲目切换，点当前曲目暂停/继续。 */
function onPlayClick(index: number) {
  if (index === state.cursor) void player.toggle();
  else player.selectAt(index);
}

const isCurrent = (index: number) => index === state.cursor;
const isLoading = (index: number) => index === state.cursor && state.buffering;
const isPlaying = (index: number) => index === state.cursor && state.playing;
</script>

<template>
  <div
    v-if="!state.queue.length"
    class="px-5 py-8 text-center text-sm leading-[1.7] text-faint"
  >
    队列是空的。在列表里点一首歌就会把它所在的整张列表放进来。
  </div>

  <template v-else>
    <div class="flex items-center justify-between px-5 pt-1.5 pb-2">
      <span class="text-xs text-faint">{{ state.queue.length }} 首</span>
      <button class="text-xs text-faint hover:text-danger" @click="player.clearQueue()">清空</button>
    </div>
    <div class="flex-1 overflow-y-auto px-3 pb-6">
      <div
        v-for="(track, index) in state.queue"
        :key="`${track.id}-${index}`"
        class="group flex cursor-pointer items-center gap-2 rounded-sm px-2 py-1.5"
        :class="isCurrent(index) ? 'bg-row-active' : 'hover:bg-panel'"
        @click="onPlayClick(index)"
      >
        <button
          class="relative flex h-[18px] w-[18px] flex-none items-center justify-center p-0"
          :class="isCurrent(index) ? 'text-accent' : 'text-muted'"
          :title="
            isCurrent(index)
              ? state.buffering
                ? '正在加载…'
                : state.playing
                  ? '暂停'
                  : '继续播放'
              : '播放'
          "
          @click.stop="onPlayClick(index)"
        >
          <span v-if="isLoading(index)" class="play-loading h-[11px]"><i /><i /><i /></span>
          <span
            v-else-if="isPlaying(index)"
            class="flex h-[11px] items-end justify-center gap-0.5 group-hover:opacity-0"
          >
            <i class="eq-bar h-full bg-accent" />
            <i class="eq-bar h-[65%] bg-accent" style="animation-delay: -0.55s" />
            <i class="eq-bar h-[82%] bg-accent" style="animation-delay: -0.28s" />
          </span>
          <template v-if="!isLoading(index)">
            <span
              class="absolute inset-0 flex items-center justify-center"
              :class="
                isPlaying(index)
                  ? 'opacity-0'
                  : isCurrent(index)
                    ? 'opacity-100'
                    : 'opacity-0 group-hover:opacity-100'
              "
            >
              <Icon name="play" :size="12" />
            </span>
            <span
              v-if="isPlaying(index)"
              class="absolute inset-0 flex items-center justify-center opacity-0 group-hover:opacity-100"
            >
              <Icon name="pause" :size="12" />
            </span>
          </template>
        </button>
        <span class="flex min-w-0 flex-1 flex-col">
          <span class="text-sm ellipsis" :class="isCurrent(index) ? 'font-semibold text-accent' : ''">
            {{ track.title }}
          </span>
          <span class="text-xs ellipsis" :class="isCurrent(index) ? 'text-muted' : 'text-faint'">
            {{ artistText(track) || "未知艺人" }}
          </span>
        </span>
        <span class="text-xs tabular-nums text-faint">{{ formatDuration(track.durationSeconds) }}</span>
        <button
          class="track-del"
          title="从队列移除"
          @click.stop="player.removeAt(index)"
        >
          <Icon name="close" :size="13" />
        </button>
      </div>
    </div>
  </template>
</template>
