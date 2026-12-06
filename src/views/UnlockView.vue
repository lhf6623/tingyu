<script setup lang="ts">
import { computed } from "vue";
import { useRouter } from "vue-router";
import Icon from "../components/Icon.vue";
import ScrollArea from "../components/ScrollArea.vue";
import WindowBar from "../components/WindowBar.vue";
import { useAuth } from "../stores/useAuth";

/**
 * 应用内授权页：本机有保存的会话，但当前构建还没拿到系统钥匙串授权。
 * 页面本身不碰钥匙串；只有用户点「授权并登录」才调用 restore_session，
 * 由 macOS 弹出系统授权框。已授权（scope 一致）的启动不会走到这里。
 */
const router = useRouter();
const {
  restoring,
  restoreError,
  hasSavedSession,
  accountLabel,
  expireTime,
  restore,
  forgetSavedSession,
} = useAuth();

const expireText = computed(() => {
  const raw = expireTime.value;
  if (!raw || raw.length < 8) return "";
  return `${raw.slice(0, 4)}-${raw.slice(4, 6)}-${raw.slice(6, 8)}`;
});

async function authorize() {
  if (restoring.value) return;
  if (await restore()) {
    await router.replace({ name: "discover" });
    return;
  }
  // 钥匙串条目已经不存在：回登录页重新扫码，别把用户留在授权页空转。
  if (!hasSavedSession.value) await router.replace({ name: "login" });
}
</script>

<template>
  <ScrollArea class="sa-page">
    <div
      class="relative flex h-full w-full items-center justify-center overflow-hidden bg-shell"
      data-tauri-drag-region
    >
      <!-- 无边框窗口没有原生标题栏：授权页也要能拖、能关。 -->
      <WindowBar />

      <div
        class="w-[440px] max-w-[calc(100vw-48px)] rounded-xl bg-panel px-11 pb-[34px] pt-11 text-center shadow-stage"
      >
        <div class="mb-4 flex justify-center">
          <span class="flex h-[58px] w-[58px] items-center justify-center rounded-full bg-surface text-accent">
            <Icon name="key" :size="27" />
          </span>
        </div>

        <h1 class="text-2xl font-semibold tracking-[1px]">需要一次授权</h1>
        <p class="mt-2.5 text-sm leading-[1.75] text-muted">
          听屿在本机保存了登录会话。读取它需要访问系统凭据，
          <br class="hidden [@media(min-width:420px)]:block" />
          点击后系统会弹一次授权框（macOS 为钥匙串授权）。
        </p>

        <div class="mx-auto mt-5 rounded-lg bg-surface px-4 py-3 text-left">
          <div class="flex items-center justify-between gap-4 py-0.5">
            <span class="text-sm text-faint">已保存的会话</span>
            <span class="text-sm">{{ accountLabel ?? "本机音乐会话" }}</span>
          </div>
          <div v-if="expireText" class="flex items-center justify-between gap-4 py-0.5">
            <span class="text-sm text-faint">有效期至</span>
            <span class="text-sm">{{ expireText }}</span>
          </div>
        </div>

        <p class="mt-4 text-xs leading-[1.7] text-faint">
          只读取听屿自己保存的音乐会话，不会读取钥匙串里的其他项目。
        </p>

        <button
          class="mt-5 flex h-[42px] w-full items-center justify-center gap-2 rounded-md bg-ink text-base text-panel transition-opacity enabled:hover:opacity-85 disabled:cursor-default disabled:opacity-50"
          :disabled="restoring"
          @click="authorize"
        >
          <Icon name="key" :size="16" />
          {{ restoring ? "等待系统授权…" : "授权并登录" }}
        </button>

        <p v-if="restoreError" class="mt-3.5 text-sm leading-normal text-danger">{{ restoreError }}</p>

        <p class="mt-4 text-xs leading-[1.7] text-faint">
          建议选「始终允许」，同一构建后续不再询问；取消后可重试。
        </p>

        <button
          class="mt-3 text-sm text-muted underline-offset-4 transition-colors hover:text-ink hover:underline disabled:cursor-default disabled:opacity-40 disabled:hover:text-muted disabled:hover:no-underline"
          :disabled="restoring"
          @click="forgetSavedSession"
        >
          改用扫码登录
        </button>
      </div>
    </div>
  </ScrollArea>
</template>
