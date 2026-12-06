<script setup lang="ts">
import Icon from "./Icon.vue";
import { useWindowControls } from "../composables/useWindowControls";

/**
 * 无边框窗口的最小化 / 最大化 / 关闭按钮。
 *
 * 标题栏、歌词覆盖层、登录页三处共用，样式只在组件里写一份，
 * 避免改一处漏两处；最大化状态也从同一个 composable 取，图标不会不一致。
 */
const { maximized, minimize, toggleMaximize, close } = useWindowControls();
</script>

<template>
  <div class="flex flex-none items-center gap-0.5 pr-3">
    <button
      class="flex h-[34px] w-[34px] items-center justify-center rounded-sm text-muted hover:text-accent"
      title="最小化"
      @click="minimize"
    >
      <Icon name="win-min" :size="20" />
    </button>
    <button
      class="flex h-[34px] w-[34px] items-center justify-center rounded-sm text-muted hover:text-accent"
      :title="maximized ? '还原' : '最大化'"
      @click="toggleMaximize"
    >
      <Icon :name="maximized ? 'win-restore' : 'win-max'" :size="20" />
    </button>
    <button
      class="flex h-[34px] w-[34px] items-center justify-center rounded-sm text-muted hover:text-accent"
      title="关闭"
      @click="close"
    >
      <Icon name="close" :size="20" />
    </button>
  </div>
</template>
