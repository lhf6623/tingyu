<script setup lang="ts">
import WindowControls from "./WindowControls.vue";

/**
 * 无边框窗口的顶栏：一条可拖拽区 + 窗口按钮。
 *
 * 登录页和启动加载页没有自己的标题栏，用它保证窗口拖得动、关得掉。
 * 主界面的 TitleBar 自带搜索框，不复用这里。
 */
</script>

<template>
  <div
    class="absolute inset-x-0 top-0 z-[2] flex h-[var(--titlebar-h)] items-stretch justify-end"
    data-tauri-drag-region
  >
    <div class="h-full flex-1" data-tauri-drag-region />
    <WindowControls />
  </div>
</template>
