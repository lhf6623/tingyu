<script setup lang="ts">
import WindowBar from "./WindowBar.vue";

/**
 * 启动加载页：确认会话的这几百毫秒盖住窗口。
 *
 * 品牌标记和登录页同一个（唱片 + 海浪），下面是一条来回扫的进度条做加载指示。
 * 它不负责跳转——会话判定完由路由守卫把人送到内容页或登录页。
 */
</script>

<template>
  <div
    class="fixed inset-0 z-[60] flex items-center justify-center overflow-hidden rounded-[var(--win-radius)] bg-shell text-accent"
    data-tauri-drag-region
  >
    <WindowBar />

    <div class="flex flex-col items-center gap-3.5" role="status" aria-live="polite">
      <svg width="64" height="64" viewBox="0 0 64 64" fill="none" aria-hidden="true">
        <circle class="fill-none stroke-current [stroke-width:2.4]" cx="32" cy="28" r="17" />
        <circle class="fill-current" cx="32" cy="28" r="5.5" />
        <path
          class="stroke-current [stroke-width:2.4] [stroke-linecap:round]"
          d="M8 51q6-4 12 0t12 0 12 0 12 0"
        />
      </svg>
      <p class="text-sm tracking-[1px] text-faint">正在检查登录状态…</p>
      <div class="h-0.5 w-[104px] overflow-hidden rounded-[2px] bg-line" aria-hidden="true">
        <span
          class="block h-full w-[40%] rounded-[2px] bg-accent animate-[boot-sweep_1.15s_ease-in-out_infinite] motion-reduce:animate-none"
        />
      </div>
    </div>
  </div>
</template>
