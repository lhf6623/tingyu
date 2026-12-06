<script setup lang="ts">
import { ref } from "vue";
import FavoriteButton from "./FavoriteButton.vue";
import Icon from "./Icon.vue";
import TrackCover from "./TrackCover.vue";
import { artistText } from "../api";
import { useDismiss } from "../composables/useDismiss";
import { usePlayer } from "../stores/usePlayer";
import ScrollArea from "./ScrollArea.vue";

const player = usePlayer();
const { state } = player;

const pane = ref<HTMLElement | null>(null);

/** 点非当前曲目切换，点当前曲目暂停/继续。 */
function onPlayClick(index: number) {
  if (index === state.cursor) void player.toggle();
  else player.selectAt(index);
}

/** 点面板外、点播放栏那个列表按钮、或窗口失焦都收起。
 *  列表按钮交给它自己的 click 去 toggle，这里不抢先关，避免开了又关。 */
useDismiss(
  pane,
  () => {
    if (state.queueOpen) player.toggleQueue();
  },
  { ignore: "[data-queue-toggle]", onBlur: true },
);

const isCurrent = (index: number) => index === state.cursor;
const isPlaying = (index: number) => index === state.cursor && state.playing;

function rowClass(index: number): string {
  return isCurrent(index) ? "bg-row-active" : "hover:bg-surface";
}

function titleClass(index: number): string {
  return isCurrent(index) ? "font-semibold text-accent" : "";
}

function subClass(index: number): string {
  return isCurrent(index) ? "text-muted" : "text-faint";
}
</script>

<template>
  <div
    ref="pane"
    class="absolute top-[var(--titlebar-h)] bottom-[var(--player-h)] right-0 z-[25] flex w-[340px] max-w-[calc(100%-36px)] flex-col overflow-hidden rounded-l-lg bg-panel shadow-pop animate-[drawer-in_0.2s_ease]"
  >
    <header class="flex flex-none items-center gap-2 px-4 pt-3.5 pb-2">
      <span class="text-sm font-medium text-muted">
        播放列表<span class="ml-1 text-xs font-normal tabular-nums opacity-70">{{ state.queue.length }}</span>
      </span>
      <div class="flex-1" />
      <button
        v-if="state.queue.length"
        class="text-xs text-faint hover:text-danger"
        @click="player.clearQueue()"
      >
        清空
      </button>
      <button class="flex text-faint hover:text-ink" title="收起" @click="player.toggleQueue()">
        <Icon name="close" :size="15" />
      </button>
    </header>

    <ScrollArea class="sa-grow">
      <div class="flex-1 overflow-y-auto px-3 pb-4">
        <div
          v-for="(track, index) in state.queue"
          :key="`${track.id}-${index}`"
          class="group track-row py-2 pl-2 pr-2.5"
          :class="rowClass(index)"
        >
          <button
            class="group/cover track-cover-btn h-8 w-8"
            :title="isCurrent(index) ? (state.playing ? '暂停' : '继续播放') : '播放'"
            @click="onPlayClick(index)"
          >
            <TrackCover
              :cover-url="track.coverUrl"
              :current="isCurrent(index)"
              :playing="isPlaying(index)"
            />
          </button>
          <span class="track-meta">
            <span class="text-sm ellipsis" :class="titleClass(index)">{{ track.title }}</span>
            <span class="text-xs ellipsis" :class="subClass(index)">
              {{ artistText(track) || "未知艺人" }}
            </span>
          </span>
          <FavoriteButton :track="track" variant="queue" :size="15" />
          <button
            class="track-del"
            title="从队列移除"
            @click="player.removeAt(index)"
          >
            <Icon name="close" :size="13" />
          </button>
        </div>
      </div>
    </ScrollArea>
  </div>
</template>
