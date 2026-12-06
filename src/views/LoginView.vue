<script setup lang="ts">
import Icon from "../components/Icon.vue";
import WindowBar from "../components/WindowBar.vue";
import { useAuth } from "../stores/useAuth";
import ScrollArea from "../components/ScrollArea.vue";

/** 全屏登录门：没有会话时它是唯一的路由页，主界面整层都不挂载。 */
const { loggingIn, loginError, login } = useAuth();
</script>

<template>
  <ScrollArea class="sa-page">
    <div class="relative flex h-full w-full items-center justify-center overflow-hidden bg-shell" data-tauri-drag-region>
      <!-- 无边框窗口没有原生标题栏：窗口控制得自己带，否则关不掉也拖不动。 -->
      <WindowBar />

      <div
        class="w-[420px] max-w-[calc(100vw-48px)] rounded-xl bg-panel px-11 pb-[34px] pt-12 text-center shadow-stage"
      >
        <!-- 唱片 + 海浪：音乐小岛的品牌标记，手写 SVG，不引入素材 -->
        <div class="mb-3.5 flex justify-center text-accent">
          <svg width="60" height="60" viewBox="0 0 64 64" fill="none" aria-hidden="true">
            <circle cx="32" cy="28" r="17" stroke="currentColor" stroke-width="2.4" />
            <circle cx="32" cy="28" r="5.5" fill="currentColor" />
            <path
              d="M8 51q6-4 12 0t12 0 12 0 12 0"
              stroke="currentColor"
              stroke-width="2.4"
              stroke-linecap="round"
            />
          </svg>
        </div>

        <h1 class="text-3xl font-semibold tracking-[5px] [text-indent:5px]">听屿</h1>
        <p class="mt-[7px] text-sm tracking-[1px] text-faint">一座只放你自己音乐的小岛</p>

        <div class="mx-auto mt-6 h-[3px] w-[26px] rounded-[2px] bg-accent opacity-75" />
        <p class="mt-5 text-base leading-[1.7] text-muted">扫码登录，收听你已有权益的音乐。</p>

        <ul class="mb-[30px] mt-6 flex list-none flex-col gap-3 text-left">
          <li class="flex items-center gap-2.5 text-sm text-muted">
            <Icon class="flex-none text-accent" name="spark" :size="15" />
            <span>官方扫码授权，不接触你的密码</span>
          </li>
          <li class="flex items-center gap-2.5 text-sm text-muted">
            <Icon class="flex-none text-accent" name="note" :size="15" />
            <span>只在本机保存最小音乐会话</span>
          </li>
          <li class="flex items-center gap-2.5 text-sm text-muted">
            <Icon class="flex-none text-accent" name="heart" :size="15" />
            <span>不下载、不解密、不转码</span>
          </li>
        </ul>

        <button
          class="flex h-[42px] w-full items-center justify-center gap-2 rounded-md bg-ink text-base text-panel transition-opacity enabled:hover:opacity-85 disabled:cursor-default disabled:opacity-50"
          :disabled="loggingIn"
          @click="login()"
        >
          <Icon name="spark" :size="16" />
          {{ loggingIn ? "等待授权…" : "扫码登录" }}
        </button>

        <p v-if="loginError" class="mt-3.5 text-sm leading-normal text-danger">{{ loginError }}</p>

        <p class="mt-[22px] text-xs leading-[1.6] text-faint">登录即表示你确认仅播放本人账号已有权益的音频</p>
      </div>
    </div>
  </ScrollArea>
</template>
