<script setup lang="ts">
import { ref } from "vue";
import { useScroll } from "../composables/useScroll";

/**
 * 每个页面实例自己的滚动容器。
 * App.vue 用「路由名 + 内容 id」作 key，不同内容拿到不同实例，滚动条互不干扰；
 * 同一 key 回退时 KeepAlive 恢复原 DOM，scrollTop 自然保留。
 */
const pane = ref<HTMLElement | null>(null);
const { usePane } = useScroll();
usePane(() => pane.value);
</script>

<template>
  <div ref="pane" class="scroll-pane"><slot /></div>
</template>

<style scoped>
.scroll-pane {
  height: 100%;
  min-height: 0;
  overflow-y: auto;
  /* 从原 .main 搬过来：滚动条现在属于每个页面，内边距也得跟着进容器。 */
  padding: 20px 24px 0;
}
</style>
