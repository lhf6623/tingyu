<script setup lang="ts">
import { computed } from "vue";
import Icon from "./Icon.vue";

/**
 * 列表行 / 队列行的封面：封面图、暗层、加载音条、均衡器和播放/暂停图标。
 *
 * 两部分原来各写一份，覆盖层和音条尺寸已经对不齐；这里统一成一套。
 * 放在外层 `group/cover` 按钮里面用——尺寸、title、点击与双击语义两边不一样，
 * 仍由各自的列表负责，组件只管封面这块画面。
 */
const props = withDefaults(
  defineProps<{
    coverUrl?: string;
    /** 是否是当前曲目（决定播放键常驻还是 hover 才出） */
    current?: boolean;
    /** 当前曲目是否在播（决定均衡器 / 暂停键） */
    playing?: boolean;
    /** 当前曲目是否在取流：压满暗层、音条替代播放键 */
    loading?: boolean;
  }>(),
  { coverUrl: undefined, current: false, playing: false, loading: false },
);

/** 播放中留一层薄暗；hover 或当前曲目暂停时压满。 */
const veilClass = computed(() => {
  if (props.loading) return "opacity-100";
  if (props.playing) return "opacity-35 group-hover:opacity-100";
  if (props.current) return "opacity-100";
  return "opacity-0 group-hover:opacity-100";
});

const playClass = computed(() => {
  if (props.current) return props.playing ? "opacity-0" : "opacity-100";
  return "opacity-0 group-hover:opacity-100";
});
</script>

<template>
  <img v-if="coverUrl" class="track-cover bg-surface" :src="coverUrl" alt="" loading="lazy" />
  <span v-else class="track-cover-placeholder">
    <Icon name="note" :size="15" />
  </span>

  <span
    class="pointer-events-none absolute inset-0 bg-veil transition-opacity duration-150"
    :class="veilClass"
  />

  <span v-if="loading" class="pointer-events-none absolute inset-0 flex items-center justify-center text-on-media">
    <span class="play-loading h-3"><i /><i /><i /></span>
  </span>
  <span
    v-else-if="playing"
    class="absolute inset-0 flex items-end justify-center gap-0.5 pb-2 group-hover:opacity-0"
  >
    <i class="eq-bar h-3 bg-on-media" />
    <i class="eq-bar h-2 bg-on-media" style="animation-delay: -0.55s" />
    <i class="eq-bar h-[10px] bg-on-media" style="animation-delay: -0.28s" />
  </span>

  <template v-if="!loading">
    <span
      class="pointer-events-none absolute inset-0 flex items-center justify-center text-on-media"
      :class="playClass"
    >
      <Icon name="play" :size="16" />
    </span>
    <span
      v-if="playing"
      class="pointer-events-none absolute inset-0 flex items-center justify-center text-on-media opacity-0 group-hover:opacity-100"
    >
      <Icon name="pause" :size="16" />
    </span>
  </template>
</template>
