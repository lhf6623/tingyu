<script setup lang="ts">
import { computed, onMounted, ref } from "vue";
import DetailHeader from "../components/DetailHeader.vue";
import TrackList from "../components/TrackList.vue";
import { api, artistText, errorText, type AlbumMeta, type Track } from "../api";
import { usePlayer } from "../composables/usePlayer";
import { useToast } from "../composables/useToast";
import ScrollArea from "../components/ScrollArea.vue";

// 参数来自路由（/album/:id）；每个 URL 一个实例，不需要再 watch props 重载。
const props = defineProps<{ id: string }>();

const player = usePlayer();
const { current } = player;
const toast = useToast();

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

// 带上来源，发现页等处的卡片才知道「正在播的是这个专辑」。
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
  <ScrollArea class="sa-page">
    <section class="page">
      <DetailHeader
        :cover-url="album?.coverUrl"
        :title="album?.title || ''"
        :subtitle="artistLine(album)"
        :meta="album?.count ? `${album.count} 首` : tracks.length ? `${tracks.length} 首` : ''"
        :playable="tracks.length > 0"
        :loading="player.isLoadingSource(source)"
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
  </ScrollArea>
</template>

<style scoped>
.page {
  padding-bottom: 24px;
}
</style>
