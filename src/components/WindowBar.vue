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
  <div class="winbar" data-tauri-drag-region>
    <div class="drag" data-tauri-drag-region />
    <WindowControls />
  </div>
</template>

<style scoped>
/* 位置对齐主界面标题栏，窗口按钮落点前后一致 */
.winbar {
  position: absolute;
  top: 0;
  left: 0;
  right: 0;
  height: var(--titlebar-h);
  display: flex;
  align-items: stretch;
  justify-content: flex-end;
  z-index: 2;
}

.drag {
  flex: 1;
  height: 100%;
}
</style>
