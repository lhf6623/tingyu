<script setup lang="ts">
import { onBeforeUnmount, onMounted, ref } from "vue";
import Icon from "./Icon.vue";
import { api, artistText, errorText, type Track } from "../api";
import { useLibrary } from "../stores/useLibrary";
import { usePlayer } from "../stores/usePlayer";
import { useToast } from "../stores/useToast";
import ScrollArea from "./ScrollArea.vue";

const player = usePlayer();
const { state } = player;
const library = useLibrary();
const toast = useToast();

const pane = ref<HTMLElement | null>(null);
const pending = ref(new Set<string>());

/** 点非当前曲目切换，点当前曲目暂停/继续。 */
function onPlayClick(index: number) {
  if (index === state.cursor) void player.toggle();
  else player.selectAt(index);
}

async function toggleFavorite(trackId: string) {
  if (pending.value.has(trackId)) return;
  pending.value = new Set(pending.value).add(trackId);
  try {
    // 先查真实状态再取反，不盲切布尔值。
    const exists = await api.favoriteExist(trackId);
    await api.setFavorite(trackId, !exists);
    library.setFavorite(trackId, !exists);
    toast.info(exists ? "已取消收藏" : "已收藏");
  } catch (error) {
    toast.error(`操作失败：${errorText(error)}`);
  } finally {
    const next = new Set(pending.value);
    next.delete(trackId);
    pending.value = next;
  }
}

/** 点面板外、点播放栏那个列表按钮、或窗口失焦都收起。
 *  列表按钮交给它自己的 click 去 toggle，这里不抢先关，避免开了又关。 */
function onDocPointerDown(event: PointerEvent) {
  const target = event.target as Node;
  if (pane.value?.contains(target)) return;
  if ((target as Element).closest?.("[data-queue-toggle]")) return;
  if (state.queueOpen) player.toggleQueue();
}
function onWindowBlur() {
  if (state.queueOpen) player.toggleQueue();
}
onMounted(() => {
  window.addEventListener("pointerdown", onDocPointerDown, true);
  window.addEventListener("blur", onWindowBlur);
});
onBeforeUnmount(() => {
  window.removeEventListener("pointerdown", onDocPointerDown, true);
  window.removeEventListener("blur", onWindowBlur);
});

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

/** 非当前曲目 hover 才出播放；当前曲目暂停时播放键常驻。 */
function playClass(index: number): string {
  if (isCurrent(index)) return state.playing ? "opacity-0" : "opacity-100";
  return "opacity-0 group-hover:opacity-100";
}

/** 只有播放键和均衡器都让位时，hover 才换成暂停。 */
function pauseClass(index: number): string {
  return isPlaying(index) ? "opacity-0 group-hover:opacity-100" : "opacity-0";
}

function favClass(track: Track): string {
  const favorite = library.isFavorite(track);
  const color = favorite ? "text-accent" : "text-muted";
  // 队列里的心形默认都藏着，hover 整行才露；已收藏只换颜色。
  if (pending.value.has(track.id)) {
    return `${color} opacity-0 group-hover:opacity-50 hover:bg-surface${favorite ? "" : " hover:text-ink"}`;
  }
  return `${color} opacity-0 group-hover:opacity-100 hover:bg-surface${favorite ? "" : " hover:text-ink"}`;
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
            <img
              v-if="track.coverUrl"
              class="track-cover"
              :src="track.coverUrl"
              alt=""
              loading="lazy"
            />
            <span
              v-else
              class="track-cover-placeholder"
            >
              <Icon name="note" :size="15" />
            </span>
            <span
              v-if="isPlaying(index)"
              class="absolute inset-0 z-[1] flex items-end justify-center gap-0.5 bg-veil pb-2 group-hover:opacity-0"
            >
              <i class="eq-bar h-full bg-on-media" />
              <i class="eq-bar h-[65%] bg-on-media" style="animation-delay: -0.55s" />
              <i class="eq-bar h-[82%] bg-on-media" style="animation-delay: -0.28s" />
            </span>
            <span
              class="absolute inset-0 z-[2] flex items-center justify-center bg-veil text-on-media"
              :class="playClass(index)"
            >
              <Icon name="play" :size="16" />
            </span>
            <span
              v-if="isPlaying(index)"
              class="absolute inset-0 z-[2] flex items-center justify-center bg-veil text-on-media"
              :class="pauseClass(index)"
            >
              <Icon name="pause" :size="16" />
            </span>
          </button>
          <span class="track-meta">
            <span class="text-sm ellipsis" :class="titleClass(index)">{{ track.title }}</span>
            <span class="text-xs ellipsis" :class="subClass(index)">
              {{ artistText(track) || "未知艺人" }}
            </span>
          </span>
          <button
            class="flex h-5 w-5 flex-none items-center justify-center rounded-sm"
            :class="favClass(track)"
            title="收藏 / 取消收藏"
            @click="toggleFavorite(track.id)"
          >
            <Icon :name="library.isFavorite(track) ? 'heart-filled' : 'heart'" :size="15" />
          </button>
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
