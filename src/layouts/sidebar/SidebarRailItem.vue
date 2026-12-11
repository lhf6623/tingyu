<script setup lang="ts">
import { computed } from "vue";

/**
 * 侧栏的通用行：导航项和歌单行共用一个按钮壳。
 *
 * 选中只改文字 / 图标颜色（强调色），不铺白色底；悬停时未选中项从
 * 弱化色变成正文色。收起时文字宽度归零，只留图标或封面。
 * 导航项和歌单的差异（行高、字号、收起时图标的位置）由 variant 决定。
 */
const props = defineProps<{
  variant: "nav" | "playlist";
  collapsed: boolean;
  active: boolean;
  label: string;
  title?: string;
}>();

const emit = defineEmits<{ click: [] }>();

const isNav = computed(() => props.variant === "nav");

const rowClass = computed(() => [
  "group relative flex flex-none items-center overflow-hidden text-left transition-colors",
  props.collapsed ? "mx-1.5 w-[calc(100%-12px)]" : "mx-2 w-[calc(100%-16px)]",
  isNav.value ? "h-9 gap-2.5 rounded-md px-2.5 text-base" : "h-8 gap-2 rounded-sm text-sm",
  !isNav.value && props.collapsed ? "px-0 py-0.5" : "",
  !isNav.value && !props.collapsed ? "px-2.5 py-1.5" : "",
  props.active ? "text-accent" : "text-muted group-hover:text-ink",
]);

/** 导航收起后图标单独居中；歌单封面一直留在行内，由行内边距定位。 */
const leadingClass = computed(() => [
  "flex flex-none items-center justify-center",
  isNav.value && props.collapsed
    ? "absolute left-1/2 top-1/2 z-10 h-7 w-7 -translate-x-1/2 -translate-y-1/2"
    : "relative z-10",
]);

const labelClass = computed(() => [
  "relative z-10 min-w-0 ellipsis",
  props.collapsed ? "w-0" : "",
]);
</script>

<template>
  <button
    type="button"
    :class="rowClass"
    :title="title"
    :aria-current="active ? 'page' : undefined"
    @click="emit('click')"
  >
    <span :class="leadingClass">
      <slot />
    </span>
    <span :class="labelClass">{{ label }}</span>
  </button>
</template>
