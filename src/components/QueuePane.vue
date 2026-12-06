<script setup lang="ts">
import { onBeforeUnmount, onMounted, ref } from "vue";
import Icon from "./Icon.vue";
import { api, artistText, errorText } from "../api";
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
</script>

<template>
  <div ref="pane" class="pane">
    <header class="head">
      <span class="label">播放列表<span class="num">{{ state.queue.length }}</span></span>
      <div class="spacer" />
      <button v-if="state.queue.length" class="clear" @click="player.clearQueue()">清空</button>
      <button class="close" title="收起" @click="player.toggleQueue()">
        <Icon name="close" :size="15" />
      </button>
    </header>

    <ScrollArea class="sa-grow">
      <div class="rows">
        <div
          v-for="(track, index) in state.queue"
          :key="`${track.id}-${index}`"
          class="row"
          :class="{ active: index === state.cursor }"
        >
          <button
            class="cover-btn"
            :class="{
              current: index === state.cursor,
              playing: index === state.cursor && state.playing,
            }"
            :title="index === state.cursor ? (state.playing ? '暂停' : '继续播放') : '播放'"
            @click="onPlayClick(index)"
          >
            <img v-if="track.coverUrl" class="cover" :src="track.coverUrl" alt="" loading="lazy" />
            <span v-else class="cover placeholder"><Icon name="note" :size="15" /></span>
            <span
              v-if="index === state.cursor && state.playing"
              class="eq"
              :class="{ on: state.playing }"
            ><i /><i /><i /></span>
            <span class="play"><Icon name="play" :size="16" /></span>
            <span class="pause"><Icon name="pause" :size="16" /></span>
          </button>
          <span class="meta">
            <span class="title ellipsis">{{ track.title }}</span>
            <span class="sub ellipsis">{{ artistText(track) || "未知艺人" }}</span>
          </span>
          <button
            class="fav"
            :class="{ on: library.isFavorite(track), busy: pending.has(track.id) }"
            title="收藏 / 取消收藏"
            @click="toggleFavorite(track.id)"
          >
            <Icon :name="library.isFavorite(track) ? 'heart-filled' : 'heart'" :size="15" />
          </button>
          <button class="del" title="从队列移除" @click="player.removeAt(index)">
            <Icon name="close" :size="13" />
          </button>
        </div>
      </div>
    </ScrollArea>
  </div>
</template>

<style scoped>
/* 右侧抽屉：上下贴住标题栏与播放栏，高度撑满内容区；歌曲再多也只内部滚动。 */
.pane {
  position: absolute;
  top: var(--titlebar-h);
  bottom: var(--player-h);
  right: 0;
  z-index: 25;
  display: flex;
  flex-direction: column;
  width: 340px;
  max-width: calc(100% - 36px);
  background: var(--bg);
  border-radius: var(--r-lg) 0 0 var(--r-lg);
  box-shadow: var(--pop-shadow);
  overflow: hidden;
  animation: drawer-in 0.2s ease;
}

@keyframes drawer-in {
  from { transform: translateX(16px); opacity: 0; }
  to { transform: translateX(0); opacity: 1; }
}

.head {
  display: flex;
  align-items: center;
  gap: 8px;
  padding: 14px 16px 8px;
  flex: none;
}

.label {
  font-size: var(--fs-sm);
  font-weight: 500;
  color: var(--muted);
}

.num {
  margin-left: 5px;
  font-size: var(--fs-xs);
  font-weight: 400;
  opacity: 0.7;
  font-variant-numeric: tabular-nums;
}

.spacer {
  flex: 1;
}

.clear {
  font-size: var(--fs-xs);
  color: var(--faint);
}

.clear:hover {
  color: var(--danger);
}

.close {
  display: flex;
  color: var(--faint);
}

.close:hover {
  color: var(--text);
}

.rows {
  flex: 1;
  overflow-y: auto;
  padding: 0 12px 16px;
}

/* 行样式对齐 TrackList：留白 + hover 色块，当前曲目整行染色 */
.row {
  display: flex;
  align-items: center;
  gap: 12px;
  padding: 8px 10px 8px 8px;
  border-radius: var(--r-md);
  width: 100%;
}

.row:hover {
  background: var(--surface);
}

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

/* 封面即播放键：非当前曲目 hover 出播放，当前曲目常驻状态、hover 出暂停 */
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

.cover {
  display: block;
  width: 100%;
  height: 100%;
  border-radius: var(--r-sm);
  object-fit: cover;
  transition: transform 0.18s ease;
}

.cover.placeholder {
  display: flex;
  align-items: center;
  justify-content: center;
  background: var(--surface);
  color: var(--faint);
}

.cover-btn:hover .cover {
  transform: scale(1.09);
}

.eq {
  position: absolute;
  inset: 0;
  z-index: 1;
  display: none;
  align-items: flex-end;
  justify-content: center;
  gap: 2px;
  padding-bottom: 8px;
  background: var(--veil);
}

.eq.on {
  display: flex;
}

.eq i {
  width: 2px;
  height: 100%;
  border-radius: 1px;
  background: var(--on-media);
  transform-origin: bottom;
  animation: eq-bounce 0.9s ease-in-out infinite alternate;
}

.eq i:nth-child(2) {
  height: 65%;
  animation-delay: -0.55s;
}

.eq i:nth-child(3) {
  height: 82%;
  animation-delay: -0.28s;
}

@keyframes eq-bounce {
  from { transform: scaleY(0.3); }
  to { transform: scaleY(1); }
}

.play,
.pause {
  position: absolute;
  inset: 0;
  z-index: 2;
  display: flex;
  align-items: center;
  justify-content: center;
  background: var(--veil);
  color: var(--on-media);
  opacity: 0;
}

.row:hover .cover-btn:not(.playing) .play,
.cover-btn.current:not(.playing) .play {
  opacity: 1;
}

.row:hover .cover-btn.playing .pause {
  opacity: 1;
}

.row:hover .cover-btn.playing .eq {
  opacity: 0;
}

.meta {
  display: flex;
  flex-direction: column;
  flex: 1;
  min-width: 0;
}

.title {
  font-size: var(--fs-sm);
}

.sub {
  font-size: var(--fs-xs);
  color: var(--faint);
}

.fav {
  display: flex;
  align-items: center;
  justify-content: center;
  width: 20px;
  height: 20px;
  flex: none;
  border-radius: var(--r-sm);
  color: var(--muted);
  /* 未收藏的心形默认藏起来，hover 整行才露出 */
  opacity: 0;
}

.row:hover .fav {
  opacity: 1;
}

.fav:hover {
  color: var(--text);
  background: var(--surface);
}

/* 无论是否已收藏，心形都默认隐藏，hover 整行才露出；已收藏只染强调色 */
.fav.on,
.fav.on:hover {
  color: var(--accent);
}

.row:hover .fav.busy {
  opacity: 0.5;
}

.del {
  display: flex;
  align-items: center;
  justify-content: center;
  width: 18px;
  height: 18px;
  flex: none;
  border-radius: var(--r-sm);
  color: var(--faint);
  opacity: 0;
}

.row:hover .del {
  opacity: 1;
}

.del:hover {
  color: var(--danger);
  background: var(--bg);
}
</style>
