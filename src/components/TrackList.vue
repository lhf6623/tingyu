<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, ref } from "vue";
import { useRouter } from "vue-router";
import Icon from "./Icon.vue";
import { api, errorText, formatDuration, type Artist, type Track } from "../api";
import { useLibrary } from "../stores/useLibrary";
import { usePlayer } from "../stores/usePlayer";
import { useToast } from "../stores/useToast";

const props = withDefaults(
  defineProps<{
    tracks: Track[];
    currentId?: string;
    showAlbum?: boolean;
    showDuration?: boolean;
    dense?: boolean;
    emptyText?: string;
    loading?: boolean;
    /** 歌手页里艺人就是当前歌手，点自己没意义，关掉跳转。 */
    linkArtists?: boolean;
  }>(),
  {
    showAlbum: true,
    showDuration: true,
    dense: false,
    emptyText: "这里还没有歌曲",
    loading: false,
    linkArtists: true,
  },
);

const emit = defineEmits<{ play: [track: Track, index: number] }>();

/**
 * 行号只在开发时显示：用来核对列表实际条数（比如播放记录）。打包时
 * import.meta.env.DEV 为 false，这一列不会渲染。
 */
const showIndex = import.meta.env.DEV;

const toast = useToast();
const router = useRouter();
const player = usePlayer();
const { state } = player;
const library = useLibrary();
const pending = ref(new Set<string>());
const menu = ref<{ x: number; y: number; track: Track } | null>(null);

function openArtist(artist: Artist, event: MouseEvent) {
  event.stopPropagation();
  if (!props.linkArtists || !artist.id) return;
  void router.push({ name: "artist", params: { id: artist.id } });
}

/** 封面即播放键：当前曲目点一下暂停/继续，其它曲目用所在列表开始播放。 */
function coverAction(track: Track, index: number) {
  if (props.currentId === track.id) {
    void player.toggle();
    return;
  }
  emit("play", track, index);
}

/** 双击封面的第二下 click 不重复触发，避免播放两遍或暂停又恢复。 */
let lastCoverClick: { id: string; at: number } | null = null;
function onCoverClick(track: Track, index: number) {
  const now = Date.now();
  if (lastCoverClick?.id === track.id && now - lastCoverClick.at < 320) {
    lastCoverClick = null;
    return;
  }
  lastCoverClick = { id: track.id, at: now };
  coverAction(track, index);
}

async function toggleFavorite(track: Track) {
  if (pending.value.has(track.id)) return;
  pending.value = new Set(pending.value).add(track.id);
  try {
    // 先查真实状态再取反，不盲切布尔值。
    const exists = await api.favoriteExist(track.id);
    await api.setFavorite(track.id, !exists);
    library.setFavorite(track.id, !exists);
    toast.info(exists ? "已取消收藏" : "已收藏");
  } catch (error) {
    toast.error(`操作失败：${errorText(error)}`);
  } finally {
    const next = new Set(pending.value);
    next.delete(track.id);
    pending.value = next;
  }
}

function openMenu(track: Track, event: MouseEvent) {
  event.preventDefault();
  // 菜单贴着窗口右下角会溢出，先夹回可视区内。
  const x = Math.min(event.clientX, window.innerWidth - 132);
  const y = Math.min(event.clientY, window.innerHeight - 80);
  menu.value = { x, y, track };
}

function closeMenu() {
  menu.value = null;
}

/**
 * 右键那首歌是否已经在播放队列里。
 * 已在队列就不显示「加入队列」——点了也只会被去重逻辑静默忽略，摆在那儿是误导。
 */
const menuTrackInQueue = computed(() => {
  const step = menu.value;
  if (!step) return false;
  return state.queue.some((item) => item.id === step.track.id);
});

function queueNext() {
  if (!menu.value) return;
  player.playNext(menu.value.track);
  toast.info(`已插入到下一首：${menu.value.track.title}`);
  closeMenu();
}

function queueAppend() {
  if (!menu.value) return;
  // 菜单开着时队列也可能变（比如别的页面在播），按实际结果提示。
  const added = player.appendToQueue(menu.value.track);
  toast.info(added ? `已加入队列：${menu.value.track.title}` : "这首歌已经在队列里了");
  closeMenu();
}

function onKeydown(event: KeyboardEvent) {
  if (event.key === "Escape") closeMenu();
}

onMounted(() => {
  window.addEventListener("click", closeMenu);
  window.addEventListener("contextmenu", closeMenu, true);
  window.addEventListener("keydown", onKeydown);
  window.addEventListener("blur", closeMenu);
});

onBeforeUnmount(() => {
  window.removeEventListener("click", closeMenu);
  window.removeEventListener("contextmenu", closeMenu, true);
  window.removeEventListener("keydown", onKeydown);
  window.removeEventListener("blur", closeMenu);
});

const isCurrent = (track: Track) => props.currentId === track.id;
const isLoading = (track: Track) => player.isLoadingTrack(track.id);
const isPlaying = (track: Track) => isCurrent(track) && state.playing;

function rowClass(track: Track): string {
  return isCurrent(track) ? "bg-row-active" : "hover:bg-surface";
}

function titleClass(track: Track): string {
  return isCurrent(track) ? "font-semibold text-accent" : "";
}

function subClass(track: Track): string {
  return isCurrent(track) ? "text-muted" : "text-faint";
}

/** 播放中的封面留一层薄暗；hover 或当前曲目暂停时压满。 */
function veilClass(track: Track): string {
  if (isLoading(track)) return "opacity-100";
  if (isPlaying(track)) return "opacity-35 group-hover:opacity-100";
  if (isCurrent(track)) return "opacity-100";
  return "opacity-0 group-hover:opacity-100";
}

function playClass(track: Track): string {
  if (isCurrent(track)) return state.playing ? "opacity-0" : "opacity-100";
  return "opacity-0 group-hover:opacity-100";
}

function favClass(track: Track): string {
  const favorite = library.isFavorite(track);
  const color = favorite ? "text-accent" : "text-faint";
  // 已收藏常驻；未收藏只在 hover 整行时出现；请求中压暗，但 hover 仍恢复。
  if (pending.value.has(track.id)) return `${color} opacity-40 group-hover:opacity-100`;
  if (favorite) return `${color} opacity-100`;
  return `${color} opacity-0 group-hover:opacity-100`;
}
</script>

<template>
  <div v-if="loading" class="py-7 text-center text-sm text-faint">加载中…</div>
  <div v-else-if="!tracks.length" class="py-7 text-center text-sm text-faint">{{ emptyText }}</div>
  <div v-else class="flex flex-col">
    <div
      v-for="(track, index) in tracks"
      :key="`${track.id}-${index}`"
      class="group track-row pl-2 pr-3 text-left"
      :class="[dense ? 'py-1.5' : 'py-2', rowClass(track)]"
      @dblclick="coverAction(track, index)"
      @contextmenu="openMenu(track, $event)"
    >
      <span v-if="showIndex" class="w-[26px] flex-none select-none text-right text-xs tabular-nums text-faint">
        {{ index + 1 }}
      </span>
      <button
        class="group/cover track-cover-btn"
        :class="dense ? 'h-7 w-7' : 'h-8 w-8'"
        :title="
          isCurrent(track)
            ? isLoading(track)
              ? '正在加载…'
              : state.playing
                ? '暂停'
                : '继续播放'
            : '播放'
        "
        @click.stop="onCoverClick(track, index)"
        @dblclick.stop
      >
        <img
          v-if="track.coverUrl"
          class="track-cover bg-surface"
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
          class="pointer-events-none absolute inset-0 bg-veil transition-opacity duration-150"
          :class="veilClass(track)"
        />
        <span v-if="isLoading(track)" class="pointer-events-none absolute inset-0 flex items-center justify-center text-on-media">
          <span class="play-loading h-3"><i /><i /><i /></span>
        </span>
        <span
          v-else-if="isPlaying(track)"
          class="absolute inset-0 flex items-end justify-center gap-0.5 pb-2 group-hover:opacity-0"
        >
          <i class="eq-bar h-3 bg-on-media" />
          <i class="eq-bar h-2 bg-on-media" style="animation-delay: -0.55s" />
          <i class="eq-bar h-[10px] bg-on-media" style="animation-delay: -0.28s" />
        </span>
        <template v-if="!isLoading(track)">
          <span
            class="pointer-events-none absolute inset-0 flex items-center justify-center text-on-media"
            :class="playClass(track)"
          >
            <Icon name="play" :size="16" />
          </span>
          <span
            v-if="isPlaying(track)"
            class="pointer-events-none absolute inset-0 flex items-center justify-center text-on-media opacity-0 group-hover:opacity-100"
          >
            <Icon name="pause" :size="16" />
          </span>
        </template>
      </button>
      <span class="track-meta">
        <span class="text-base ellipsis" :class="titleClass(track)">{{ track.title }}</span>
        <span class="text-xs ellipsis" :class="subClass(track)">
          <template v-if="track.artists.length">
            <template v-for="(artist, at) in track.artists" :key="artist.id ?? at">
              <span v-if="at" class="text-faint"> / </span>
              <span
                :class="props.linkArtists && artist.id ? 'hover:text-ink hover:underline' : ''"
                @click="openArtist(artist, $event)"
                @dblclick.stop
              >{{ artist.name }}</span>
            </template>
          </template>
          <template v-else>未知艺人</template>
        </span>
      </span>
      <span v-if="showAlbum" class="w-[170px] flex-none text-xs text-faint ellipsis">
        {{ track.album?.title ?? "" }}
      </span>
      <span v-if="showDuration" class="w-[42px] flex-none text-right text-xs tabular-nums text-faint">
        {{ formatDuration(track.durationSeconds) }}
      </span>
      <button
        class="flex w-[22px] flex-none items-center justify-center"
        :class="favClass(track)"
        title="收藏 / 取消收藏"
        @click.stop="toggleFavorite(track)"
        @dblclick.stop
      >
        <Icon :name="library.isFavorite(track) ? 'heart-filled' : 'heart'" :size="15" />
      </button>
    </div>

    <div
      v-if="menu"
      class="fixed z-40 flex min-w-[124px] flex-col rounded-lg bg-panel p-1 shadow-pop"
      :style="{ left: menu.x + 'px', top: menu.y + 'px' }"
    >
      <button class="rounded-sm px-2.5 py-1.5 text-left text-sm text-ink hover:bg-surface" @click="queueNext">
        下一首播放
      </button>
      <button
        v-if="!menuTrackInQueue"
        class="rounded-sm px-2.5 py-1.5 text-left text-sm text-ink hover:bg-surface"
        @click="queueAppend"
      >
        加入队列
      </button>
    </div>
  </div>
</template>
