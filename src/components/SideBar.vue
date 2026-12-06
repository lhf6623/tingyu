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
watch(
  () => cache.version.value,
  () => void loadPlaylists(true),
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
  void ensurePlaylists();
});

onBeforeUnmount(() => window.removeEventListener("click", onDocumentClick));
</script>

<template>
  <nav ref="rootRef" class="nav">
    <button
      v-for="item in items"
      :key="item.name"
      class="item"
      :class="{ active: active === item.name }"
      @click="select(item.name)"
    >
      <Icon :name="item.icon" :size="17" />
      <span>{{ item.label }}</span>
    </button>

    <div class="section">
      <span>我的歌单</span>
      <button
        class="refresh"
        :class="{ spinning: playlistsLoading }"
        :disabled="!props.authenticated || playlistsLoading"
        title="刷新歌单"
        aria-label="刷新歌单"
        @click="refreshPlaylists"
      >
        <Icon name="refresh" :size="13" />
      </button>
    </div>
    <ScrollArea class="sa-grow">
      <div class="plist">
        <button
          v-for="playlist in playlists"
          :key="playlist.id"
          class="pitem"
          :class="{ active: currentPlaylistId === playlist.id, playing: !!playbackOf(playlist) }"
          :title="playlist.title"
          @click="openPlaylist(playlist)"
        >
          <!-- 封面即播放键：正在播的那张点一下暂停，其余点封面等同点整行。 -->
          <span class="pcover-wrap" @click.stop="onCoverClick(playlist)">
            <img
              v-if="playlist.coverUrl"
              class="pcover"
              :src="playlist.coverUrl"
              alt=""
              loading="lazy"
            />
            <span v-else class="pcover placeholder">
              <Icon name="note" :size="12" />
            </span>
            <template v-if="playbackOf(playlist)">
              <span class="veil" />
              <span v-if="loadingOf(playlist)" class="cover-loading">
                <span class="play-loading"><i /><i /><i /></span>
              </span>
              <template v-else-if="playbackOf(playlist) === 'playing'">
                <span class="eq"><i /><i /><i /></span>
                <span class="cover-pause"><Icon name="pause" :size="9" /></span>
              </template>
              <span v-else class="cover-play"><Icon name="play" :size="9" /></span>
            </template>
          </span>
          <span class="ptitle ellipsis">{{ playlist.title }}</span>
        </button>
        <div v-if="!playlists.length" class="pempty">
          {{ props.authenticated ? (playlistsLoading ? "加载中…" : "还没有歌单") : "登录后显示" }}
        </div>
      </div>
    </ScrollArea>

    <div class="foot">
      <button class="user" @click.stop="menuOpen = !menuOpen">
        <span class="avatar">{{ initial }}</span>
        <span class="who ellipsis">{{
          props.authenticated ? props.accountLabel ?? "已登录" : "未登录"
        }}</span>
      </button>
      <button
        class="gear"
        :class="{ on: route.name === 'settings' }"
        title="设置"
        @click="openSettings"
      >
        <Icon name="gear" :size="16" />
      </button>
    </div>

    <div v-if="menuOpen" class="account">
      <div class="account-head">
        <span class="avatar big">{{ initial }}</span>
        <div class="account-meta">
          <span class="account-name">{{
            props.authenticated ? props.accountLabel ?? "已登录" : "未登录"
          }}</span>
          <span class="account-sub">音乐会话到期 {{ expireText }}</span>
        </div>
      </div>
      <button
        v-if="props.authenticated"
        class="account-action"
        @click="menuOpen = false; emit('relogin')"
      >
        重新登录
      </button>
      <button
        v-if="props.authenticated"
        class="account-action danger"
        @click="menuOpen = false; emit('logout')"
      >
        退出登录
      </button>
      <button v-else class="account-action" @click="menuOpen = false; emit('relogin')">
        扫码登录
      </button>
    </div>
  </nav>
</template>

<style scoped>
.nav {
  grid-column: 1;
  grid-row: 1;
  display: flex;
  flex-direction: column;
  /* 侧栏不自己铺色，直接坐在整窗的底层上；与右侧浮层靠投影拉开距离 */
  padding: 16px 0 10px;
  min-height: 0;
  position: relative;
}

.item {
  display: flex;
  align-items: center;
  gap: 11px;
  height: 36px;
  margin: 0 8px;
  padding: 0 10px;
  font-size: var(--fs-base);
  color: var(--muted);
  border-radius: var(--r-md);
  text-align: left;
  flex: none;
  transition: background 0.13s ease, color 0.13s ease;
}

.item:hover {
  color: var(--text);
  background: var(--bg);
}

.item.active {
  color: var(--text);
  font-weight: 500;
  background: var(--bg);
}

/* 激活项图标染强调色：面积小但常驻可见，换主题色时有明确反馈 */
.item.active :deep(svg) {
  color: var(--accent);
}

.section {
  display: flex;
  align-items: center;
  justify-content: space-between;
  padding: 18px 18px 8px;
  font-size: var(--fs-xs);
  color: var(--faint);
  flex: none;
}

.refresh {
  display: flex;
  align-items: center;
  justify-content: center;
  width: 18px;
  height: 18px;
  margin: -3px -4px -3px 0;
  border-radius: var(--r-sm);
  color: var(--faint);
}

.refresh:hover:not(:disabled) {
  color: var(--text);
  background: var(--bg);
}

.refresh:disabled {
  opacity: 0.4;
  cursor: default;
}

.refresh.spinning svg {
  animation: section-spin 0.8s linear infinite;
}

@keyframes section-spin {
  to {
    transform: rotate(360deg);
  }
}

.plist {
  flex: 1;
  min-height: 0;
  overflow-y: auto;
  padding-bottom: 8px;
}

.pitem {
  display: flex;
  align-items: center;
  gap: 8px;
  width: calc(100% - 16px);
  margin: 0 8px;
  text-align: left;
  padding: 5px 10px;
  font-size: var(--fs-sm);
  color: var(--muted);
  border-radius: var(--r-sm);
  transition: background 0.13s ease, color 0.13s ease;
}

.pcover-wrap {
  position: relative;
  display: block;
  width: 20px;
  height: 20px;
  flex: none;
}

.pcover {
  display: block;
  width: 100%;
  height: 100%;
  border-radius: var(--r-xs);
  object-fit: cover;
  background: var(--surface);
}

.pcover.placeholder {
  display: flex;
  align-items: center;
  justify-content: center;
  color: var(--faint);
}

/* 正在播的歌单复刻列表封面那套标注：压暗 + 白条跳动，hover 换成暂停键。 */
.pitem .veil,
.pitem .eq,
.pitem .cover-pause,
.pitem .cover-play,
.pitem .cover-loading {
  position: absolute;
  inset: 0;
  display: flex;
  align-items: center;
  justify-content: center;
  pointer-events: none;
}

.pitem .veil {
  border-radius: var(--r-xs);
  background: var(--veil);
}

.pitem .eq {
  align-items: flex-end;
  gap: 2px;
  padding-bottom: 2px;
}

.pitem .cover-loading {
  color: var(--on-media);
}

.pitem .cover-loading .play-loading {
  height: 8px;
}

.pitem .eq i {
  width: 2px;
  height: 7px;
  border-radius: 1px;
  background: var(--on-media);
  transform-origin: bottom;
  animation: sidebar-eq 0.9s ease-in-out infinite alternate;
}

.pitem .eq i:nth-child(2) {
  height: 5px;
  animation-delay: -0.55s;
}

.pitem .eq i:nth-child(3) {
  height: 6px;
  animation-delay: -0.28s;
}

@keyframes sidebar-eq {
  from {
    transform: scaleY(0.3);
  }
  to {
    transform: scaleY(1);
  }
}

.pitem .cover-pause,
.pitem .cover-play {
  color: var(--on-media);
}

/* 20px 的封面上不同时叠两个图标：默认只有跳动条，hover 才露出暂停键。 */
.pitem .cover-pause {
  opacity: 0;
}

.pitem:hover .cover-pause {
  opacity: 1;
}

.pitem:hover .eq {
  opacity: 0;
}

.pitem.playing .ptitle {
  color: var(--accent);
}

.ptitle {
  min-width: 0;
}

.pitem:hover {
  color: var(--text);
  background: var(--bg);
}

.pitem.active {
  color: var(--text);
  background: var(--bg);
}

.pempty {
  padding: 6px 18px;
  font-size: var(--fs-xs);
  color: var(--faint);
}

.foot {
  display: flex;
  align-items: center;
  gap: 6px;
  padding: 12px 10px 0 12px;
  flex: none;
}

.user {
  display: flex;
  align-items: center;
  gap: 8px;
  flex: 1;
  min-width: 0;
  padding: 5px 6px;
  border-radius: var(--r-md);
  text-align: left;
}

.user:hover {
  background: var(--bg);
}

.avatar {
  width: 22px;
  height: 22px;
  flex: none;
  display: flex;
  align-items: center;
  justify-content: center;
  border-radius: 50%;
  background: var(--text);
  color: var(--bg);
  font-size: var(--fs-2xs);
  font-variant-numeric: tabular-nums;
}

.avatar.big {
  width: 30px;
  height: 30px;
  font-size: var(--fs-xs);
}

.who {
  font-size: var(--fs-xs);
  color: var(--muted);
}

.gear {
  display: flex;
  align-items: center;
  justify-content: center;
  width: 26px;
  height: 26px;
  flex: none;
  border-radius: var(--r-sm);
  color: var(--muted);
}

.gear:hover,
.gear.on {
  color: var(--text);
  background: var(--bg);
}

.account {
  position: absolute;
  left: 10px;
  right: 10px;
  bottom: 46px;
  background: var(--bg);
  box-shadow: var(--pop-shadow);
  border-radius: var(--r-lg);
  padding: 10px;
  display: flex;
  flex-direction: column;
  gap: 2px;
  z-index: 30;
}

.account-head {
  display: flex;
  align-items: center;
  gap: 9px;
  padding: 2px 4px 12px;
  margin-bottom: 6px;
}

.account-meta {
  display: flex;
  flex-direction: column;
  min-width: 0;
}

.account-name {
  font-size: var(--fs-sm);
  font-weight: 500;
}

.account-sub {
  font-size: var(--fs-xs);
  color: var(--faint);
}

.account-action {
  font-size: var(--fs-sm);
  color: var(--text);
  text-align: left;
  padding: 6px;
  border-radius: var(--r-sm);
}

.account-action:hover {
  background: var(--surface);
}

.account-action.danger {
  color: var(--danger);
}
</style>
