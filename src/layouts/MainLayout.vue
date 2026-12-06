<script setup lang="ts">
import { listen } from "@tauri-apps/api/event";
import { computed, onBeforeUnmount, onMounted, watch } from "vue";
import { useRoute } from "vue-router";
import LyricsOverlay from "../components/LyricsOverlay.vue";
import MiniPlayer from "../components/MiniPlayer.vue";
import PlayerBar from "../components/PlayerBar.vue";
import QueuePane from "../components/QueuePane.vue";
import SideBar from "../components/SideBar.vue";
import TitleBar from "../components/TitleBar.vue";
import { useAuth } from "../stores/useAuth";
import { useCache } from "../stores/useCache";
import { useMini } from "../stores/useMini";
import { usePlayer } from "../stores/usePlayer";
import { usePlaybackShortcuts } from "../composables/usePlaybackShortcuts";

/**
 * 已登录的主界面外壳。
 *
 * 路由表把它挂在所有业务页面的父级上：侧栏、标题栏、播放栏、歌词层常驻，
 * 换页面只换 <RouterView> 里那一块，外壳不重建。
 * 未登录时整个外壳不存在（守卫拦去 /login），所以这里默认会话是有效的。
 */
const route = useRoute();
const { isAuthenticated, accountLabel, expireTime, logout, relogin } = useAuth();
const { version } = useCache();
const player = usePlayer();
const { state } = player;
const { isMini, enter: enterMiniMode, exit: exitMiniMode } = useMini();

// 迷你条没有歌词页的位置：进来时收起，退出迷你也不会突然盖回来。
watch(isMini, (on) => {
  if (on) player.closeLyrics();
});

/**
 * 托盘菜单的「显示主窗口 / 显示迷你窗口」。
 * 两个菜单项对应同一个窗口的两种形态：这里只切形态，真正的 show/聚焦由 Rust
 * 在等尺寸切完之后执行，避免先闪一下旧尺寸。
 */
let unlistenTrayWindow: (() => void) | undefined;

onMounted(async () => {
  try {
    unlistenTrayWindow = await listen<string>("tray-window", (event) => {
      if (event.payload === "mini") void enterMiniMode();
      else void exitMiniMode();
    });
  } catch {
    // 浏览器预览没有事件总线：托盘菜单本来也用不了。
  }
});

onBeforeUnmount(() => {
  unlistenTrayWindow?.();
  unlistenTrayWindow = undefined;
});

// 快捷键与托盘事件的接线跟着主界面走：登录页上没有它，看不见的播放器不会被驱动。
usePlaybackShortcuts();

const queueVisible = computed(() => state.queueOpen && !state.lyricsOpen);

// 一个 URL 一个页面实例：歌单 A 和 B、不同歌手各占一份 KeepAlive 缓存，
// 页面自己就是滚动容器，滚动位置跟着实例走，不再需要「复用实例 + watch props 重载」那套补丁。
// version 一变（登录 / 退出 / 设置页刷新）所有 key 全变，下次进入重新拉数据。
const paneKey = computed(() => `${version.value}:${route.fullPath}`);
</script>

<template>
  <div class="app">
    <SideBar
      :authenticated="isAuthenticated"
      :account-label="accountLabel"
      :expire-time="expireTime"
      @logout="logout"
      @relogin="relogin"
    />

    <!-- 右侧整块是浮在底层之上的「第二层」，四边留白 + 圆角 + 投影做出视觉差 -->
    <div class="stage">
      <TitleBar />

      <main class="main">
        <RouterView v-slot="{ Component }">
          <KeepAlive :max="20">
            <component :is="Component" :key="paneKey" />
          </KeepAlive>
        </RouterView>
      </main>

      <PlayerBar />
      <QueuePane v-if="queueVisible" />
    </div>

    <LyricsOverlay v-if="!isMini" />
  </div>

  <!-- 和歌词页同一层：整窗浮层，自己带窗口级操作，不挤占外壳布局 -->
  <MiniPlayer />
</template>

<style scoped>
/* 整窗是底层：左侧导航直接坐在这层色上；右侧 stage 与它之间留 10px 沟，
 * 让投影和圆角有地方落，形成「左在后、右在前」的层次。 */
.app {
  height: 100%;
  display: grid;
  grid-template-columns: var(--nav-w) minmax(0, 1fr);
  grid-template-rows: minmax(0, 1fr);
  column-gap: 10px;
  padding: 10px 10px 10px 0;
  background: var(--base);
}

.stage {
  grid-column: 2;
  grid-row: 1;
  min-width: 0;
  min-height: 0;
  display: flex;
  flex-direction: column;
  position: relative;
  overflow: hidden;
  background: var(--bg);
  border-radius: var(--r-xl);
  box-shadow: var(--stage-shadow);
}

/* 标题栏与播放栏之间就是路由出口；页面自己滚动，这里只负责占满剩余高度。 */
.main {
  flex: 1;
  min-width: 0;
  min-height: 0;
}
</style>
