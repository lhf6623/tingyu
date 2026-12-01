<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, shallowRef } from "vue";
import BootScreen from "./components/BootScreen.vue";
import ToastHost from "./components/ToastHost.vue";
import { useAuth } from "./composables/useAuth";

/**
 * 应用根：路由出口 + 提示层 + 启动加载页。
 *
 * 启动流程：加载动画盖住窗口 → 确认会话（路由守卫 await 的是同一个 Promise）→
 * 有会话进内容页，没有就落到 /login。这里不判断登录态，只管加载页什么时候撤。
 */
const BOOT_MIN_MS = 420;

const { checking, ensureLoaded } = useAuth();
const minElapsed = shallowRef(false);
let holdTimer: number | undefined;

// 启动即确认会话；首屏导航的守卫 await 的是同一个 Promise。
void ensureLoaded();

onMounted(() => {
  // 本地会话检查通常只有几毫秒，不兜底的话加载动画只会闪一下，更像卡了一下。
  holdTimer = window.setTimeout(() => (minElapsed.value = true), BOOT_MIN_MS);
});

onBeforeUnmount(() => window.clearTimeout(holdTimer));

/** 会话已确认，且加载动画至少露过脸——两条都满足才撤。 */
const booting = computed(() => checking.value || !minElapsed.value);
</script>

<template>
  <!-- 内容页先挂载（数据在加载页底下先拉起来），加载页淡出时直接露出成品 -->
  <RouterView />
  <ToastHost />
  <Transition name="boot">
    <BootScreen v-if="booting" />
  </Transition>
</template>

<style scoped>
.boot-leave-active {
  transition: opacity 0.2s ease;
  /* 淡出期间别再挡住底下已经能用的界面 */
  pointer-events: none;
}

.boot-leave-to {
  opacity: 0;
}
</style>
