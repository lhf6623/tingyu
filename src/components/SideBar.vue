<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, ref, watch } from "vue";
import { useRoute, useRouter } from "vue-router";
import Icon from "./Icon.vue";
import type { Playlist } from "../api";
import { useCache } from "../stores/useCache";
import { usePlayer } from "../stores/usePlayer";
import { usePlaylists } from "../stores/usePlaylists";
import ScrollArea from "./ScrollArea.vue";

const props = defineProps<{
  authenticated: boolean;
  accountLabel?: string;
  expireTime?: string;
}>();

const emit = defineEmits<{ logout: []; relogin: [] }>();

const router = useRouter();
const route = useRoute();
const cache = useCache();
const player = usePlayer();
// 歌单数据在模块级 store 里，侧栏卸载重建（进/出歌词页）不会重新请求。
const {
  items: playlists,
  loading: playlistsLoading,
  load: loadPlaylists,
  ensure: ensurePlaylists,
  reset: resetPlaylists,
} = usePlaylists();
const menuOpen = ref(false);
const rootRef = ref<HTMLElement | null>(null);

type RootTab = "discover" | "favorites" | "history";

const items: { name: RootTab; label: string; icon: string }[] = [
  { name: "discover", label: "发现", icon: "spark" },
  { name: "favorites", label: "我的收藏", icon: "heart" },
  { name: "history", label: "播放记录", icon: "clock" },
];

// 详情页不属于任何主栏目，侧栏不高亮，避免看起来像跳到了「我的收藏」。
const active = computed(() => String(route.name ?? ""));

const currentPlaylistId = computed(() =>
  route.name === "playlist" ? String(route.params.id ?? "") : "",
);

const initial = computed(() => {
  const tail = (props.accountLabel ?? "").replace(/[^0-9A-Za-z]/g, "").slice(-2);
  return tail || "音";
});

const expireText = computed(() => {
  const raw = props.expireTime;
  if (!raw || raw.length < 8) return "未知";
  return `${raw.slice(0, 4)}-${raw.slice(4, 6)}-${raw.slice(6, 8)}`;
});

function select(name: RootTab) {
  // 点当前栏目不压历史：vue-router 对同一地址本来就忽略，这里提前挡一下省一次导航。
  if (route.name !== name) void router.push({ name });
}

function openPlaylist(playlist: Playlist) {
  void router.push({
    name: "playlist",
    params: { kind: playlist.kind, id: playlist.id },
  });
}

/** 和播放器记录来源的格式一致：kind:id（自建与公开歌单的 id 可能重号）。 */
function playlistKey(playlist: Playlist) {
  return `${playlist.kind}:${playlist.id}`;
}

/** 三态："" 没在播 / "playing" 正在播 / "paused" 播的就是这个但暂停了。 */
function playbackOf(playlist: Playlist): "" | "playing" | "paused" {
  const source = player.state.source;
  if (source?.type !== "playlist" || source.id !== playlistKey(playlist)) return "";
  return player.state.playing ? "playing" : "paused";
}

/** 这张歌单的队列正在取流：封面换成音条，不显示播放/暂停。 */
function loadingOf(playlist: Playlist): boolean {
  return player.isLoadingSource({ type: "playlist", id: playlistKey(playlist) });
}

/** 封面点击：正在播的那张切暂停/继续，其余点封面等同点整行进歌单。 */
function onCoverClick(playlist: Playlist) {
  if (playbackOf(playlist)) player.toggle();
  else openPlaylist(playlist);
}

function openSettings() {
  menuOpen.value = false;
  void router.push({ name: "settings" });
}

/** 只重拉歌单列表，不动收藏 / 最近播放；失败提示由 load 内部负责。 */
function refreshPlaylists() {
  if (!props.authenticated || playlistsLoading.value) return;
  void loadPlaylists(true);
}

function onDocumentClick(event: MouseEvent) {
  if (!menuOpen.value) return;
  if (!rootRef.value?.contains(event.target as Node)) menuOpen.value = false;
}

// 设置页手动刷新时，侧栏的歌单列表也要跟着重拉。
// 退出登录也会让 cache 失效，但此时会话已经清掉：不要再去请求歌单。
watch(
  () => cache.version.value,
  () => {
    if (!props.authenticated) return;
    void loadPlaylists(true);
  },
);

watch(
  () => props.authenticated,
  (authenticated) => {
    if (authenticated) void ensurePlaylists();
    else resetPlaylists();
  },
);

onMounted(() => {
  window.addEventListener("click", onDocumentClick);
  if (props.authenticated) void ensurePlaylists();
});

onBeforeUnmount(() => window.removeEventListener("click", onDocumentClick));
</script>

<template>
  <nav ref="rootRef" class="relative col-start-1 row-start-1 flex min-h-0 flex-col pb-2.5 pt-4">
    <button
      v-for="item in items"
      :key="item.name"
      class="mx-2 flex h-9 flex-none items-center gap-2.5 rounded-md px-2.5 text-base transition-colors"
      :class="
        active === item.name
          ? 'bg-panel font-medium text-ink'
          : 'text-muted hover:bg-panel hover:text-ink'
      "
      @click="select(item.name)"
    >
      <Icon :name="item.icon" :size="17" :class="active === item.name ? 'text-accent' : ''" />
      <span>{{ item.label }}</span>
    </button>

    <div class="flex flex-none items-center justify-between px-4.5 pt-4.5 pb-2 text-xs text-faint">
      <span>我的歌单</span>
      <button
        class="-my-0.5 -mr-1 flex h-[18px] w-[18px] items-center justify-center rounded-sm text-faint enabled:hover:bg-panel enabled:hover:text-ink disabled:cursor-default disabled:opacity-40"
        :disabled="!props.authenticated || playlistsLoading"
        title="刷新歌单"
        aria-label="刷新歌单"
        @click="refreshPlaylists"
      >
        <Icon
          name="refresh"
          :size="13"
          :class="playlistsLoading ? 'animate-[section-spin_0.8s_linear_infinite]' : ''"
        />
      </button>
    </div>
    <ScrollArea class="sa-grow">
      <div class="min-h-0 flex-1 overflow-y-auto pb-2">
        <button
          v-for="playlist in playlists"
          :key="playlist.id"
          class="group mx-2 flex w-[calc(100%-16px)] items-center gap-2 rounded-sm px-2.5 py-1.5 text-left text-sm text-muted transition-colors"
          :class="
            currentPlaylistId === playlist.id
              ? 'bg-panel text-ink'
              : 'hover:bg-panel hover:text-ink'
          "
          :title="playlist.title"
          @click="openPlaylist(playlist)"
        >
          <!-- 封面即播放键：正在播的那张点一下暂停，其余点封面等同点整行。 -->
          <span class="relative block h-5 w-5 flex-none" @click.stop="onCoverClick(playlist)">
            <img
              v-if="playlist.coverUrl"
              class="block h-full w-full rounded-xs bg-surface object-cover"
              :src="playlist.coverUrl"
              alt=""
              loading="lazy"
            />
            <span
              v-else
              class="flex h-full w-full items-center justify-center rounded-xs bg-surface text-faint"
            >
              <Icon name="note" :size="12" />
            </span>
            <template v-if="playbackOf(playlist)">
              <span class="pointer-events-none absolute inset-0 rounded-xs bg-veil" />
              <span
                v-if="loadingOf(playlist)"
                class="pointer-events-none absolute inset-0 flex items-center justify-center text-on-media"
              >
                <span class="play-loading h-2"><i /><i /><i /></span>
              </span>
              <template v-else-if="playbackOf(playlist) === 'playing'">
                <span
                  class="pointer-events-none absolute inset-0 flex items-end justify-center gap-0.5 pb-0.5 group-hover:opacity-0"
                >
                  <i class="eq-bar h-[7px] bg-on-media" />
                  <i class="eq-bar h-[5px] bg-on-media" style="animation-delay: -0.55s" />
                  <i class="eq-bar h-[6px] bg-on-media" style="animation-delay: -0.28s" />
                </span>
                <span
                  class="pointer-events-none absolute inset-0 flex items-center justify-center text-on-media opacity-0 group-hover:opacity-100"
                >
                  <Icon name="pause" :size="9" />
                </span>
              </template>
              <span
                v-else
                class="pointer-events-none absolute inset-0 flex items-center justify-center text-on-media"
              >
                <Icon name="play" :size="9" />
              </span>
            </template>
          </span>
          <span class="min-w-0 ellipsis" :class="playbackOf(playlist) ? 'text-accent' : ''">
            {{ playlist.title }}
          </span>
        </button>
        <div v-if="!playlists.length" class="px-4.5 py-1.5 text-xs text-faint">
          {{ props.authenticated ? (playlistsLoading ? "加载中…" : "还没有歌单") : "登录后显示" }}
        </div>
      </div>
    </ScrollArea>

    <div class="flex flex-none items-center gap-1.5 pl-3 pr-2.5 pt-3">
      <button
        class="flex min-w-0 flex-1 items-center gap-2 rounded-md px-1.5 py-1.5 text-left hover:bg-panel"
        @click.stop="menuOpen = !menuOpen"
      >
        <span
          class="flex h-[22px] w-[22px] flex-none items-center justify-center rounded-full bg-ink text-2xs tabular-nums text-panel"
        >
          {{ initial }}
        </span>
        <span class="min-w-0 text-xs text-muted ellipsis">{{
          props.authenticated ? props.accountLabel ?? "已登录" : "未登录"
        }}</span>
      </button>
      <button
        class="flex h-[26px] w-[26px] flex-none items-center justify-center rounded-sm"
        :class="
          route.name === 'settings'
            ? 'bg-panel text-ink'
            : 'text-muted hover:bg-panel hover:text-ink'
        "
        title="设置"
        @click="openSettings"
      >
        <Icon name="gear" :size="16" />
      </button>
    </div>

    <div
      v-if="menuOpen"
      class="absolute bottom-[46px] left-2.5 right-2.5 z-30 flex flex-col gap-0.5 rounded-lg bg-panel p-2.5 shadow-pop"
    >
      <div class="mb-1.5 flex items-center gap-2 px-1 pt-0.5 pb-3">
        <span
          class="flex h-[30px] w-[30px] flex-none items-center justify-center rounded-full bg-ink text-xs tabular-nums text-panel"
        >
          {{ initial }}
        </span>
        <div class="flex min-w-0 flex-col">
          <span class="text-sm font-medium">{{
            props.authenticated ? props.accountLabel ?? "已登录" : "未登录"
          }}</span>
          <span class="text-xs text-faint">音乐会话到期 {{ expireText }}</span>
        </div>
      </div>
      <button
        v-if="props.authenticated"
        class="rounded-sm p-1.5 text-left text-sm text-ink hover:bg-surface"
        @click="menuOpen = false; emit('relogin')"
      >
        重新登录
      </button>
      <button
        v-if="props.authenticated"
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
  </nav>
</template>
