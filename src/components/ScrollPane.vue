<script setup lang="ts">
/**
 * 每个页面实例自己的滚动容器。
 * App.vue 用「缓存版本 + 完整 URL」作 key，不同内容拿到不同实例，滚动条互不干扰；
 * 同一 key 回退时 KeepAlive 恢复原 DOM，scrollTop 自然保留——不需要额外的句柄登记。
 */
</script>

<template>
  <div class="scroll-pane"><slot /></div>
</template>

<style scoped>
.scroll-pane {
  height: 100%;
  min-height: 0;
  overflow-y: auto;
  padding: 20px 24px 0;
}
</style>
