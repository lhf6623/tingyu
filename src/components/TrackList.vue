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
</script>

<template>
  <div v-if="loading" class="hint">加载中…</div>
  <div v-else-if="!tracks.length" class="hint">{{ emptyText }}</div>
  <div v-else class="list" :class="{ dense }">
    <div
      v-for="(track, index) in tracks"
      :key="`${track.id}-${index}`"
      class="row"
      :class="{ active: currentId === track.id }"
      @dblclick="coverAction(track, index)"
      @contextmenu="openMenu(track, $event)"
    >
      <span v-if="showIndex" class="idx">{{ index + 1 }}</span>
      <button
        class="cover-btn"
        :class="{
          current: currentId === track.id,
          playing: currentId === track.id && state.playing,
          loading: player.isLoadingTrack(track.id),
        }"
        :title="
          currentId === track.id
            ? player.isLoadingTrack(track.id)
              ? '正在加载…'
              : state.playing
                ? '暂停'
                : '继续播放'
            : '播放'
        "
        @click.stop="onCoverClick(track, index)"
        @dblclick.stop
      >
        <img v-if="track.coverUrl" class="cover" :src="track.coverUrl" alt="" loading="lazy" />
        <span v-else class="cover placeholder"><Icon name="note" :size="15" /></span>
        <span class="veil" />
        <span v-if="player.isLoadingTrack(track.id)" class="row-loading">
          <span class="play-loading"><i /><i /><i /></span>
        </span>
        <span v-else-if="currentId === track.id && state.playing" class="eq"><i /><i /><i /></span>
        <span class="play"><Icon name="play" :size="16" /></span>
        <span class="pause"><Icon name="pause" :size="16" /></span>
      </button>
      <span class="meta">
        <span class="title ellipsis">{{ track.title }}</span>
        <span class="sub ellipsis">
          <template v-if="track.artists.length">
            <template v-for="(artist, at) in track.artists" :key="artist.id ?? at">
              <span v-if="at" class="sep"> / </span>
              <span
                :class="{ link: props.linkArtists && !!artist.id }"
                @click="openArtist(artist, $event)"
                @dblclick.stop
              >{{
                artist.name
              }}</span>
            </template>
          </template>
          <template v-else>未知艺人</template>
        </span>
      </span>
      <span v-if="showAlbum" class="album ellipsis">{{ track.album?.title ?? "" }}</span>
      <span v-if="showDuration" class="dur">{{ formatDuration(track.durationSeconds) }}</span>
      <button
        class="fav"
        :class="{ on: library.isFavorite(track), busy: pending.has(track.id) }"
        title="收藏 / 取消收藏"
        @click.stop="toggleFavorite(track)"
        @dblclick.stop
      >
        <Icon :name="library.isFavorite(track) ? 'heart-filled' : 'heart'" :size="15" />
      </button>
    </div>

    <div v-if="menu" class="ctx" :style="{ left: menu.x + 'px', top: menu.y + 'px' }">
      <button @click="queueNext">下一首播放</button>
      <button v-if="!menuTrackInQueue" @click="queueAppend">加入队列</button>
    </div>
  </div>
</template>

<style scoped>
.list {
  display: flex;
  flex-direction: column;
}

/* 行与行之间靠留白和 hover 色块区分，不再逐行画分隔线 */
.row {
  display: flex;
  align-items: center;
  gap: 12px;
  padding: 9px 12px 9px 8px;
  border-radius: var(--r-md);
  text-align: left;
  width: 100%;
}

.dense .row {
  padding: 7px 12px 7px 8px;
}

/* 开发用的行号列：定宽 + 等宽数字，条数一眼能对齐 */
.idx {
  width: 26px;
  flex: none;
  text-align: right;
  font-size: var(--fs-xs);
  color: var(--faint);
  font-variant-numeric: tabular-nums;
  user-select: none;
}

.row:hover {
  background: var(--surface);
}

/* 当前曲目整行染色，扫一眼就能定位，不只靠标题颜色 */
.row.active {
  background: var(--surface);
  background: color-mix(in srgb, var(--accent) 9%, var(--bg));
}

.row.active .title {
  color: var(--accent);
  font-weight: 600;
}

.row.active .sub {
  color: var(--muted);
}

/* 封面本身就是播放键：非当前曲目 hover 出播放，当前曲目常驻状态、hover 出暂停 */
.cover-btn {
  position: relative;
  width: 32px;
  height: 32px;
  flex: none;
  padding: 0;
  border-radius: var(--r-sm);
  overflow: hidden;
  cursor: pointer;
}

.dense .cover-btn {
  width: 28px;
  height: 28px;
}

.cover {
  display: block;
  width: 100%;
  height: 100%;
  border-radius: var(--r-sm);
  background: var(--surface);
  object-fit: cover;
}

.cover.placeholder {
  display: flex;
  align-items: center;
  justify-content: center;
  color: var(--faint);
}

.veil,
.cover-btn .eq,
.play,
.pause {
  position: absolute;
  inset: 0;
  display: flex;
  align-items: center;
  justify-content: center;
  pointer-events: none;
}

.veil {
  background: var(--veil);
  opacity: 0;
  transition: opacity 0.12s ease;
}

/* 播放中的封面保持一层薄暗，白色彩条在浅色封面上也看得清 */
.cover-btn.playing .veil {
  opacity: 0.35;
}

.cover-btn:hover .veil,
.cover-btn.current:not(.playing) .veil {
  opacity: 1;
}

.cover-btn .eq {
  align-items: flex-end;
  gap: 2px;
  padding-bottom: 8px;
}

.cover-btn .eq i {
  width: 2px;
  height: 12px;
  border-radius: 1px;
  background: var(--on-media);
  transform-origin: bottom;
  animation: eq-bounce 0.9s ease-in-out infinite alternate;
}

.cover-btn .eq i:nth-child(2) {
  height: 8px;
  animation-delay: -0.55s;
}

.cover-btn .eq i:nth-child(3) {
  height: 10px;
  animation-delay: -0.28s;
}

@keyframes eq-bounce {
  from { transform: scaleY(0.3); }
  to { transform: scaleY(1); }
}

.play,
.pause {
  color: var(--on-media);
  opacity: 0;
  transition: opacity 0.12s ease;
}

.cover-btn:hover .play,
.cover-btn.current:not(.playing) .play {
  opacity: 1;
}

.cover-btn.playing:hover .pause {
  opacity: 1;
}

.cover-btn.playing:hover .eq,
.cover-btn.playing:hover .play {
  opacity: 0;
}

/* 取流中：压一层暗底显示音条，播放/暂停/均衡器全部让位 */
.cover-btn.loading .play,
.cover-btn.loading .pause,
.cover-btn.loading .eq {
  display: none;
}

.cover-btn.loading .veil {
  opacity: 1;
}

.row-loading {
  position: absolute;
  inset: 0;
  display: flex;
  align-items: center;
  justify-content: center;
  color: var(--on-media);
  pointer-events: none;
}

.row-loading .play-loading {
  height: 12px;
}

.meta {
  display: flex;
  flex-direction: column;
  flex: 1;
  min-width: 0;
}

.title {
  font-size: var(--fs-base);
}

.sub {
  font-size: var(--fs-xs);
  color: var(--faint);
}

.sep {
  color: var(--faint);
}

.link:hover {
  color: var(--text);
  text-decoration: underline;
}

.album {
  width: 170px;
  flex: none;
  font-size: var(--fs-xs);
  color: var(--faint);
}

.dur {
  width: 42px;
  flex: none;
  font-size: var(--fs-xs);
  color: var(--faint);
  font-variant-numeric: tabular-nums;
  text-align: right;
}

.fav {
  width: 22px;
  flex: none;
  display: flex;
  align-items: center;
  justify-content: center;
  color: var(--faint);
  opacity: 0;
}

.row:hover .fav,
.fav.on {
  opacity: 1;
}

.fav.on {
  color: var(--accent);
}

.fav.busy {
  opacity: 0.4;
}

.hint {
  padding: 28px 0;
  text-align: center;
  font-size: var(--fs-sm);
  color: var(--faint);
}

.ctx {
  position: fixed;
  z-index: 40;
  display: flex;
  flex-direction: column;
  min-width: 124px;
  padding: 4px;
  background: var(--bg);
  box-shadow: var(--pop-shadow);
  border-radius: var(--r-lg);
}

.ctx button {
  font-size: var(--fs-sm);
  color: var(--text);
  text-align: left;
  padding: 6px 10px;
  border-radius: var(--r-sm);
}

.ctx button:hover {
  background: var(--surface);
}
</style>
