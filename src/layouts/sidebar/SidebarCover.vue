<script setup lang="ts">
import Icon from "../../components/Icon.vue";

type PlaybackState = "" | "playing" | "paused";

withDefaults(
  defineProps<{
    coverUrl?: string;
    collapsed: boolean;
    state: PlaybackState;
    loading?: boolean;
  }>(),
  { loading: false },
);
</script>

<template>
  <!-- 只负责封面和播放状态：不挂点击，点封面会冒泡到整行去打开歌单。 -->
  <span
    class="relative block flex-none transition-[width,height] duration-200 ease-out"
    :class="collapsed ? 'h-7 w-7' : 'h-5 w-5'"
  >
    <img
      v-if="coverUrl"
      class="block h-full w-full rounded-xs bg-surface object-cover"
      :src="coverUrl"
      alt=""
      loading="lazy"
    />
    <span
      v-else
      class="flex h-full w-full items-center justify-center rounded-xs bg-surface text-faint"
    >
      <Icon name="note" :size="collapsed ? 14 : 12" />
    </span>

    <template v-if="state">
      <span class="pointer-events-none absolute inset-0 rounded-xs bg-veil" />
      <span
        v-if="loading"
        class="pointer-events-none absolute inset-0 flex items-center justify-center text-on-media"
      >
        <span class="play-loading h-2"><i /><i /><i /></span>
      </span>
      <span
        v-else-if="state === 'playing'"
        class="pointer-events-none absolute inset-0 flex items-end justify-center gap-0.5 pb-0.5"
      >
        <i class="eq-bar h-[7px] bg-on-media" />
        <i class="eq-bar h-[5px] bg-on-media" style="animation-delay: -0.55s" />
        <i class="eq-bar h-[6px] bg-on-media" style="animation-delay: -0.28s" />
      </span>
      <span
        v-else
        class="pointer-events-none absolute inset-0 flex items-center justify-center text-on-media"
      >
        <Icon name="play" :size="collapsed ? 10 : 9" />
      </span>
    </template>
  </span>
</template>
