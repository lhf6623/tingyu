<script setup lang="ts">
import Icon from "../../components/Icon.vue";

defineProps<{ collapsed: boolean }>();
const emit = defineEmits<{ toggle: [] }>();
</script>

<template>
  <div
    class="flex h-[38px] flex-none items-center"
    :class="collapsed ? 'pl-0 pr-2' : 'pl-4.5 pr-2'"
    data-tauri-drag-region
  >
    <span
      v-if="!collapsed"
      class="flex min-w-0 items-center gap-2"
      data-tauri-drag-region
    >
      <!-- 唱片 + 海浪：和登录页那枚 64 网格标记同一套形，缩成 20 的导航版。
           标记落在导航图标那一列，字头与导航文字对齐，收起时不占位置。 -->
      <svg
        class="pointer-events-none h-5 w-5 flex-none text-accent"
        viewBox="0 0 24 24"
        fill="none"
        aria-hidden="true"
      >
        <circle cx="12" cy="10.5" r="6.2" stroke="currentColor" stroke-width="2" />
        <circle cx="12" cy="10.5" r="2" fill="currentColor" />
        <path
          d="M3.2 19.2q2.2-1.5 4.4 0t4.4 0 4.4 0 4.4 0"
          stroke="currentColor"
          stroke-width="1.9"
          stroke-linecap="round"
        />
      </svg>
      <span
        class="select-none whitespace-nowrap text-[17px] font-semibold tracking-[0.12em] text-ink"
        data-tauri-drag-region
        >听屿</span
      >
    </span>
    <button
      class="ml-auto flex h-6 w-6 flex-none items-center justify-center rounded-sm text-muted hover:bg-panel hover:text-ink"
      :title="collapsed ? '展开侧栏 (Ctrl+B)' : '收起侧栏 (Ctrl+B)'"
      :aria-label="collapsed ? '展开侧栏' : '收起侧栏'"
      :aria-expanded="!collapsed"
      @click="emit('toggle')"
    >
      <Icon
        :name="collapsed ? 'sidebar-expand' : 'sidebar-collapse'"
        :size="collapsed ? 16 : 15"
      />
    </button>
  </div>
</template>
