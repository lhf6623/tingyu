<script setup lang="ts">
import { computed, onActivated, onBeforeUnmount, onMounted, ref } from "vue";
import DetailHeader from "../components/DetailHeader.vue";
import TrackList from "../components/TrackList.vue";
import { api, errorText, isAuthError, type Playlist, type Track } from "../api";
import { useInfiniteScroll } from "../composables/useInfiniteScroll";
import { fetchPlaylistFirstPage } from "../composables/usePlaylistFirstPage";
import { usePlayer } from "../stores/usePlayer";
import { useToast } from "../stores/useToast";
import ScrollArea from "../components/ScrollArea.vue";

// 参数来自路由（/playlist/:kind/:id）；每个 URL 一个实例，不需要再 watch props 重载。
const props = defineProps<{ id: string; kind: string }>();

const player = usePlayer();
const { current } = player;
const toast = useToast();

const playlist = ref<Playlist | null>(null);
const tracks = ref<Track[]>([]);
const loading = ref(true);
const loadError = ref(false);
const nextStart = ref(0);
const hasMore = ref(false);
/** 翻页 / 重试可能并发：丢掉在途的旧响应，别让旧页覆盖新页。 */
let loadSeq = 0;

async function load(reset: boolean) {
  const seq = ++loadSeq;
  loading.value = true;
  loadError.value = false;
  try {
    // 首屏走跨实例共享：重复导航产生多个实例时也只打一次上游。
    const page = reset
      ? await fetchPlaylistFirstPage(props.id, props.kind)
      : await api.playlistDetail(props.id, props.kind, nextStart.value, 50);
    if (seq !== loadSeq) return;
    if (page.playlist) playlist.value = page.playlist;
    tracks.value = reset ? page.items : [...tracks.value, ...page.items];
    nextStart.value = page.nextStart;
    hasMore.value = page.hasMore;
  } catch (error) {
    if (seq !== loadSeq) return;
    loadError.value = true;
    // 退出登录 / 组件卸载时在途请求会被拒；这不是「歌单加载失败」。
    if (isAuthError(error)) return;
    toast.error(`加载歌单失败：${errorText(error)}`);
  } finally {
    if (seq === loadSeq) loading.value = false;
  }
}

const { sentinel } = useInfiniteScroll(
  () => hasMore.value && !loading.value && !loadError.value,
  () => void load(false),
);

onMounted(() => void load(true));
onActivated(() => {
  if (!tracks.value.length && !loading.value) void load(true);
});
// 卸载（退出登录、切页面）后，在途请求的结果和错误都不要再落到界面上。
onBeforeUnmount(() => {
  loadSeq += 1;
});

// 带上来源：发现页的歌单卡片靠它显示「正在播放 / 已暂停」。
// id 用「kind:id」复合：自建歌单与公开歌单的 id 空间不同，可能重号，只比 id 会串台。
const source = computed(() => ({ type: "playlist" as const, id: `${props.kind}:${props.id}` }));

function playAll() {
  if (tracks.value.length) player.playList(tracks.value, 0, source.value);
}

function play(track: Track, index: number) {
  player.playList(tracks.value, index, source.value);
}
</script>

<template>
  <ScrollArea class="sa-page">
    <section class="page pb-6">
      <DetailHeader
        :cover-url="playlist?.coverUrl"
        :title="playlist?.title ?? ''"
        :subtitle="playlist?.description"
        :meta="playlist?.count ? `${playlist.count} 首` : tracks.length ? `${tracks.length} 首已加载` : ''"
        :playable="tracks.length > 0"
        :loading="player.isLoadingSource(source)"
        @play-all="playAll"
      />

      <TrackList
        :tracks="tracks"
        :current-id="current?.id"
        :show-duration="false"
        :loading="loading && !tracks.length"
        empty-text="这个歌单还没有歌曲"
        @play="play"
      />

      <!-- 首屏空列表由 TrackList 自己显示「加载中」，这里只负责翻页/重试，
           否则首屏 loading=true 时两处会各显示一个。 -->
      <div
        v-if="loadError || hasMore || (loading && tracks.length)"
        ref="sentinel"
        class="flex min-h-[44px] items-center justify-center text-sm text-faint"
      >
        <span v-if="loading">加载中…</span>
        <button v-else-if="loadError" class="btn-ghost" @click="load(false)">加载失败，点击重试</button>
      </div>
    </section>
  </ScrollArea>
</template>
