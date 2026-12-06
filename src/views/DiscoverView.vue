<script setup lang="ts">
import { computed, onActivated, onMounted, ref } from "vue";
import { useRouter } from "vue-router";
import CoverGrid from "../components/CoverGrid.vue";
import Icon from "../components/Icon.vue";
import { api, artistText, errorText, type DiscoverArtist, type Playlist } from "../api";
import { useDiscover } from "../stores/useDiscover";
import { usePlayer } from "../stores/usePlayer";
import { useToast } from "../stores/useToast";
import ScrollArea from "../components/ScrollArea.vue";

const router = useRouter();
const player = usePlayer();
const { current } = player;
const toast = useToast();
// 今日推荐的数据放在模块级 store：本页只展示摘要，完整列表在二级页，两处必须是同一份。
const discover = useDiscover();
const { feed, feedId, loading } = discover;

const daily = computed(() => feed.value?.daily.tracks ?? []);
const dayText = computed(() => feed.value?.daily.day ?? "");

/** hero 左侧的 2×2 封面拼贴：取有封面的前 4 首，缺位留空用底色补，不露破洞。 */
const heroCovers = computed(() => {
  const covers = daily.value
    .map((track) => track.coverUrl)
    .filter((url): url is string => Boolean(url))
    .slice(0, 4);
  return Array.from({ length: 4 }, (_, at) => covers[at] ?? "");
});

/**
 * 「正在听今日推荐」要同时满足：来源是 discover、且来源 id 就是当前这批 feed 的 id。
 * 只看 type 会在「换一批」后误判——那时队列还是旧的一批，但 feed 已经换成新的，
 * 卡片不能顶着新列表说正在播。id 里带加载序号，换一批就对不上了。
 * 仍不比当前曲在不在列表里：从收藏页播一首恰好也在推荐里的歌，来源不是 discover。
 */
const playingDaily = computed(
  () => player.state.source?.type === "discover" && player.state.source.id === feedId.value,
);
const currentIndex = computed(() => (playingDaily.value ? player.state.cursor : -1));
/** 今日推荐这批队列正在取流。主按钮和歌单/歌手卡片都读同一个全局状态。 */
const dailyLoading = computed(() =>
  player.isLoadingSource({ type: "discover", id: feedId.value }),
);

const subText = computed(() => {
  // 收藏为空时连兜底素材都没有，别显示一句「先用你自己的歌顶上」自相矛盾。
  if (!daily.value.length) return "收藏里还没有歌。去搜索几首加进收藏，明天这里就有推荐了。";
  if (dailyLoading.value && current.value) {
    return `正在加载 · ${current.value.title} — ${artistText(current.value)}`;
  }
  if (playingDaily.value && current.value) {
    const label = player.state.playing ? "正在播放" : "已暂停";
    return `${label} · ${current.value.title} — ${artistText(current.value)}`;
  }
  return feed.value?.daily.source === "favorites"
    ? "收藏还不够多，先用你自己的歌顶上；多收藏几位歌手后会换成新歌。"
    : "按你收藏的歌手挑出还没收藏的歌，每天换一次顺序。";
});

/**
 * 首次进入时请求还没发出，loading 仍是 false，不能先用「暂时不可用」闪一帧。
 * 从挂载到 ensure 落定的这段时间都按启动中处理；重试时由 loading 接管。
 */
const booting = ref(true);

function ensureFeed() {
  void discover.ensure().finally(() => {
    booting.value = false;
  });
}

onMounted(ensureFeed);
// KeepAlive 缓存本页，返回时不重复请求；共享 store 里已有数据就直接用。
onActivated(ensureFeed);

/** 进今日推荐的完整列表页。 */
function openDaily() {
  if (daily.value.length) void router.push({ name: "daily" });
}

/** 换一批：轮次 +1 绕过当天缓存，二级页看到的是同一批。按钮在页首，点它时本来就在顶部。 */
function reload() {
  void discover.load(true);
}

function playAll() {
  if (daily.value.length) {
    player.playList(daily.value, 0, { type: "discover", id: feedId.value });
  }
}

/** 卡片自己的播放状态：来源命中才显示「正在播放 / 已暂停」。
 *  来源 id 是「kind:id」复合键，发现页展示的都是公开歌单，只认 collected。 */
const playlistSourceId = computed(() => {
  const source = player.state.source;
  if (source?.type !== "playlist") return "";
  const [kind, ...rest] = source.id.split(":");
  return kind === "collected" ? rest.join(":") : "";
});
const artistSourceId = computed(() =>
  player.state.source?.type === "artist" ? player.state.source.id : "",
);
const busyPlaylist = ref("");
const busyArtist = ref("");

/** 已经在播这张卡就切暂停/继续；否则拉一页内容直接开播，不进详情页。 */
async function togglePlaylist(playlist: Playlist) {
  if (playlistSourceId.value === playlist.id) {
    player.toggle();
    return;
  }
  if (busyPlaylist.value) return;
  busyPlaylist.value = playlist.id;
  try {
    // 只拉第一页（上限 100 首）：卡片是「先放起来」的快捷入口，完整列表仍可点进详情页。
    const page = await api.playlistDetail(playlist.id, playlist.kind || "collected", 0, 100);
    if (!page.items.length) {
      toast.error("这个歌单里没有可播放的歌曲");
      return;
    }
    player.playList(page.items, 0, {
      type: "playlist",
      id: `${playlist.kind || "collected"}:${playlist.id}`,
    });
  } catch (error) {
    toast.error(`播放歌单失败：${errorText(error)}`);
  } finally {
    busyPlaylist.value = "";
  }
}

async function toggleArtist(artist: DiscoverArtist) {
  if (artistSourceId.value === artist.id) {
    player.toggle();
    return;
  }
  if (busyArtist.value) return;
  busyArtist.value = artist.id;
  try {
    // 歌手详情一次最多给 100 首，直接播这一批，不做分页续拉。
    const page = await api.artist(artist.id);
    if (!page.items.length) {
      toast.error("这位歌手暂时没有可取到的歌曲");
      return;
    }
    player.playList(page.items, 0, { type: "artist", id: artist.id });
  } catch (error) {
    toast.error(`播放歌手失败：${errorText(error)}`);
  } finally {
    busyArtist.value = "";
  }
}

function artistSubtitle(artist: DiscoverArtist): string {
  if (artistSourceId.value !== artist.id) return `${artist.count} 首收藏`;
  return player.state.playing ? "正在播放" : "已暂停";
}

/**
 * 歌手头像上的播放键同样有常态 / 播放中 / 取流中 / 忙四态。
 * 类名互斥：底色、透明度、位移只出现在命中的那一支里。
 */
function artistPlayClass(artist: DiscoverArtist): string {
  const active = artistSourceId.value === artist.id;
  if (active && player.state.buffering) return "bg-accent opacity-100 pointer-events-none";
  if (busyArtist.value === artist.id) {
    return `${active ? "bg-accent" : "bg-scrim"} opacity-50 pointer-events-none`;
  }
  if (active) return "bg-accent opacity-100";
  return "bg-scrim opacity-0 hover:bg-scrim-strong";
}

function openPlaylist(playlist: Playlist) {
  void router.push({
    name: "playlist",
    // 搜索结果没有 contentType，后端已统一标成公开歌单；这里跟着用，别退回 unknown。
    params: { kind: playlist.kind || "collected", id: playlist.id },
  });
}

function openArtist(artist: DiscoverArtist) {
  void router.push({ name: "artist", params: { id: artist.id } });
}
</script>

<template>
  <ScrollArea class="sa-page">
    <section class="page block pb-6">
      <div
        v-if="!feed && (loading || booting)"
        class="skeleton pb-2"
        role="status"
        aria-label="正在为你生成今日推荐"
      >
        <div class="flex flex-wrap items-end justify-between gap-4 rounded-lg bg-surface px-5 py-4.5" aria-hidden="true">
          <div class="flex min-w-0 items-center gap-3.5">
            <span class="sk h-14 w-14 flex-none rounded-md" />
            <span class="flex min-w-0 flex-col gap-2">
              <span class="sk h-2 w-[92px] rounded-xs" />
              <span class="sk h-[22px] w-[168px] rounded-xs" />
              <span class="sk h-2.5 w-[246px] max-w-full rounded-xs" />
            </span>
          </div>
          <div class="flex flex-none flex-wrap gap-2">
            <span class="sk h-[30px] w-[92px] rounded-md" />
            <span class="sk h-[30px] w-[82px] rounded-md" />
            <span class="sk h-[30px] w-[64px] rounded-md" />
          </div>
        </div>

        <div class="sk mb-2.5 mt-5.5 h-3 w-16 rounded-xs" aria-hidden="true" />
        <div
          class="grid grid-cols-[repeat(auto-fill,minmax(132px,1fr))] gap-x-3.5 gap-y-4"
          aria-hidden="true"
        >
          <div v-for="n in 12" :key="n" class="flex min-w-0 flex-col gap-1.5">
            <span class="sk aspect-square w-full rounded-md" />
            <span class="sk h-2.5 w-[72%] rounded-xs" />
          </div>
        </div>

        <div class="sk mb-2.5 mt-5.5 h-3 w-16 rounded-xs" aria-hidden="true" />
        <div
          class="grid grid-cols-[repeat(auto-fill,minmax(96px,1fr))] gap-x-3.5 gap-y-4"
          aria-hidden="true"
        >
          <div v-for="n in 6" :key="n" class="flex flex-col items-center gap-1.5">
            <span class="sk aspect-square w-full rounded-full" />
            <span class="sk h-2.5 w-[58%] rounded-xs" />
            <span class="sk h-2 w-[40%] rounded-xs" />
          </div>
        </div>
      </div>

      <div v-else-if="!feed" class="flex flex-col items-start gap-2.5 py-10 text-sm text-faint">
        <p>今日推荐暂时不可用。</p>
        <button class="btn-ghost" @click="discover.load()">重试</button>
      </div>

      <template v-else>
        <div
          class="hero relative flex w-full self-stretch flex-wrap items-end justify-between gap-4 overflow-hidden rounded-lg bg-surface px-5 py-4.5"
          :class="{ live: playingDaily }"
        >
          <div class="flex min-w-0 items-center gap-3.5">
            <!-- 2×2 拼贴而不是单张：这是 30 首的合集，用第一首代言会误导。 -->
            <span
              v-if="daily.length"
              class="grid h-14 w-14 flex-none grid-cols-2 grid-rows-2 gap-px overflow-hidden rounded-md bg-line shadow-[0_2px_6px_rgba(38,34,26,.1),0_8px_18px_rgba(38,34,26,.12)]"
              aria-hidden="true"
            >
              <i
                v-for="(cover, at) in heroCovers"
                :key="at"
                class="bg-surface bg-center bg-cover"
                :style="cover ? { backgroundImage: `url(${cover})` } : undefined"
              />
            </span>
            <!-- 标题是最容易点的地方，所以它也能展开列表；按钮留给习惯看按钮的人。 -->
            <div
              class="group/hero min-w-0 cursor-pointer rounded-sm outline-offset-4"
              role="button"
              tabindex="0"
              title="打开今日推荐"
              @click="openDaily"
              @keydown.enter.prevent="openDaily"
              @keydown.space.prevent="openDaily"
            >
              <p class="flex items-center gap-2 text-xs tracking-[0.08em] text-faint">
                Today · {{ dayText }}
                <span
                  v-if="currentIndex >= 0"
                  class="inline-flex items-center gap-[5px] tracking-normal text-accent tabular-nums"
                >
                  <i
                    class="h-[5px] w-[5px] rounded-full bg-current"
                    :class="
                      player.state.playing
                        ? 'animate-[live-pulse_1.8s_ease-in-out_infinite]'
                        : 'animate-none opacity-45'
                    "
                  />
                  {{ currentIndex + 1 }} / {{ daily.length }}
                </span>
              </p>
              <h2
                v-if="daily.length"
                class="mt-0.5 mb-1.5 text-2xl font-medium tracking-[-0.01em] transition-colors group-hover/hero:text-accent"
              >
                今日推荐 <em class="not-italic text-accent">{{ daily.length }}</em> 首
              </h2>
              <h2
                v-else
                class="mt-0.5 mb-1.5 text-2xl font-medium tracking-[-0.01em] transition-colors group-hover/hero:text-accent"
              >
                还没有可以推荐的歌
              </h2>
              <p class="max-w-[46ch] text-sm text-muted">{{ subText }}</p>
            </div>
          </div>
          <div class="flex flex-none flex-wrap gap-2">
            <!-- 队列就是这份列表时，主按钮换成暂停/继续：再点一次「播放全部」会把进度清回第一首。 -->
            <button
              v-if="currentIndex >= 0"
              class="btn-primary"
              :disabled="dailyLoading"
              @click="player.toggle()"
            >
              <span v-if="dailyLoading" class="play-loading"><i /><i /><i /></span>
              <Icon v-else :name="player.state.playing ? 'pause' : 'play'" :size="14" />
              {{ dailyLoading ? "正在加载…" : player.state.playing ? "暂停" : "继续播放" }}
            </button>
            <button v-else class="btn-primary" :disabled="!daily.length" @click="playAll">
              <Icon name="play" :size="14" />
              播放全部
            </button>
            <button class="btn-ghost" :disabled="!daily.length" @click="openDaily">
              查看 {{ daily.length }} 首
            </button>
            <button class="btn-ghost" :disabled="loading" @click="reload">
              {{ loading ? "生成中…" : "换一批" }}
            </button>
          </div>
        </div>

        <template v-if="feed.playlists.length">
          <h3 class="mb-2.5 mt-5.5 text-sm font-medium text-muted">精选歌单</h3>
          <CoverGrid
            :items="feed.playlists"
            playable
            :active-id="playlistSourceId"
            :playing="player.state.playing"
            :loading-id="busyPlaylist"
            :buffering="player.state.buffering"
            @select="openPlaylist"
            @play="togglePlaylist"
          />
        </template>

        <template v-if="feed.artists.length">
          <h3 class="mb-2.5 mt-5.5 text-sm font-medium text-muted">你的常听歌手</h3>
          <div class="grid grid-cols-[repeat(auto-fill,minmax(96px,1fr))] gap-x-3.5 gap-y-4">
            <button
              v-for="artist in feed.artists"
              :key="artist.id"
              class="group/artist flex min-w-0 flex-col items-center gap-1.5 text-center"
              @click="openArtist(artist)"
            >
              <span class="relative block w-full">
                <img
                  v-if="artist.coverUrl"
                  class="block aspect-square w-full rounded-full bg-surface object-cover transition-opacity duration-150 group-hover/artist:opacity-80"
                  :src="artist.coverUrl"
                  alt=""
                  loading="lazy"
                />
                <span
                  v-else
                  class="flex aspect-square w-full items-center justify-center rounded-full bg-surface text-faint transition-opacity duration-150 group-hover/artist:opacity-80"
                >
                  <Icon name="note" :size="18" />
                </span>
                <span
                  class="absolute right-0 bottom-0 flex h-6 w-6 items-center justify-center rounded-full text-on-media transition-[opacity,background-color] duration-150 group-hover/artist:opacity-100 focus-visible:opacity-100"
                  :class="artistPlayClass(artist)"
                  role="button"
                  tabindex="0"
                  :title="
                    artistSourceId === artist.id
                      ? player.state.buffering
                        ? '正在加载…'
                        : player.state.playing
                          ? '暂停'
                          : '继续播放'
                      : '直接播放这位歌手'
                  "
                  @click.stop="toggleArtist(artist)"
                  @keydown.enter.stop.prevent="toggleArtist(artist)"
                  @keydown.space.stop.prevent="toggleArtist(artist)"
                >
                  <span
                    v-if="artistSourceId === artist.id && player.state.buffering"
                    class="play-loading h-[11px]"
                  >
                    <i /><i /><i />
                  </span>
                  <Icon
                    v-else
                    :name="artistSourceId === artist.id && player.state.playing ? 'pause' : 'play'"
                    :size="13"
                  />
                </span>
              </span>
              <strong class="max-w-full text-sm font-medium ellipsis">{{ artist.name }}</strong>
              <small
                class="text-xs"
                :class="artistSourceId === artist.id ? 'text-accent' : 'text-faint'"
              >
                {{ artistSubtitle(artist) }}
              </small>
            </button>
          </div>
        </template>
      </template>
    </section>
  </ScrollArea>
</template>

<style scoped>
/* 房间里的两处动效和骨架屏走 CSS：一个是伪元素柔光，一个是按容器尺寸排的扫光。 */
.hero {
  animation: hero-in 0.32s cubic-bezier(0.22, 0.61, 0.36, 1) both;
}

/* 从左上角斜铺的强调色柔光：卡片从底色里浮出来，又不到处抢眼。 */
.hero::before {
  content: "";
  position: absolute;
  inset: 0;
  z-index: 0;
  background: radial-gradient(
    130% 130% at 0% 0%,
    color-mix(in srgb, var(--accent) 18%, transparent),
    transparent 66%
  );
  pointer-events: none;
}

.hero > * {
  position: relative;
  z-index: 1;
}

/* 正在播今日推荐时描一圈极淡的强调色，跟页头的「7 / 30」呼应。 */
.hero.live {
  box-shadow: inset 0 0 0 1px color-mix(in srgb, var(--accent) 30%, transparent);
}

@keyframes hero-in {
  from {
    opacity: 0;
    transform: translateY(8px);
  }
  to {
    opacity: 1;
    transform: none;
  }
}

/* ---- 骨架屏 ----
 * 只在首屏（feed 还没到）出现，形状照着 hero / 歌单网格 / 歌手网格排，
 * 数据到位后原地换成真内容，高度接近，不会明显跳一下。 */
.skeleton {
  --sk-base: color-mix(in srgb, var(--muted) 11%, transparent);
  --sk-glow: color-mix(in srgb, var(--muted) 20%, transparent);
}

.sk {
  display: block;
  background: linear-gradient(
    90deg,
    var(--sk-base) 25%,
    var(--sk-glow) 50%,
    var(--sk-base) 75%
  );
  background-size: 220% 100%;
  animation: sk-shimmer 1.5s ease-in-out infinite;
}

@keyframes sk-shimmer {
  from {
    background-position: 120% 0;
  }
  to {
    background-position: -120% 0;
  }
}

/* 系统开了「减少动态效果」就退化成静态色块，不做扫光。 */
@media (prefers-reduced-motion: reduce) {
  .sk {
    animation: none;
    background: var(--sk-base);
  }
}
</style>
