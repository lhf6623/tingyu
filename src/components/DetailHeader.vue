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
  <header class="mb-3 flex items-center gap-4 px-0.5 pt-0.5 pb-5.5">
    <span
      v-if="covers?.length"
      class="grid h-24 w-24 flex-none grid-cols-2 grid-rows-2 gap-px overflow-hidden rounded-md bg-line"
    >
      <i
        v-for="(cover, at) in cells"
        :key="at"
        class="bg-surface bg-center bg-cover"
        :style="cover ? { backgroundImage: `url(${cover})` } : undefined"
      />
    </span>
    <img
      v-else-if="coverUrl"
      class="h-24 w-24 flex-none rounded-md bg-surface object-cover"
      :src="coverUrl"
      alt=""
    />
    <span v-else class="h-24 w-24 flex-none rounded-md bg-surface" />
    <div class="min-w-0 flex-1">
      <h2 class="text-lg font-medium ellipsis">{{ title }}</h2>
      <p v-if="subtitle" class="mt-1 text-sm leading-[1.6] text-muted [overflow-wrap:anywhere]">
        {{ subtitle }}
      </p>
      <p v-if="meta" class="mt-0.5 text-xs text-faint">{{ meta }}</p>
    </div>
    <button v-if="playable" class="btn-primary" :disabled="loading" @click="emit('playAll')">
      <span v-if="loading" class="play-loading"><i /><i /><i /></span>
      <Icon v-else name="play" :size="14" />
      {{ loading ? "正在加载…" : "播放全部" }}
    </button>
  </header>
</template>
