<script setup lang="ts">
import { computed, onMounted, ref, watch } from "vue";
import DetailHeader from "../components/DetailHeader.vue";
import TrackList from "../components/TrackList.vue";
import { api, artistText, errorText, type AlbumMeta, type Track } from "../api";
import { usePlayer } from "../composables/usePlayer";
import { useScroll } from "../composables/useScroll";
import { useToast } from "../composables/useToast";

const props = defineProps<{ id: string; title: string; coverUrl?: string }>();

const player = usePlayer();
const { current } = player;
const toast = useToast();
const scroll = useScroll();

const album = ref<AlbumMeta | null>(null);
const tracks = ref<Track[]>([]);
const loading = ref(true);
let loadSeq = 0;

async function load() {
  const seq = ++loadSeq;
  loading.value = true;
  try {
    const page = await api.album(props.id);
    if (seq !== loadSeq) return;
    album.value = page.album;
    tracks.value = page.items;
  } catch (error) {
    if (seq !== loadSeq) return;
    toast.error(`加载专辑失败：${errorText(error)}`);
  } finally {
    if (seq === loadSeq) loading.value = false;
  }
}

onMounted(() => void load());

// 页面按类型复用：切到另一张专辑时清旧数据、重载并回顶。
watch(
  () => props.id,
  () => {
    album.value = null;
    tracks.value = [];
    scroll.toTop();
    void load();
  },
);

// 带上来源，发现页等处的卡片才知道「正在播的是这个专辑」。
// computed：页面复用时 props 会变，来源必须跟着变。
const source = computed(() => ({ type: "album" as const, id: props.id }));

function playAll() {
  if (tracks.value.length) player.playList(tracks.value, 0, source.value);
}

function play(track: Track, index: number) {
  player.playList(tracks.value, index, source.value);
}

function artistLine(meta: AlbumMeta | null): string {
  if (!meta) return "";
  return meta.artists.map((a) => a.name).join(" / ");
}
</script>

<template>
  <section class="page">
    <DetailHeader
      :cover-url="album?.coverUrl || coverUrl"
      :title="album?.title || title"
      :subtitle="artistLine(album)"
      :meta="album?.count ? `${album.count} 首` : tracks.length ? `${tracks.length} 首` : ''"
      :playable="tracks.length > 0"
      @play-all="playAll"
    />

    <TrackList
      :tracks="tracks"
      :current-id="current?.id"
      :show-album="false"
      :loading="loading"
      empty-text="这张专辑没有可播放的曲目"
      @play="play"
    />
  </section>
</template>

<style scoped>
.page {
  padding-bottom: 24px;
}
</style>
