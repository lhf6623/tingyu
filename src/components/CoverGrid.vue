<script setup lang="ts">
import Icon from "./Icon.vue";
import type { Playlist } from "../api";

withDefaults(
  defineProps<{
    items: Playlist[];
    emptyText?: string;
    /** 有播放回调时才渲染封面上的播放按钮。 */
    playable?: boolean;
    /** 当前队列来源的卡片 id（播放器的 source.id）。 */
    activeId?: string;
    /** activeId 命中时，播放器是在播还是暂停。 */
    playing?: boolean;
    /** 正在拉详情的卡片 id，按钮显示为不可点。 */
    loadingId?: string;
    /** 播放器是否正在取流；配合 activeId 决定哪张卡显示加载态。 */
    buffering?: boolean;
  }>(),
  { playable: false, activeId: "", playing: false, loadingId: "", buffering: false },
);

const emit = defineEmits<{ select: [playlist: Playlist]; play: [playlist: Playlist] }>();
</script>

<template>
  <div v-if="!items.length" class="empty">{{ emptyText ?? "还没有歌单" }}</div>
  <div v-else class="grid">
    <button v-for="item in items" :key="item.id" class="card" @click="emit('select', item)">
      <span class="art">
        <img v-if="item.coverUrl" class="cover" :src="item.coverUrl" alt="" loading="lazy" />
        <span v-else class="cover" />
        <!-- 卡片本身进详情，播放键单独浮在封面右下角，点它不跳页。 -->
        <span
          v-if="playable"
          class="play"
          :class="{
            on: activeId === item.id,
            busy: loadingId === item.id,
            loading: activeId === item.id && buffering,
          }"
          role="button"
          tabindex="0"
          :title="
            activeId === item.id
              ? buffering
                ? '正在加载…'
                : playing
                  ? '暂停'
                  : '继续播放'
              : '直接播放'
          "
          @click.stop="emit('play', item)"
          @keydown.enter.stop.prevent="emit('play', item)"
          @keydown.space.stop.prevent="emit('play', item)"
        >
          <span v-if="activeId === item.id && buffering" class="play-loading">
            <i /><i /><i />
          </span>
          <Icon v-else :name="activeId === item.id && playing ? 'pause' : 'play'" :size="14" />
        </span>
      </span>
      <span class="title ellipsis">{{ item.title }}</span>
    </button>
  </div>
</template>

<style scoped>
.grid {
  display: grid;
  grid-template-columns: repeat(auto-fill, minmax(132px, 1fr));
  gap: 16px 14px;
}

.card {
  display: flex;
  flex-direction: column;
  gap: 6px;
  text-align: left;
  min-width: 0;
}

.art {
  position: relative;
  display: block;
}

.cover {
  display: block;
  width: 100%;
  aspect-ratio: 1;
  border-radius: var(--r-md);
  background: var(--surface);
  object-fit: cover;
  transition: opacity 0.15s ease;
}

.card:hover .cover {
  opacity: 0.82;
}

.play {
  position: absolute;
  right: 8px;
  bottom: 8px;
  display: flex;
  align-items: center;
  justify-content: center;
  width: 28px;
  height: 28px;
  border-radius: 50%;
  color: #fff;
  background: rgba(20, 18, 14, 0.62);
  opacity: 0;
  transform: translateY(2px);
  transition: opacity 0.13s ease, transform 0.13s ease, background 0.13s ease;
}

/* hover 才出现，但「正在播 / 已暂停」的卡片常驻，用户一眼能认出是哪个列表。 */
.card:hover .play,
.play.on,
.play:focus-visible {
  opacity: 1;
  transform: none;
}

.play:hover {
  background: rgba(20, 18, 14, 0.82);
}

.play.on {
  background: var(--accent);
}

.play.busy {
  opacity: 0.5;
  pointer-events: none;
}

/* 取流中：和「正在播放」一样常驻，显示音条 */
.play.loading {
  opacity: 1;
  transform: none;
  pointer-events: none;
}

.play .play-loading {
  height: 12px;
}

.title {
  font-size: 12px;
}

.empty {
  padding: 24px 0;
  font-size: 12px;
  color: var(--faint);
}
</style>
