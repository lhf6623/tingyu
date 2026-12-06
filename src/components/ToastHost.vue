<script setup lang="ts">
import { useToast } from "../stores/useToast";

/** 全局提示层：挂在应用根上，登录门和主界面共用同一份 toast 队列。 */
const { toasts } = useToast();
</script>

<template>
  <div
    class="pointer-events-none fixed bottom-[calc(var(--player-h)+16px)] left-1/2 z-20 flex -translate-x-1/2 flex-col items-center gap-2"
  >
    <div
      v-for="item in toasts"
      :key="item.id"
      class="max-w-[60vw] rounded-md bg-panel px-3.5 py-1.5 text-sm shadow-pop"
      :class="item.bad ? 'text-danger' : 'text-muted'"
    >
      {{ item.text }}
    </div>
  </div>
</template>
