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
  <div class="boot" data-tauri-drag-region>
    <WindowBar />

    <div class="mark" role="status" aria-live="polite">
      <svg width="64" height="64" viewBox="0 0 64 64" fill="none" aria-hidden="true">
        <circle class="disc" cx="32" cy="28" r="17" />
        <circle class="spindle" cx="32" cy="28" r="5.5" />
        <path class="wave" d="M8 51q6-4 12 0t12 0 12 0 12 0" />
      </svg>
      <p class="label">正在检查登录状态…</p>
      <div class="track" aria-hidden="true"><span class="bar" /></div>
    </div>
  </div>
</template>

<style scoped>
/* 盖住整窗（含播放栏、队列、歌词层），会话判定完淡出 */
.boot {
  position: fixed;
  inset: 0;
  z-index: 60;
  display: flex;
  align-items: center;
  justify-content: center;
  /* fixed 元素不受 #app 的 overflow 裁剪，得自己画圆角，否则四角盖住窗口圆角 */
  border-radius: var(--win-radius);
  overflow: hidden;
  background: var(--base);
  color: var(--accent);
}

.mark {
  display: flex;
  flex-direction: column;
  align-items: center;
  gap: 14px;
}

.disc {
  fill: none;
  stroke: currentColor;
  stroke-width: 2.4;
}

.spindle {
  fill: currentColor;
}

.wave {
  stroke: currentColor;
  stroke-width: 2.4;
  stroke-linecap: round;
}

.label {
  font-size: var(--fs-sm);
  letter-spacing: 1px;
  color: var(--faint);
}

/* 不定长进度条：轨道用「填充物」那一档色，动条走强调色 */
.track {
  width: 104px;
  height: 2px;
  border-radius: 2px;
  overflow: hidden;
  background: var(--line-strong);
}

.bar {
  display: block;
  width: 40%;
  height: 100%;
  border-radius: 2px;
  background: var(--accent);
  animation: boot-sweep 1.15s ease-in-out infinite;
}

@keyframes boot-sweep {
  from {
    transform: translateX(-100%);
  }
  to {
    transform: translateX(250%);
  }
}

/* 关掉动效偏好就停在起点，不至于一片空白 */
@media (prefers-reduced-motion: reduce) {
  .bar {
    animation: none;
  }
}
</style>
