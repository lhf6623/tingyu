<script setup lang="ts">
import { computed } from "vue";

/**
 * 列表底部的续页状态位：加载中 / 失败重试。
 *
 * 触发翻页的是 ScrollArea 的 load-more，这里只显示状态；出不出由调用方的 v-if 决定。
 * 尺寸跟着列表密度走：普通列表 44px、搜索结果 48px、歌手页那张专辑提示用更小的字。
 */
const props = withDefaults(
  defineProps<{
    loading?: boolean;
    error?: boolean;
    loadingText?: string;
    retryText?: string;
    size?: "normal" | "tall" | "dense";
  }>(),
  {
    loading: false,
    error: false,
    loadingText: "加载中…",
    retryText: "加载失败，点击重试",
    size: "normal",
  },
);

const emit = defineEmits<{ retry: [] }>();

const sizeClass = computed(
  () =>
    ({
      normal: "min-h-[44px] text-sm",
      tall: "min-h-[48px] text-sm",
      dense: "min-h-[44px] text-xs",
    })[props.size],
);
</script>

<template>
  <div class="flex items-center justify-center text-faint" :class="sizeClass">
    <span v-if="loading">{{ loadingText }}</span>
    <button v-else-if="error" class="btn-ghost" @click="emit('retry')">{{ retryText }}</button>
  </div>
</template>
