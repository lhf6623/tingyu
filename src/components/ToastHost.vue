<script setup lang="ts">
import { useToast } from "../composables/useToast";

/** 全局提示层：挂在应用根上，登录门和主界面共用同一份 toast 队列。 */
const { toasts } = useToast();
</script>

<template>
  <div class="toasts">
    <div v-for="item in toasts" :key="item.id" class="toast" :class="{ bad: item.bad }">
      {{ item.text }}
    </div>
  </div>
</template>

<style scoped>
.toasts {
  position: fixed;
  left: 50%;
  bottom: calc(var(--player-h) + 16px);
  transform: translateX(-50%);
  display: flex;
  flex-direction: column;
  gap: 8px;
  align-items: center;
  pointer-events: none;
  z-index: 20;
}

.toast {
  font-size: 12px;
  color: var(--muted);
  background: var(--bg);
  box-shadow: var(--pop-shadow);
  border-radius: var(--r-md);
  padding: 6px 14px;
  max-width: 60vw;
}

.toast.bad {
  color: var(--danger);
}
</style>
