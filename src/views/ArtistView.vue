<script setup lang="ts">
import { computed, onActivated, onMounted, ref } from "vue";
import DetailHeader from "../components/DetailHeader.vue";
import TrackList from "../components/TrackList.vue";
import { api, errorText, type AlbumCard, type ArtistMeta, type Track } from "../api";
import { useNav } from "../composables/useNav";
import { usePlayer } from "../composables/usePlayer";
import { useToast } from "../composables/useToast";

const props = defineProps<{ id: string; title: string }>();

const nav = useNav();
const player = usePlayer();
const { current } = player;
const toast = useToast();

const artist = ref<ArtistMeta | null>(null);
const tracks = ref<Track[]>([]);
const albums = ref<AlbumCard[]>([]);
// 接口一次最多给 100 首且不支持分页，头部同时给出已加载数和总数，避免数字对不上。
const meta = computed(() => {
  const total = artist.value?.count;
  const loaded = tracks.value.length;
  if (!total) return loaded ? `${loaded} 首歌曲` : "";
  return loaded >= total ? `${total} 首歌曲` : `已加载 ${loaded} 首 / 共 ${total} 首`;
});
const loading = ref(true);
const loadError = ref(false);
let firstActivation = true;
let inFlight = false;

async function load() {
  // 首屏 loading 已经是 true，不能用它当"是否已有请求"的守卫，否则第一次请求会被挡掉。
  if (inFlight) return;
  inFlight = true;
  loading.value = true;
  loadError.value = false;
  try {
    const page = await api.artist(props.id);
    artist.value = page.artist;
    tracks.value = page.items;
    albums.value = page.albums;
  } catch (error) {
    loadError.value = true;
    toast.error(`加载歌手失败：${errorText(error)}`);
  } finally {
    inFlight = false;
    loading.value = false;
  }
}

onMounted(() => void load());
onActivated(() => {
  // 首次挂载由 onMounted 加载；之后被 KeepAlive 恢复时，失败过的页面自动重试。
  if (firstActivation) {
    firstActivation = false;
    return;
  }
  if (loadError.value) void load();
});

function playAll() {
  if (tracks.value.length) player.playList(tracks.value, 0);
}

function play(track: Track, index: number) {
  player.playList(tracks.value, index);
}

function openAlbum(album: AlbumCard) {
  nav.go({ name: "album", id: album.id, title: album.title, coverUrl: album.coverUrl });
}
</script>

<template>
  <section class="page">
    <DetailHeader
      :cover-url="artist?.coverUrl"
      :title="artist?.name ?? title"
      :meta="meta"
      :playable="tracks.length > 0"
      @play-all="playAll"
    />

    <div v-if="loadError" class="error">
      <span>加载失败</span>
      <button @click="load">重试</button>
    </div>

    <template v-else>
      <TrackList
        :tracks="tracks"
        :current-id="current?.id"
        :show-album="false"
        :loading="loading"
        empty-text="没有可播放的曲目"
        @play="play"
      />

      <template v-if="albums.length">
        <h3 class="block-title">专辑</h3>
        <div class="albums">
          <button v-for="album in albums" :key="album.id" class="card" @click="openAlbum(album)">
            <img v-if="album.coverUrl" class="cover" :src="album.coverUrl" alt="" loading="lazy" />
            <span v-else class="cover" />
            <span class="title ellipsis">{{ album.title }}</span>
          </button>
        </div>
      </template>
    </template>
  </section>
</template>

<style scoped>
.page {
  padding-bottom: 24px;
}

.error {
  display: flex;
  align-items: center;
  gap: 10px;
  padding: 24px 0;
  font-size: 12px;
  color: var(--faint);
}

.error button {
  font-size: 12px;
  color: var(--accent);
}

.block-title {
  font-size: 12px;
  font-weight: 500;
  color: var(--muted);
  margin: 26px 0 10px;
}

.albums {
  display: grid;
  grid-template-columns: repeat(auto-fill, minmax(120px, 1fr));
  gap: 16px 14px;
}

.card {
  display: flex;
  flex-direction: column;
  gap: 6px;
  text-align: left;
  min-width: 0;
}

.cover {
  width: 100%;
  aspect-ratio: 1;
  border-radius: var(--r-md);
  background: var(--surface);
  object-fit: cover;
}

.title {
  font-size: 12px;
}
</style>
