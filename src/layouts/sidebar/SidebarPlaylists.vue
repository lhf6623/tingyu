<script setup lang="ts">
import { computed, onMounted, watch } from "vue";
import { useRoute, useRouter } from "vue-router";
import type { Playlist } from "../../api";
import { useCache } from "../../stores/useCache";
import { usePlayer } from "../../stores/usePlayer";
import { usePlaylists } from "../../stores/usePlaylists";
import Icon from "../../components/Icon.vue";
import ScrollArea from "../../components/ScrollArea.vue";
import SidebarCover from "./SidebarCover.vue";
import SidebarRailItem from "./SidebarRailItem.vue";

/**
 * 侧栏的「我的歌单」区：数据加载、分区标题、列表、空状态都在这里。
 * 展开时标题带刷新按钮；收起时保留同高的「歌单」小标题，列表不会上下跳。
 */
const props = defineProps<{ authenticated: boolean; collapsed: boolean }>();

const router = useRouter();
const route = useRoute();
const cache = useCache();
const player = usePlayer();
const { items: playlists, loading, load, ensure, reset } = usePlaylists();

const currentPlaylistId = computed(() =>
  route.name === "playlist" ? String(route.params.id ?? "") : "",
);

function playlistKey(playlist: Playlist) {
  return `${playlist.kind}:${playlist.id}`;
}

/** 三态："" 没在播 / "playing" 正在播 / "paused" 播的就是这个但暂停了。 */
function playbackOf(playlist: Playlist): "" | "playing" | "paused" {
  const source = player.state.source;
  if (source?.type !== "playlist" || source.id !== playlistKey(playlist)) return "";
  return player.state.playing ? "playing" : "paused";
}

function loadingOf(playlist: Playlist) {
  return player.isLoadingSource({ type: "playlist", id: playlistKey(playlist) });
}

function openPlaylist(playlist: Playlist) {
  void router.push({
    name: "playlist",
    params: { kind: playlist.kind, id: playlist.id },
  });
}

function refresh() {
  if (!props.authenticated || loading.value) return;
  void load(true);
}

// 设置页刷新 / 退出登录：歌单列表跟着缓存版本重新拉；会话清掉后不再请求。
watch(
  () => cache.version.value,
  () => {
    if (!props.authenticated) return;
    void load(true);
  },
);

watch(
  () => props.authenticated,
  (authenticated) => {
    if (authenticated) void ensure();
    else reset();
  },
);

onMounted(() => {
  if (props.authenticated) void ensure();
});
</script>

<template>
  <div
    v-if="!collapsed"
    class="flex flex-none items-center justify-between px-4.5 pt-4.5 pb-2 text-xs text-faint"
  >
    <span>我的歌单</span>
    <button
      class="-my-0.5 -mr-1 flex h-[18px] w-[18px] items-center justify-center rounded-sm text-faint enabled:hover:bg-panel enabled:hover:text-ink disabled:cursor-default disabled:opacity-40"
      :disabled="!authenticated || loading"
      title="刷新歌单"
      aria-label="刷新歌单"
      @click="refresh"
    >
      <Icon
        name="refresh"
        :size="13"
        :class="loading ? 'animate-[section-spin_0.8s_linear_infinite]' : ''"
      />
    </button>
  </div>
  <!-- 收起后保留同一高度：列表起点不变，同时和上面的导航分开。 -->
  <div
    v-else
    class="flex h-[42.5px] flex-none items-center justify-center text-xs tracking-[0.12em] text-faint"
    title="我的歌单"
  >
    歌单
  </div>

  <ScrollArea class="sa-grow">
    <div class="min-h-0 flex-1 overflow-y-auto pb-2">
      <!-- 选中只改标题颜色；播放/暂停只交给封面，标题不跟随播放状态变色。 -->
      <SidebarRailItem
        v-for="playlist in playlists"
        :key="playlist.id"
        variant="playlist"
        :collapsed="collapsed"
        :active="currentPlaylistId === playlist.id"
        :label="playlist.title"
        :title="playlist.title"
        @click="openPlaylist(playlist)"
      >
        <SidebarCover
          :cover-url="playlist.coverUrl"
          :collapsed="collapsed"
          :state="playbackOf(playlist)"
          :loading="loadingOf(playlist)"
        />
      </SidebarRailItem>

      <div
        v-if="!playlists.length"
        class="text-xs text-faint"
        :class="collapsed ? 'flex justify-center py-1.5' : 'px-4.5 py-1.5'"
      >
        <span
          v-if="collapsed"
          class="flex h-5 w-5 items-center justify-center"
          :title="authenticated ? (loading ? '加载中…' : '还没有歌单') : '登录后显示'"
        >
          <Icon
            :name="loading ? 'refresh' : 'note'"
            :size="14"
            :class="loading ? 'animate-[section-spin_0.8s_linear_infinite]' : ''"
          />
        </span>
        <template v-else>
          {{ authenticated ? (loading ? "加载中…" : "还没有歌单") : "登录后显示" }}
        </template>
      </div>
    </div>
  </ScrollArea>
</template>
