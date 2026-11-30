<script setup lang="ts">
import { computed, onActivated, onBeforeUnmount, onMounted, ref, watch } from "vue";
import DetailHeader from "../components/DetailHeader.vue";
import TrackList from "../components/TrackList.vue";
import { api, errorText, type AlbumCard, type ArtistMeta, type Track } from "../api";
import { useInfiniteScroll } from "../composables/useInfiniteScroll";
import { useNav } from "../composables/useNav";
import { usePlayer } from "../composables/usePlayer";
import { useScroll } from "../composables/useScroll";
import { sharedFirstPage } from "../composables/useFirstPage";
import { useToast } from "../composables/useToast";

const props = defineProps<{ id: string; title: string }>();

const nav = useNav();
const player = usePlayer();
const { current } = player;
const toast = useToast();
const scroll = useScroll();

const FEATURED_COUNT = 20;
type Tab = "featured" | "all" | "albums";
const tab = ref<Tab>("featured");

const artist = ref<ArtistMeta | null>(null);
/** 精选：歌手详情前 20 首 */
const featured = ref<Track[]>([]);
/** 全部歌曲：逐张专辑增量拼接、按 contentID 去重 */
const allTracks = ref<Track[]>([]);
const albums = ref<AlbumCard[]>([]);
const seen = new Set<string>();
/** 下一张要加载的专辑下标 */
const albumCursor = ref(0);
const allLoading = ref(false);
const allError = ref(false);
const loading = ref(true);
const loadError = ref(false);
let firstActivation = true;
let inFlight = false;
/** 同类页面复用实例，切歌手时丢掉在途的旧响应，别让旧歌手覆盖新歌手。 */
let loadSeq = 0;

const meta = computed(() => {
  const total = artist.value?.count;
  if (tab.value === "albums") return albums.value.length ? `${albums.value.length} 张专辑` : "";
  if (tab.value === "all") {
    if (allError.value) return "加载失败，点重试继续";
    if (albums.value.length === 0) return allLoading.value ? "" : "暂无专辑";
    const loaded = allTracks.value.length;
    const loadedAlbums = albumCursor.value;
    const suffix = total ? ` / 共 ${total} 首` : "";
    if (loadedAlbums >= albums.value.length) return `${loaded} 首${suffix}`;
    return `${loaded} 首（已读 ${loadedAlbums}/${albums.value.length} 张专辑）${suffix}`;
  }
  return featured.value.length ? `${featured.value.length} 首精选` : "";
});

const tracks = computed(() => (tab.value === "all" ? allTracks.value : featured.value));
const listLoading = computed(() =>
  tab.value === "all" ? allLoading.value : tab.value === "featured" ? loading.value : false,
);
const listError = computed(() =>
  tab.value === "all" ? allError.value : tab.value === "featured" ? loadError.value : false,
);
const canLoadMore = computed(
  () => tab.value === "all" && !allLoading.value && !allError.value && albumCursor.value < albums.value.length,
);

async function load() {
  if (inFlight) return;
  inFlight = true;
  const seq = ++loadSeq;
  loading.value = true;
  loadError.value = false;
  try {
    // 首屏跨实例共享：同一歌手被挂了多份时也只打一次上游。
    const page = await sharedFirstPage(`artist:${props.id}`, () => api.artist(props.id));
    if (seq !== loadSeq) return;
    artist.value = page.artist;
    featured.value = page.items.slice(0, FEATURED_COUNT);
    albums.value = page.albums;
  } catch (error) {
    if (seq !== loadSeq) return;
    loadError.value = true;
    toast.error(`加载歌手失败：${errorText(error)}`);
  } finally {
    if (seq === loadSeq) {
      inFlight = false;
      loading.value = false;
    }
  }
}

/** 一张专辑一张专辑地拉，每次追加该专辑内全部歌曲并去重。 */
async function loadNextAlbum() {
  // 失败态只允许手动重试进来（canLoadMore 已挡住自动触发），这里只挡并发。
  if (allLoading.value) return;
  const album = albums.value[albumCursor.value];
  if (!album) return;
  const seq = loadSeq;
  allLoading.value = true;
  allError.value = false;
  try {
    let start = 0;
    let pageItems: Track[] = [];
    // 单张专辑一般一页就够，超出 100 首才翻页（专辑接口支持 start/limit）
    do {
      const page = await api.album(album.id, start, 100);
      if (seq !== loadSeq) return;
      pageItems = page.items;
      for (const track of pageItems) {
        if (seen.has(track.id)) continue;
        seen.add(track.id);
        allTracks.value.push(track);
      }
      if (!page.hasMore) break;
      start = page.nextStart;
    } while (pageItems.length);
    if (seq !== loadSeq) return;
    albumCursor.value += 1;
  } catch (error) {
    if (seq !== loadSeq) return;
    allError.value = true;
    toast.error(`加载专辑「${album.title}」失败：${errorText(error)}`);
  } finally {
    if (seq === loadSeq) allLoading.value = false;
  }
}

/** 切到「全部歌曲」时，若还没开始加载就先拉第一张专辑。 */
watch(tab, (value) => {
  if (value === "all" && albums.value.length && albumCursor.value === 0 && !allTracks.value.length) {
    void loadNextAlbum();
  }
});

const { sentinel } = useInfiniteScroll(
  () => canLoadMore.value,
  () => void loadNextAlbum(),
);

onMounted(() => void load());
onActivated(() => {
  // 首次挂载由 onMounted 加载；之后被 KeepAlive 恢复时，失败过的页面自动重试。
  if (firstActivation) {
    firstActivation = false;
    return;
  }
  if (loadError.value) void load();
});

// 页面按类型复用：切到另一个歌手时清空全部状态重载并回顶。
// inFlight 要手动复位——旧请求的 finally 因 seq 不匹配不会再清它。
watch(
  () => props.id,
  () => {
    tab.value = "featured";
    artist.value = null;
    featured.value = [];
    allTracks.value = [];
    albums.value = [];
    seen.clear();
    albumCursor.value = 0;
    allLoading.value = false;
    allError.value = false;
    loadError.value = false;
    inFlight = false;
    scroll.toTop();
    void load();
  },
);

const source = computed(() => ({ type: "artist" as const, id: props.id }));

function playAll() {
  if (tracks.value.length) player.playList(tracks.value, 0, source.value);
}

function play(track: Track, index: number) {
  player.playList(tracks.value, index, source.value);
}

function openAlbum(album: AlbumCard) {
  nav.go({ name: "album", id: album.id, title: album.title, coverUrl: album.coverUrl });
}

onBeforeUnmount(() => seen.clear());
</script>

<template>
  <section class="page">
    <DetailHeader
      :cover-url="artist?.coverUrl"
      :title="artist?.name ?? title"
      :meta="meta"
      :playable="tab !== 'albums' && tracks.length > 0"
      @play-all="playAll"
    />

    <div class="tabs">
      <button
        class="tab"
        :class="{ on: tab === 'featured' }"
        @click="tab = 'featured'"
      >精选歌曲</button>
      <button
        class="tab"
        :class="{ on: tab === 'all' }"
        @click="tab = 'all'"
      >全部歌曲</button>
      <button
        class="tab"
        :class="{ on: tab === 'albums' }"
        @click="tab = 'albums'"
      >专辑</button>
    </div>

    <div v-if="listError" class="error">
      <span>{{ tab === 'all' ? '专辑加载失败' : '加载失败' }}</span>
      <button class="btn-ghost" @click="tab === 'all' ? loadNextAlbum() : load()">重试</button>
    </div>

    <template v-else-if="tab === 'albums'">
      <div v-if="loading" class="hint">加载中…</div>
      <div v-else-if="!albums.length" class="hint">暂无专辑</div>
      <div v-else class="albums">
        <button v-for="album in albums" :key="album.id" class="card" @click="openAlbum(album)">
          <img v-if="album.coverUrl" class="cover" :src="album.coverUrl" alt="" loading="lazy" />
          <span v-else class="cover" />
          <span class="title ellipsis">{{ album.title }}</span>
        </button>
      </div>
    </template>

    <template v-else>
      <TrackList
        :tracks="tracks"
        :current-id="current?.id"
        :show-album="tab === 'all'"
        :link-artists="false"
        :loading="listLoading && !tracks.length"
        empty-text="没有可播放的曲目"
        @play="play"
      />

      <!-- 全部歌曲：每次进入视口拉下一张专辑，加载完移除哨兵 -->
      <div v-if="canLoadMore" ref="sentinel" class="sentinel">
        <span v-if="allLoading">加载下一张专辑…</span>
      </div>
    </template>
  </section>
</template>

<style scoped>
.page {
  padding-bottom: 24px;
}

.tabs {
  display: flex;
  gap: 22px;
  margin: 18px 0 6px;
  border-bottom: 1px solid var(--line-strong);
}

.tab {
  position: relative;
  padding: 8px 2px 10px;
  font-size: 13px;
  color: var(--muted);
}

.tab:hover {
  color: var(--text);
}

.tab.on {
  color: var(--text);
  font-weight: 500;
}

.tab.on::after {
  content: "";
  position: absolute;
  left: 0;
  right: 0;
  bottom: -1px;
  height: 2px;
  border-radius: var(--r-pill);
  background: var(--accent);
}

.sentinel {
  display: flex;
  align-items: center;
  justify-content: center;
  min-height: 44px;
  font-size: 11px;
  color: var(--faint);
}

.hint {
  padding: 24px 0;
  font-size: 12px;
  color: var(--faint);
}

.error {
  display: flex;
  align-items: center;
  gap: 10px;
  padding: 24px 0;
  font-size: 12px;
  color: var(--faint);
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
