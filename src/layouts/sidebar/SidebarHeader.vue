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
      class="select-none text-base font-semibold tracking-[0.08em] text-ink"
      data-tauri-drag-region
      >听屿</span
    >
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
