<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, ref } from "vue";
import { useRouter } from "vue-router";
import Icon from "./Icon.vue";
import { api, errorText, maskDuration, type Artist } from "../api";
import { useDesktopLyrics } from "../stores/useDesktopLyrics";
import { useLibrary } from "../stores/useLibrary";
import { useMini } from "../stores/useMini";
import { PLAY_MODE_META, usePlayer } from "../stores/usePlayer";
import { useToast } from "../stores/useToast";

const player = usePlayer();
const { state, current, progress } = player;
const library = useLibrary();
const toast = useToast();
const mini = useMini();
const { open: desktopLyricsOpen, toggle: toggleDesktopLyrics } = useDesktopLyrics();
const router = useRouter();

/** 播放栏里的歌手名就是歌手页入口；没有 id 的旧数据只显示不跳转。 */
function openArtist(artist: Artist) {
  if (!artist.id) return;
  void router.push({ name: "artist", params: { id: artist.id } });
}

function openMini() {
  void mini.enter();
}

function toggleLyrics() {
  if (!current.value) return;
  player.toggleLyrics();
}

const bar = ref<HTMLDivElement | null>(null);
const dragging = ref(false);

const modeIcon = computed(() => PLAY_MODE_META[state.mode].icon);
const modeLabel = computed(() => PLAY_MODE_META[state.mode].label);

/** 收藏状态跟列表共用同一份会话内覆盖，心形和列表不会各说各话。 */
const favorite = computed(() => (current.value ? library.isFavorite(current.value) : false));
const favoriteBusy = ref(false);

async function toggleFavorite() {
  const track = current.value;
  if (!track || favoriteBusy.value) return;
  favoriteBusy.value = true;
  try {
    // 先查真实状态再取反，不盲切布尔值。
    const exists = await api.favoriteExist(track.id);
    await api.setFavorite(track.id, !exists);
    library.setFavorite(track.id, !exists);
    toast.info(exists ? "已取消收藏" : "已收藏");
  } catch (error) {
    toast.error(`操作失败：${errorText(error)}`);
  } finally {
    favoriteBusy.value = false;
  }
}

/** 音量只留图标，点开小面板再调；点面板外或窗口失焦即收起。 */
const volumeOpen = ref(false);
const volumeBox = ref<HTMLElement | null>(null);
function onDocPointerDown(event: PointerEvent) {
  if (volumeOpen.value && !volumeBox.value?.contains(event.target as Node)) volumeOpen.value = false;
}
function onWindowBlur() {
  volumeOpen.value = false;
}
onMounted(() => {
  window.addEventListener("pointerdown", onDocPointerDown, true);
  window.addEventListener("blur", onWindowBlur);
});
onBeforeUnmount(() => {
  window.removeEventListener("pointerdown", onDocPointerDown, true);
  window.removeEventListener("blur", onWindowBlur);
});

function ratioFromEvent(event: PointerEvent): number {
  const element = bar.value;
  if (!element) return 0;
  const rect = element.getBoundingClientRect();
  return Math.min(Math.max((event.clientX - rect.left) / rect.width, 0), 1);
}

function onPointerDown(event: PointerEvent) {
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
  const value = Number((event.target as HTMLInputElement).value) / 100;
  player.setVolume(value);
  // 拖动滑块到非零时同步记录，静音后恢复用它，不会跳回旧音量。
  if (value > 0) lastVolume.value = value;
}

/** 静音记住上一次音量，再点按原音量恢复。 */
const lastVolume = ref(state.volume || 0.8);
function toggleMute() {
  if (state.volume > 0) {
    lastVolume.value = state.volume;
    player.setVolume(0);
  } else {
    player.setVolume(lastVolume.value || 0.8);
  }
}

const volumePercent = computed(() => Math.round(state.volume * 100));
</script>

<template>
  <footer
    class="grid h-[var(--player-h)] w-full flex-none grid-cols-[200px_minmax(0,1fr)_200px] items-center gap-4 bg-transparent px-4.5"
  >
    <!-- 左：封面 + 曲目信息，封面仍是歌词入口 -->
    <div class="flex min-w-0 items-center gap-2.5">
      <button
        class="group/cover relative h-[38px] w-[38px] flex-none overflow-hidden rounded-sm disabled:cursor-default"
        :disabled="!current"
        :title="state.lyricsOpen ? '收起歌词' : '展开歌词'"
        aria-label="展开歌词"
        @click="toggleLyrics"
      >
        <img
          v-if="current?.coverUrl"
          class="block h-full w-full rounded-sm bg-surface object-cover transition-transform duration-150"
          :class="current ? 'group-hover/cover:scale-[1.09]' : ''"
          :src="current.coverUrl"
          alt=""
        />
        <span
          v-else
          class="block h-full w-full rounded-sm bg-surface object-cover transition-transform duration-150"
          :class="current ? 'group-hover/cover:scale-[1.09]' : ''"
        />
        <span
          class="pointer-events-none absolute inset-0 flex items-center justify-center bg-veil text-on-media opacity-0 transition-opacity duration-150 group-focus-visible/cover:opacity-100"
          :class="current ? 'group-hover/cover:opacity-100' : ''"
        >
          <Icon name="lyrics" :size="16" />
        </span>
      </button>
      <span class="flex min-w-0 flex-1 flex-col">
        <span class="text-sm ellipsis">{{ current?.title ?? "未在播放" }}</span>
        <span class="text-xs text-faint ellipsis">
          <template v-if="current && current.artists.length">
            <template v-for="(artist, at) in current.artists" :key="artist.id ?? at">
              <span v-if="at" class="text-faint"> / </span>
              <span
                v-if="artist.id"
                class="cursor-pointer transition-colors hover:text-ink hover:underline"
                :title="`进入歌手页：${artist.name}`"
                @click="openArtist(artist)"
              >{{ artist.name }}</span>
              <span v-else>{{ artist.name }}</span>
            </template>
          </template>
          <template v-else-if="current">未知艺人</template>
        </span>
      </span>
    </div>

    <!-- 中：第一行控制按钮，第二行播放进度 -->
    <div class="flex min-w-0 flex-col items-center justify-center gap-1.5">
      <div class="flex flex-none items-center gap-2.5">
        <button class="player-icon-btn text-muted" :title="modeLabel" @click="player.cycleMode()">
          <Icon :name="modeIcon" :size="16" />
        </button>
        <button class="player-icon-btn text-muted" title="上一首" :disabled="!current" @click="player.previous()">
          <Icon name="prev" :size="18" />
        </button>
        <button
          class="flex h-8 w-8 flex-none items-center justify-center rounded-full bg-accent text-panel disabled:opacity-30"
          :disabled="!current"
          :title="state.buffering ? '正在加载…' : '播放 / 暂停'"
          @click="player.toggle()"
        >
          <span v-if="state.buffering" class="play-loading" aria-hidden="true"><i /><i /><i /></span>
          <Icon v-else :name="state.playing ? 'pause' : 'play'" :size="17" />
        </button>
        <button class="player-icon-btn text-muted" title="下一首" :disabled="!current" @click="player.next()">
          <Icon name="next" :size="18" />
        </button>
        <div ref="volumeBox" class="relative flex">
          <button
            class="player-icon-btn"
            :class="volumeOpen ? 'text-ink' : 'text-muted'"
            :title="volumeOpen ? '收起音量' : '音量'"
            @click="volumeOpen = !volumeOpen"
          >
            <Icon :name="state.volume > 0 ? 'volume' : 'mute'" :size="16" />
          </button>
          <div
            v-if="volumeOpen"
            class="absolute bottom-[calc(100%+10px)] left-1/2 z-30 flex -translate-x-1/2 items-center gap-2 whitespace-nowrap rounded-md bg-panel px-2.5 py-2 text-muted shadow-pop"
          >
            <button
              class="flex h-5 w-5 items-center justify-center rounded-sm text-muted hover:bg-surface hover:text-ink"
              :title="state.volume > 0 ? '静音' : '取消静音'"
              @click="toggleMute"
            >
              <Icon :name="state.volume > 0 ? 'volume' : 'mute'" :size="14" />
            </button>
            <input
              class="slider h-[3px] w-[84px] cursor-pointer appearance-none rounded-pill bg-line"
              type="range"
              min="0"
              max="100"
              :value="volumePercent"
              aria-label="音量"
              @input="onVolume"
            />
            <span class="w-[30px] text-right text-xs tabular-nums text-faint">{{ volumePercent }}%</span>
          </div>
        </div>
      </div>

      <div class="flex w-full min-w-[120px] max-w-[380px] items-center gap-2.5">
        <span class="w-[34px] flex-none text-center text-xs tabular-nums text-faint">
          {{ maskDuration(state.position * 1000) }}
        </span>
        <div
          ref="bar"
          class="group/track relative flex h-4 flex-1 cursor-pointer items-center"
          @pointerdown="onPointerDown"
          @pointermove="onPointerMove"
          @pointerup="onPointerUp"
          @pointercancel="onPointerUp"
        >
          <div class="absolute left-0 right-0 h-[3px] rounded-pill bg-line" />
          <div
            class="absolute left-0 h-[3px] rounded-pill bg-accent"
            :style="{ width: progress * 100 + '%' }"
          />
          <div
            class="absolute -ml-1 h-2 w-2 rounded-full bg-accent opacity-0 group-hover/track:opacity-100"
            :style="{ left: progress * 100 + '%' }"
          />
        </div>
        <span class="w-[34px] flex-none text-center text-xs tabular-nums text-faint">
          {{ maskDuration(state.duration * 1000) }}
        </span>
      </div>
    </div>

    <!-- 右：收藏 + 音质 + 播放列表 -->
    <div class="flex items-center justify-end gap-2">
      <button
        class="player-icon-btn"
        :class="favorite ? 'text-accent' : 'text-muted'"
        :disabled="!current || favoriteBusy"
        :title="favorite ? '取消收藏' : '收藏'"
        @click="toggleFavorite"
      >
        <Icon :name="favorite ? 'heart-filled' : 'heart'" :size="16" />
      </button>
      <button
        class="rounded-sm bg-surface px-2 py-0.5 text-xs leading-[1.4] text-muted hover:text-ink"
        :title="state.quality === 'lossless' ? '无损' : '标准'"
        @click="player.setQuality(state.quality === 'lossless' ? 'standard' : 'lossless')"
      >
        {{ state.quality === "lossless" ? "无损" : "标准" }}
      </button>
      <button
        class="player-icon-btn"
        :class="desktopLyricsOpen ? 'text-accent' : 'text-muted'"
        :disabled="!current"
        :title="desktopLyricsOpen ? '关闭桌面歌词' : '桌面歌词'"
        @click="toggleDesktopLyrics"
      >
        <Icon name="desktop-lyrics" :size="16" />
      </button>
      <button class="player-icon-btn text-muted" title="迷你播放器" @click="openMini">
        <Icon name="pip" :size="16" />
      </button>
      <button
        class="player-icon-btn"
        :class="state.queueOpen ? 'text-ink' : 'text-muted'"
        data-queue-toggle
        title="播放队列"
        @click="player.toggleQueue()"
      >
        <Icon name="list" :size="16" />
      </button>
    </div>
  </footer>
</template>

<style scoped>
/* 音量滑块的 thumb 必须手写：WKWebView 对 range 的伪元素不认工具类。 */
.slider::-webkit-slider-thumb {
  appearance: none;
  width: 9px;
  height: 9px;
  border-radius: 50%;
  background: var(--text);
}
</style>
