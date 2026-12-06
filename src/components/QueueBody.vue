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
</script>

<template>
  <div v-if="!state.queue.length" class="empty">队列是空的。在列表里点一首歌就会把它所在的整张列表放进来。</div>

  <template v-else>
    <div class="bar">
      <span class="count">{{ state.queue.length }} 首</span>
      <button class="clear" @click="player.clearQueue()">清空</button>
    </div>
    <div class="rows">
      <div
        v-for="(track, index) in state.queue"
        :key="`${track.id}-${index}`"
        class="row"
        :class="{ active: index === state.cursor }"
        @click="onPlayClick(index)"
      >
        <button
          class="ctrl"
          :class="{
            current: index === state.cursor,
            playing: index === state.cursor && state.playing,
            loading: index === state.cursor && state.buffering,
          }"
          :title="
            index === state.cursor
              ? state.buffering
                ? '正在加载…'
                : state.playing
                  ? '暂停'
                  : '继续播放'
              : '播放'
          "
          @click.stop="onPlayClick(index)"
        >
          <span v-if="index === state.cursor && state.buffering" class="play-loading">
            <i /><i /><i />
          </span>
          <span v-else-if="index === state.cursor && state.playing" class="eq"><i /><i /><i /></span>
          <span class="play"><Icon name="play" :size="12" /></span>
          <span class="pause"><Icon name="pause" :size="12" /></span>
        </button>
        <span class="meta">
          <span class="title ellipsis">{{ track.title }}</span>
          <span class="sub ellipsis">{{ artistText(track) || "未知艺人" }}</span>
        </span>
        <span class="dur">{{ formatDuration(track.durationSeconds) }}</span>
        <button class="del" title="从队列移除" @click.stop="player.removeAt(index)">
          <Icon name="close" :size="13" />
        </button>
      </div>
    </div>
  </template>
</template>

<style scoped>
.bar {
  display: flex;
  align-items: center;
  justify-content: space-between;
  padding: 6px 20px 8px;
}

.count {
  font-size: var(--fs-xs);
  color: var(--faint);
}

.clear {
  font-size: var(--fs-xs);
  color: var(--faint);
}

.clear:hover {
  color: var(--danger);
}

.rows {
  flex: 1;
  overflow-y: auto;
  padding: 0 12px 24px;
}

.row {
  display: flex;
  align-items: center;
  gap: 8px;
  padding: 6px 8px;
  border-radius: var(--r-sm);
  cursor: pointer;
}

.row:hover {
  background: var(--bg);
}

.row.active {
  background: var(--surface);
  background: color-mix(in srgb, var(--accent) 9%, var(--bg));
}

.row.active .title {
  color: var(--accent);
  font-weight: 600;
}

/* 队列没有封面，用小控制位承接同一套播放/暂停/当前状态语义 */
.ctrl {
  position: relative;
  display: flex;
  align-items: center;
  justify-content: center;
  width: 18px;
  height: 18px;
  flex: none;
  padding: 0;
  color: var(--muted);
  cursor: pointer;
}

.ctrl.current {
  color: var(--accent);
}

.ctrl .eq {
  display: flex;
  align-items: flex-end;
  justify-content: center;
  gap: 2px;
  height: 11px;
}

.ctrl .eq i {
  width: 2px;
  height: 100%;
  border-radius: 1px;
  background: var(--accent);
  transform-origin: bottom;
  animation: eq-bounce 0.9s ease-in-out infinite alternate;
}

.ctrl .eq i:nth-child(2) {
  height: 65%;
  animation-delay: -0.55s;
}

.ctrl .eq i:nth-child(3) {
  height: 82%;
  animation-delay: -0.28s;
}

@keyframes eq-bounce {
  from { transform: scaleY(0.3); }
  to { transform: scaleY(1); }
}

.ctrl .play,
.ctrl .pause {
  position: absolute;
  inset: 0;
  display: flex;
  align-items: center;
  justify-content: center;
  opacity: 0;
}

.row:hover .ctrl .play,
.ctrl.current:not(.playing) .play {
  opacity: 1;
}

.row:hover .ctrl.playing .pause {
  opacity: 1;
}

.row:hover .ctrl.playing .eq,
.ctrl.playing:hover .play {
  opacity: 0;
}

/* 取流中：音条顶上，播放/暂停/均衡器让位 */
.ctrl.loading .eq,
.ctrl.loading .play,
.ctrl.loading .pause {
  display: none;
}

.ctrl .play-loading {
  height: 11px;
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

.dur {
  font-size: var(--fs-xs);
  color: var(--faint);
  font-variant-numeric: tabular-nums;
}

.del {
  display: flex;
  align-items: center;
  justify-content: center;
  width: 18px;
  height: 18px;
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

.empty {
  padding: 32px 20px;
  font-size: var(--fs-sm);
  line-height: 1.7;
  color: var(--faint);
  text-align: center;
}
</style>
