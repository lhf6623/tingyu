<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, ref } from "vue";
import { useRouter } from "vue-router";
import Icon from "./Icon.vue";
import { api, errorText, maskDuration, type Artist } from "../api";
import { useLibrary } from "../stores/useLibrary";
import { useMini } from "../stores/useMini";
import { PLAY_MODE_META, usePlayer } from "../stores/usePlayer";
import { useToast } from "../stores/useToast";

const player = usePlayer();
const { state, current, progress } = player;
const library = useLibrary();
const toast = useToast();
const mini = useMini();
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
  <footer class="bar">
    <!-- 左：封面 + 曲目信息，封面仍是歌词入口 -->
    <div class="now">
      <button
        class="cover-btn"
        :disabled="!current"
        :title="state.lyricsOpen ? '收起歌词' : '展开歌词'"
        aria-label="展开歌词"
        @click="toggleLyrics"
      >
        <img v-if="current?.coverUrl" class="cover" :src="current.coverUrl" alt="" />
        <span v-else class="cover" />
        <span class="veil">
          <Icon name="lyrics" :size="16" />
        </span>
      </button>
      <span class="meta">
        <span class="title ellipsis">{{ current?.title ?? "未在播放" }}</span>
        <span class="sub ellipsis">
          <template v-if="current && current.artists.length">
            <template v-for="(artist, at) in current.artists" :key="artist.id ?? at">
              <span v-if="at" class="sep"> / </span>
              <span
                v-if="artist.id"
                class="artist-link"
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
    <div class="center">
      <div class="controls">
        <button class="icon-btn" :title="modeLabel" @click="player.cycleMode()">
          <Icon :name="modeIcon" :size="16" />
        </button>
        <button class="icon-btn" title="上一首" :disabled="!current" @click="player.previous()">
          <Icon name="prev" :size="18" />
        </button>
        <button
          class="play"
          :disabled="!current"
          :title="state.buffering ? '正在加载…' : '播放 / 暂停'"
          @click="player.toggle()"
        >
          <span v-if="state.buffering" class="play-loading" aria-hidden="true"><i /><i /><i /></span>
          <Icon v-else :name="state.playing ? 'pause' : 'play'" :size="17" />
        </button>
        <button class="icon-btn" title="下一首" :disabled="!current" @click="player.next()">
          <Icon name="next" :size="18" />
        </button>
        <div ref="volumeBox" class="volume-box">
          <button
            class="icon-btn"
            :class="{ on: volumeOpen }"
            :title="volumeOpen ? '收起音量' : '音量'"
            @click="volumeOpen = !volumeOpen"
          >
            <Icon :name="state.volume > 0 ? 'volume' : 'mute'" :size="16" />
          </button>
          <div v-if="volumeOpen" class="volume-pop">
            <button
              class="mute-btn"
              :title="state.volume > 0 ? '静音' : '取消静音'"
              @click="toggleMute"
            >
              <Icon :name="state.volume > 0 ? 'volume' : 'mute'" :size="14" />
            </button>
            <input
              class="slider"
              type="range"
              min="0"
              max="100"
              :value="volumePercent"
              aria-label="音量"
              @input="onVolume"
            />
            <span class="volume-num">{{ volumePercent }}%</span>
          </div>
        </div>
      </div>

      <div class="timeline">
        <span class="time">{{ maskDuration(state.position * 1000) }}</span>
        <div
          ref="bar"
          class="track"
          @pointerdown="onPointerDown"
          @pointermove="onPointerMove"
          @pointerup="onPointerUp"
          @pointercancel="onPointerUp"
        >
          <div class="fill" :style="{ width: progress * 100 + '%' }" />
          <div class="knob" :style="{ left: progress * 100 + '%' }" />
        </div>
        <span class="time">{{ maskDuration(state.duration * 1000) }}</span>
      </div>
    </div>

    <!-- 右：收藏 + 音质 + 播放列表 -->
    <div class="right">
      <button
        class="icon-btn fav"
        :class="{ on: favorite }"
        :disabled="!current || favoriteBusy"
        :title="favorite ? '取消收藏' : '收藏'"
        @click="toggleFavorite"
      >
        <Icon :name="favorite ? 'heart-filled' : 'heart'" :size="16" />
      </button>
      <button
        class="pill"
        :title="state.quality === 'lossless' ? '无损' : '标准'"
        @click="player.setQuality(state.quality === 'lossless' ? 'standard' : 'lossless')"
      >
        {{ state.quality === "lossless" ? "无损" : "标准" }}
      </button>
      <button class="icon-btn" title="迷你播放器" @click="openMini">
        <Icon name="pip" :size="16" />
      </button>
      <button
        class="icon-btn"
        :class="{ on: state.queueOpen }"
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
/* 左右等宽，中间列自然居中；控制区与进度条叠成两行。 */
.bar {
  display: grid;
  grid-template-columns: 200px minmax(0, 1fr) 200px;
  align-items: center;
  gap: 16px;
  width: 100%;
  height: var(--player-h);
  flex: none;
  padding: 0 18px;
  /* 播放栏是第二层面板的底边，靠圆角收口，不再画上边线 */
  background: transparent;
}

.now {
  display: flex;
  align-items: center;
  gap: 10px;
  min-width: 0;
}

/* 封面是唯一进入歌词页的入口，hover 时浮一层提示，明示可点。 */
.cover-btn {
  position: relative;
  width: 38px;
  height: 38px;
  flex: none;
  border-radius: var(--r-sm);
  overflow: hidden;
}

.cover-btn:disabled {
  cursor: default;
}

.cover {
  display: block;
  width: 100%;
  height: 100%;
  border-radius: var(--r-sm);
  background: var(--surface);
  object-fit: cover;
  transition: transform 0.18s ease;
}

.cover-btn:hover:not(:disabled) .cover {
  transform: scale(1.09);
}

.veil {
  position: absolute;
  inset: 0;
  display: flex;
  align-items: center;
  justify-content: center;
  background: var(--veil);
  color: var(--on-media);
  opacity: 0;
  transition: opacity 0.15s ease;
}

.cover-btn:hover:not(:disabled) .veil,
.cover-btn:focus-visible .veil {
  opacity: 1;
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

/* 歌手名是歌手页入口：hover 抬成正文色，跟列表里的歌手链接保持同一套反馈。 */
.artist-link {
  cursor: pointer;
  transition: color 0.15s ease;
}

.artist-link:hover {
  color: var(--text);
  text-decoration: underline;
}

.sep {
  color: var(--faint);
}

/* 已收藏常态就是强调色，不等 hover。特异性要高过 .icon-btn.on，
   否则同为 0,2,0 时后写的 .icon-btn.on 会把颜色改回 var(--text)。 */
.icon-btn.fav.on,
.icon-btn.fav.on:hover {
  color: var(--accent);
}

.center {
  display: flex;
  flex-direction: column;
  align-items: center;
  justify-content: center;
  gap: 5px;
  min-width: 0;
}

.controls {
  display: flex;
  align-items: center;
  gap: 10px;
  flex: none;
}

.icon-btn {
  display: flex;
  align-items: center;
  justify-content: center;
  width: 28px;
  height: 28px;
  border-radius: var(--r-sm);
  color: var(--muted);
}

.icon-btn:hover {
  color: var(--text);
  background: var(--surface);
}

.icon-btn.on {
  color: var(--text);
}

.icon-btn:disabled {
  opacity: 0.3;
  background: none;
}

.play {
  display: flex;
  align-items: center;
  justify-content: center;
  width: 32px;
  height: 32px;
  border-radius: 50%;
  background: var(--accent);
  color: var(--bg);
  flex: none;
}

.play:disabled {
  opacity: 0.3;
}

.volume-box {
  position: relative;
  display: flex;
}

.volume-pop {
  position: absolute;
  bottom: calc(100% + 10px);
  left: 50%;
  transform: translateX(-50%);
  display: flex;
  align-items: center;
  gap: 8px;
  padding: 8px 10px;
  color: var(--muted);
  background: var(--bg);
  border-radius: var(--r-md);
  box-shadow: var(--pop-shadow);
  white-space: nowrap;
  z-index: 30;
}

.mute-btn {
  display: flex;
  align-items: center;
  justify-content: center;
  width: 20px;
  height: 20px;
  border-radius: var(--r-sm);
  color: var(--muted);
}

.mute-btn:hover {
  color: var(--text);
  background: var(--surface);
}

.volume-num {
  font-size: var(--fs-xs);
  color: var(--faint);
  font-variant-numeric: tabular-nums;
  width: 30px;
  text-align: right;
}

.timeline {
  display: flex;
  align-items: center;
  gap: 10px;
  width: 100%;
  max-width: 380px;
  min-width: 120px;
}

.time {
  font-size: var(--fs-xs);
  color: var(--faint);
  font-variant-numeric: tabular-nums;
  flex: none;
  width: 34px;
  text-align: center;
}

.track {
  position: relative;
  flex: 1;
  height: 16px;
  display: flex;
  align-items: center;
  cursor: pointer;
}

.track::before {
  content: "";
  position: absolute;
  left: 0;
  right: 0;
  height: 3px;
  border-radius: var(--r-pill);
  background: var(--line-strong);
}

.fill {
  position: absolute;
  left: 0;
  height: 3px;
  border-radius: var(--r-pill);
  background: var(--accent);
}

.knob {
  position: absolute;
  width: 8px;
  height: 8px;
  margin-left: -4px;
  border-radius: 50%;
  background: var(--accent);
  opacity: 0;
}

.track:hover .knob {
  opacity: 1;
}

.right {
  display: flex;
  align-items: center;
  justify-content: flex-end;
  gap: 8px;
}

.pill {
  font-size: var(--fs-xs);
  color: var(--muted);
  background: var(--surface);
  border-radius: var(--r-sm);
  padding: 2px 8px;
  line-height: 1.4;
}

.pill:hover {
  color: var(--text);
}

.slider {
  width: 84px;
  height: 3px;
  appearance: none;
  background: var(--line-strong);
  border-radius: var(--r-pill);
  cursor: pointer;
}

.slider::-webkit-slider-thumb {
  appearance: none;
  width: 9px;
  height: 9px;
  border-radius: 50%;
  background: var(--text);
}
</style>
