<script setup lang="ts">
import Icon from "./Icon.vue";
import type { Playlist } from "../api";

const props = withDefaults(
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

/**
 * 播放键有常态 / 播放中 / 取流中 / 忙四态。
 *
 * 类名必须互斥：同为普通工具类时，UnoCSS 按自己的规则顺序输出，
 * 不保证写在后面的类能覆盖前面的。所以底色、透明度、位移都只在命中的那一支里出现。
 */
function playClass(item: Playlist): string {
  const active = props.activeId === item.id;
  if (active && props.buffering) return "bg-accent opacity-100 translate-y-0 pointer-events-none";
  if (props.loadingId === item.id) {
    return `${active ? "bg-accent" : "bg-scrim"} opacity-50 pointer-events-none`;
  }
  if (active) return "bg-accent opacity-100 translate-y-0";
  return "bg-scrim opacity-0 translate-y-0.5 hover:bg-scrim-strong";
}
</script>

<template>
  <div v-if="!items.length" class="py-6 text-sm text-faint">{{ emptyText ?? "还没有歌单" }}</div>
  <div v-else class="grid grid-cols-[repeat(auto-fill,minmax(132px,1fr))] gap-x-3.5 gap-y-4">
    <button
      v-for="item in items"
      :key="item.id"
      class="group flex min-w-0 flex-col gap-1.5 text-left"
      @click="emit('select', item)"
    >
      <span class="relative block">
        <img
          v-if="item.coverUrl"
          class="block aspect-square w-full rounded-md bg-surface object-cover transition-opacity duration-150 group-hover:opacity-80"
          :src="item.coverUrl"
          alt=""
          loading="lazy"
        />
        <span
          v-else
          class="block aspect-square w-full rounded-md bg-surface transition-opacity duration-150 group-hover:opacity-80"
        />
        <!-- 卡片本身进详情，播放键单独浮在封面右下角，点它不跳页。 -->
        <span
          v-if="playable"
          class="absolute right-2 bottom-2 flex h-7 w-7 items-center justify-center rounded-full text-on-media transition-[opacity,transform,background-color] duration-150 group-hover:translate-y-0 group-hover:opacity-100 focus-visible:translate-y-0 focus-visible:opacity-100"
          :class="playClass(item)"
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
          <span v-if="activeId === item.id && buffering" class="play-loading h-3"><i /><i /><i /></span>
          <Icon v-else :name="activeId === item.id && playing ? 'pause' : 'play'" :size="14" />
        </span>
      </span>
      <span class="text-sm ellipsis">{{ item.title }}</span>
    </button>
  </div>
</template>
