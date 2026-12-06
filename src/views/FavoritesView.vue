<script setup lang="ts">
import { onActivated, onDeactivated, onMounted, ref, watch } from "vue";
import TrackList from "../components/TrackList.vue";
import Icon from "../components/Icon.vue";
import { api, errorText, type Track } from "../api";
import { useInfiniteScroll } from "../composables/useInfiniteScroll";
import { useLibrary } from "../stores/useLibrary";
import { usePlayer } from "../stores/usePlayer";
import { useToast } from "../stores/useToast";
import ScrollArea from "../components/ScrollArea.vue";

const player = usePlayer();
const { current } = player;
const toast = useToast();
const library = useLibrary();

const tracks = ref<Track[]>([]);
const loading = ref(false);
const loadError = ref(false);
const nextStart = ref(0);
const hasMore = ref(false);
/** 列表数据对应的收藏版本，用来判断被 KeepAlive 缓存期间有没有发生收藏变更。 */
const loadedVersion = ref(-1);
const active = ref(false);
let firstActivation = true;
let reloadQueued = false;

async function load(reset: boolean) {
  if (loading.value) {
    // 请求途中又点了收藏：等当前请求结束再重拉，避免把过期结果当成最新。
    if (reset) reloadQueued = true;
    return;
  }
  loading.value = true;
  loadError.value = false;
  const version = library.version.value;
  try {
    const page = await api.favorites(reset ? 0 : nextStart.value, 50);
    tracks.value = reset ? page.items : [...tracks.value, ...page.items];
    nextStart.value = page.nextStart;
    hasMore.value = page.hasMore;
    loadedVersion.value = version;
  } catch (error) {
    loadError.value = true;
    toast.error(`加载收藏失败：${errorText(error)}`);
  } finally {
    loading.value = false;
  }
  if (reloadQueued || library.version.value !== version) {
    reloadQueued = false;
    void load(true);
  }
}

// 滚到底自动续页；失败时停在原地，由用户点重试。
const { sentinel } = useInfiniteScroll(
  () => hasMore.value && !loading.value && !loadError.value,
  () => void load(false),
);

onMounted(() => void load(true));
onActivated(() => {
  active.value = true;
  // 首次挂载时 onMounted 已经发过请求，别重复拉。
  if (firstActivation) {
    firstActivation = false;
    return;
  }
  // 从别的页面收藏/取消收藏后回来，按版本差刷新（失败过的页面 loadedVersion 仍是 -1，也会重试）。
  if (loadedVersion.value !== library.version.value) void load(true);
});
onDeactivated(() => {
  active.value = false;
});

// 在收藏页里取消收藏：立刻重拉，把这首歌从列表里移走。
// 不在收藏页时只留版本差，下次进入再拉，避免无意义请求。
watch(
  () => library.version.value,
  () => {
    if (active.value) void load(true);
  },
);

const source = { type: "favorites" as const, id: "favorites" };

function play(track: Track, index: number) {
  player.playList(tracks.value, index, source);
}

function playAll() {
  if (tracks.value.length) player.playList(tracks.value, 0, source);
}
</script>

<template>
  <ScrollArea class="sa-page">
    <section class="page">
      <header class="head">
        <h2>我的收藏</h2>
        <span v-if="tracks.length" class="count">已加载 {{ tracks.length }} 首</span>
        <div class="spacer" />
        <button
          class="btn-primary"
          :disabled="!tracks.length || player.isLoadingSource(source)"
          @click="playAll"
        >
          <span v-if="player.isLoadingSource(source)" class="play-loading">
            <i /><i /><i />
          </span>
          <Icon v-else name="play" :size="14" />
          {{ player.isLoadingSource(source) ? "正在加载…" : "播放全部" }}
        </button>
      </header>

      <TrackList
        :tracks="tracks"
        :current-id="current?.id"
        :loading="loading && !tracks.length"
        empty-text="收藏里还没有歌曲"
        @play="play"
      />

      <!-- 首屏由 TrackList 显示加载中，这里只管翻页/重试，避免两处同时出现 -->
      <div
        v-if="loadError || hasMore || (loading && tracks.length)"
        ref="sentinel"
        class="sentinel"
      >
        <span v-if="loading">加载中…</span>
        <button v-else-if="loadError" class="btn-ghost" @click="load(false)">加载失败，点击重试</button>
      </div>
    </section>
  </ScrollArea>
</template>

<style scoped>
.page {
  padding-bottom: 24px;
}

.head {
  display: flex;
  align-items: baseline;
  gap: 10px;
  margin-bottom: 16px;
}

.head h2 {
  font-size: var(--fs-lg);
  font-weight: 500;
}

.count {
  font-size: var(--fs-sm);
  color: var(--faint);
}

.spacer {
  flex: 1;
}

.more {
  display: block;
  margin: 18px auto 0;
  font-size: var(--fs-sm);
  color: var(--muted);
}

.more:hover {
  color: var(--text);
}

.sentinel {
  display: flex;
  justify-content: center;
  align-items: center;
  min-height: 44px;
  font-size: var(--fs-sm);
  color: var(--faint);
}

.hint {
  margin-top: 14px;
  text-align: center;
  font-size: var(--fs-sm);
  color: var(--faint);
}
</style>
