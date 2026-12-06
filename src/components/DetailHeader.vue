<script setup lang="ts">
import { computed } from "vue";
import Icon from "./Icon.vue";

const props = defineProps<{
  coverUrl?: string;
  /** 2×2 拼贴素材（今日推荐这类合集）。给了就不再显示单张 coverUrl。 */
  covers?: string[];
  title: string;
  subtitle?: string;
  meta?: string;
  playable?: boolean;
  /** 「播放全部」对应的队列正在取流：按钮显示音条并暂时不可再点。 */
  loading?: boolean;
}>();

const emit = defineEmits<{ playAll: [] }>();

/** 固定补到 4 格：缺图的位置留空用底色补，避免拼贴缺角。 */
const cells = computed(() =>
  Array.from({ length: 4 }, (_, at) => props.covers?.[at] ?? ""),
);
</script>

<template>
  <header class="detail">
    <span v-if="covers?.length" class="art">
      <i
        v-for="(cover, at) in cells"
        :key="at"
        class="cell"
        :style="cover ? { backgroundImage: `url(${cover})` } : undefined"
      />
    </span>
    <img v-else-if="coverUrl" class="cover" :src="coverUrl" alt="" />
    <span v-else class="cover" />
    <div class="meta">
      <h2 class="ellipsis">{{ title }}</h2>
      <p v-if="subtitle" class="sub">{{ subtitle }}</p>
      <p v-if="meta" class="count">{{ meta }}</p>
    </div>
    <button v-if="playable" class="btn-primary" :disabled="loading" @click="emit('playAll')">
      <span v-if="loading" class="play-loading"><i /><i /><i /></span>
      <Icon v-else name="play" :size="14" />
      {{ loading ? "正在加载…" : "播放全部" }}
    </button>
  </header>
</template>

<style scoped>
.detail {
  display: flex;
  align-items: center;
  gap: 16px;
  padding: 2px 2px 22px;
  margin-bottom: 12px;
}

.cover {
  width: 96px;
  height: 96px;
  flex: none;
  border-radius: var(--r-md);
  background: var(--surface);
  object-fit: cover;
}

/* 合集用四宫格：和发现页 hero 上那块拼贴同一套视觉，只是放大到 96。 */
.art {
  display: grid;
  grid-template-columns: repeat(2, 1fr);
  grid-template-rows: repeat(2, 1fr);
  gap: 1px;
  flex: none;
  width: 96px;
  height: 96px;
  border-radius: var(--r-md);
  overflow: hidden;
  background: var(--line-strong);
}

.cell {
  background-color: var(--surface);
  background-position: center;
  background-size: cover;
}

.meta {
  min-width: 0;
  flex: 1;
}

.meta h2 {
  font-size: 18px;
  font-weight: 500;
}

.sub {
  margin-top: 4px;
  font-size: 12px;
  line-height: 1.6;
  color: var(--muted);
  /* 简介 / 艺人行往往比一行长：让它自然折行，不再单行省略号截断。 */
  overflow-wrap: anywhere;
}

.count {
  margin-top: 2px;
  font-size: 11px;
  color: var(--faint);
}
</style>
