<script setup lang="ts">
import { computed, ref, watch } from "vue";
import { useRouter } from "vue-router";
import { useDismiss } from "../../composables/useDismiss";
import Icon from "../../components/Icon.vue";

/**
 * 侧栏底部：只剩一个账号按钮（展开是「人像图标 + 账号名」，收起只剩图标）。
 * 会话里没有头像，这里用统一的 person 图标占位，不再从尾号里取两个字假装头像。
 * 设置入口收进账号菜单里，底部不再单摆一个设置按钮——展开 / 收起因此只是
 * 同一个按钮的宽度变化，不用再排横竖两种排布。
 * 菜单在收起时从栏的右侧弹出，避免被 40px 的轨道裁掉。
 * 底部内边距也放在这里，菜单的定位以整个底部区为锚点。
 */
const props = defineProps<{
  authenticated: boolean;
  accountLabel?: string;
  expireTime?: string;
  collapsed: boolean;
}>();

const emit = defineEmits<{ logout: []; relogin: [] }>();

const router = useRouter();
const menuOpen = ref(false);
const rootRef = ref<HTMLElement | null>(null);

useDismiss(
  rootRef,
  () => {
    menuOpen.value = false;
  },
  { event: "click", capture: false },
);

const expireText = computed(() => {
  const raw = props.expireTime;
  if (!raw || raw.length < 8) return "未知";
  return `${raw.slice(0, 4)}-${raw.slice(4, 6)}-${raw.slice(6, 8)}`;
});

const accountText = computed(() =>
  props.authenticated ? props.accountLabel ?? "已登录" : "未登录",
);

function openSettings() {
  menuOpen.value = false;
  void router.push({ name: "settings" });
}

// 收起时菜单会从「向上弹」变成「向右弹」，开着切形态会跳位，直接关掉。
watch(
  () => props.collapsed,
  () => {
    menuOpen.value = false;
  },
);
</script>

<template>
  <div
    ref="rootRef"
    class="relative flex flex-none pb-2.5"
    :class="collapsed ? 'justify-center pt-2.5' : 'px-2 pt-2.5'"
  >
    <button
      class="flex items-center rounded-md text-left hover:bg-panel"
      :class="
        collapsed
          ? 'h-9 w-9 flex-none justify-center p-0'
          : 'h-9 min-w-0 flex-1 gap-2 px-2.5'
      "
      :title="collapsed ? accountText : undefined"
      :aria-label="accountText"
      @click.stop="menuOpen = !menuOpen"
    >
      <span
        class="flex h-[22px] w-[22px] flex-none items-center justify-center rounded-full bg-ink text-panel"
      >
        <Icon name="person" :size="14" />
      </span>
      <span v-if="!collapsed" class="min-w-0 text-xs text-muted ellipsis">{{ accountText }}</span>
    </button>

    <div
      v-if="menuOpen"
      class="absolute z-30 flex flex-col gap-0.5 rounded-lg bg-panel p-2.5 shadow-pop"
      :class="
        collapsed
          ? 'bottom-2.5 left-[calc(100%_+_8px)] w-[220px]'
          : 'bottom-[54px] left-2 right-2'
      "
    >
      <div class="mb-1 flex flex-col gap-1.5 px-1 pt-0.5 pb-2">
        <div class="flex items-center gap-2">
          <span
            class="flex h-[30px] w-[30px] flex-none items-center justify-center rounded-full bg-ink text-panel"
          >
            <Icon name="person" :size="17" />
          </span>
          <span class="min-w-0 text-sm font-medium ellipsis">{{ accountText }}</span>
        </div>
        <span class="text-xs text-faint ellipsis">音乐会话到期 {{ expireText }}</span>
      </div>
      <button
        class="rounded-sm p-1.5 text-left text-sm text-ink hover:bg-surface"
        @click="openSettings"
      >
        设置
      </button>
      <div class="my-1 h-px flex-none bg-[color-mix(in_srgb,var(--text)_8%,transparent)]" />
      <button
        v-if="authenticated"
        class="rounded-sm p-1.5 text-left text-sm text-ink hover:bg-surface"
        @click="menuOpen = false; emit('relogin')"
      >
        重新登录
      </button>
      <button
        v-if="authenticated"
        class="rounded-sm p-1.5 text-left text-sm text-danger hover:bg-surface"
        @click="menuOpen = false; emit('logout')"
      >
        退出登录
      </button>
      <button
        v-else
        class="rounded-sm p-1.5 text-left text-sm text-ink hover:bg-surface"
        @click="menuOpen = false; emit('relogin')"
      >
        扫码登录
      </button>
    </div>
  </div>
</template>
