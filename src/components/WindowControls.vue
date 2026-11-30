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
  <div class="win-controls">
    <button class="ctl" title="最小化" @click="minimize">
      <Icon name="win-min" :size="20" />
    </button>
    <button class="ctl" :title="maximized ? '还原' : '最大化'" @click="toggleMaximize">
      <Icon :name="maximized ? 'win-restore' : 'win-max'" :size="20" />
    </button>
    <button class="ctl" title="关闭" @click="close">
      <Icon name="close" :size="20" />
    </button>
  </div>
</template>

<style scoped>
.win-controls {
  display: flex;
  align-items: center;
  gap: 2px;
  flex: none;
  padding-right: 12px;
}

.ctl {
  display: flex;
  align-items: center;
  justify-content: center;
  width: 34px;
  height: 34px;
  border-radius: var(--r-sm);
  color: var(--muted);
}

/* hover 不铺底色，只把图标染成当前强调色；图标是 currentColor，跟着 color 走。 */
.ctl:hover {
  color: var(--accent);
}
</style>
