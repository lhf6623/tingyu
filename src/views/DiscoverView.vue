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
const currentIndex = computed(() =>
  playingDaily.value ? player.state.cursor : -1,
);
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
    <section class="page">
      <div
        v-if="!feed && (loading || booting)"
        class="skeleton"
        role="status"
        aria-label="正在为你生成今日推荐"
      >
        <div class="sk-hero" aria-hidden="true">
          <div class="sk-lead">
            <span class="sk sk-art" />
            <span class="sk-copy">
              <span class="sk sk-eyebrow" />
              <span class="sk sk-heading" />
              <span class="sk sk-sub" />
            </span>
          </div>
          <div class="sk-actions">
            <span class="sk sk-btn wide" />
            <span class="sk sk-btn" />
            <span class="sk sk-btn narrow" />
          </div>
        </div>

        <div class="sk sk-section" aria-hidden="true" />
        <div class="sk-posts" aria-hidden="true">
          <div v-for="n in 12" :key="n" class="sk-post">
            <span class="sk sk-cover" />
            <span class="sk sk-name" />
          </div>
        </div>

        <div class="sk sk-section" aria-hidden="true" />
        <div class="sk-artists" aria-hidden="true">
          <div v-for="n in 6" :key="n" class="sk-artist">
            <span class="sk sk-face" />
            <span class="sk sk-name" />
            <span class="sk sk-meta" />
          </div>
        </div>
      </div>

      <div v-else-if="!feed" class="state">
        <p>今日推荐暂时不可用。</p>
        <button class="btn-ghost" @click="discover.load()">重试</button>
      </div>

      <template v-else>
        <div class="hero" :class="{ live: playingDaily }">
          <div class="hero-lead">
            <!-- 2×2 拼贴而不是单张：这是 30 首的合集，用第一首代言会误导。 -->
            <span v-if="daily.length" class="hero-art" aria-hidden="true">
              <i
                v-for="(cover, at) in heroCovers"
                :key="at"
                class="cell"
                :style="cover ? { backgroundImage: `url(${cover})` } : undefined"
              />
            </span>
            <!-- 标题是最容易点的地方，所以它也能展开列表；按钮留给习惯看按钮的人。 -->
            <div
              class="hero-text"
              role="button"
              tabindex="0"
              title="打开今日推荐"
              @click="openDaily"
              @keydown.enter.prevent="openDaily"
              @keydown.space.prevent="openDaily"
            >
              <p class="eyebrow">
                Today · {{ dayText }}
                <span v-if="currentIndex >= 0" class="live">
                  <i class="dot" :class="{ paused: !player.state.playing }" />
                  {{ currentIndex + 1 }} / {{ daily.length }}
                </span>
              </p>
              <h2 v-if="daily.length">今日推荐 <em class="count">{{ daily.length }}</em> 首</h2>
              <h2 v-else>还没有可以推荐的歌</h2>
              <p class="sub">{{ subText }}</p>
            </div>
          </div>
          <div class="actions">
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
          <h3 class="section">精选歌单</h3>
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
          <h3 class="section">你的常听歌手</h3>
          <div class="artists">
            <button
              v-for="artist in feed.artists"
              :key="artist.id"
              class="artist"
              @click="openArtist(artist)"
            >
              <span class="art">
                <img
                  v-if="artist.coverUrl"
                  class="face"
                  :src="artist.coverUrl"
                  alt=""
                  loading="lazy"
                />
                <span v-else class="face placeholder">
                  <Icon name="note" :size="18" />
                </span>
                <span
                  class="play"
                  :class="{
                    on: artistSourceId === artist.id,
                    busy: busyArtist === artist.id,
                    loading: artistSourceId === artist.id && player.state.buffering,
                  }"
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
                    class="play-loading"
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
              <strong class="ellipsis">{{ artist.name }}</strong>
              <small :class="{ live: artistSourceId === artist.id }">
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
.page {
  /* 显式块级：子块（hero、网格）必须按容器宽度排，不跟着内容伸缩。 */
  display: block;
  padding-bottom: 24px;
}

.state {
  display: flex;
  flex-direction: column;
  align-items: flex-start;
  gap: 10px;
  padding: 40px 0;
  font-size: var(--fs-sm);
  color: var(--faint);
}

/* ---- 骨架屏 ----
 * 只在首屏（feed 还没到）出现，形状照着 hero / 歌单网格 / 歌手网格排，
 * 数据到位后原地换成真内容，高度接近，不会明显跳一下。 */
.skeleton {
  --sk-base: color-mix(in srgb, var(--muted) 11%, transparent);
  --sk-glow: color-mix(in srgb, var(--muted) 20%, transparent);
  padding-bottom: 8px;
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
  border-radius: var(--r-sm);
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

.sk-hero {
  display: flex;
  align-items: flex-end;
  justify-content: space-between;
  gap: 16px;
  flex-wrap: wrap;
  padding: 18px 20px;
  border-radius: var(--r-lg);
  background: var(--surface);
}

.sk-lead {
  display: flex;
  align-items: center;
  gap: 14px;
  min-width: 0;
}

.sk-art {
  width: 56px;
  height: 56px;
  flex: none;
  border-radius: var(--r-md);
}

.sk-copy {
  display: flex;
  flex-direction: column;
  gap: 8px;
  min-width: 0;
}

.sk-eyebrow {
  width: 92px;
  height: 8px;
  border-radius: var(--r-xs);
}

.sk-heading {
  width: 168px;
  height: 22px;
  border-radius: var(--r-xs);
}

.sk-sub {
  width: 246px;
  max-width: 100%;
  height: 10px;
  border-radius: var(--r-xs);
}

.sk-actions {
  display: flex;
  gap: 8px;
  flex: none;
  flex-wrap: wrap;
}

.sk-btn {
  width: 82px;
  height: 30px;
  border-radius: var(--r-md);
}

.sk-btn.wide {
  width: 92px;
}

.sk-btn.narrow {
  width: 64px;
}

.sk-section {
  width: 64px;
  height: 12px;
  border-radius: var(--r-xs);
  margin: 22px 0 10px;
}

.sk-posts {
  display: grid;
  grid-template-columns: repeat(auto-fill, minmax(132px, 1fr));
  gap: 16px 14px;
}

.sk-post {
  display: flex;
  flex-direction: column;
  gap: 6px;
  min-width: 0;
}

.sk-cover {
  width: 100%;
  aspect-ratio: 1;
  border-radius: var(--r-md);
}

.sk-name {
  width: 72%;
  height: 10px;
  border-radius: var(--r-xs);
}

.sk-meta {
  width: 38%;
  height: 8px;
  border-radius: var(--r-xs);
}

.sk-artists {
  display: grid;
  grid-template-columns: repeat(auto-fill, minmax(96px, 1fr));
  gap: 16px 14px;
}

.sk-artist {
  display: flex;
  flex-direction: column;
  align-items: center;
  gap: 6px;
}

.sk-face {
  width: 100%;
  aspect-ratio: 1;
  border-radius: 50%;
}

.sk-artist .sk-name {
  width: 58%;
}

.sk-artist .sk-meta {
  width: 40%;
}

/* 系统开了「减少动态效果」就退化成静态色块，不做扫光。 */
@media (prefers-reduced-motion: reduce) {
  .sk {
    animation: none;
    background: var(--sk-base);
  }
}

.hero {
  position: relative;
  overflow: hidden;
  /* 必须占满内容区：宽度一旦跟着文字走，副标题一换成「正在播放 · 歌名」卡片就会缩。
   * align-self 兜住「父级恰好处在 flex 布局里」的情况。 */
  width: 100%;
  align-self: stretch;
  display: flex;
  align-items: flex-end;
  justify-content: space-between;
  gap: 16px;
  flex-wrap: wrap;
  padding: 18px 20px;
  border-radius: var(--r-lg);
  background: var(--surface);
  /* 进场时轻轻浮起一次。「换一批」不重播（DOM 没重建），但 KeepAlive 切回本页会重播，
   * 当作一次页面转场；觉得晃就去掉这行。 */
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

.hero-text {
  min-width: 0;
  cursor: pointer;
  border-radius: var(--r-sm);
  outline-offset: 4px;
}

/* 封面拼贴 + 文字块横排，封面相对三行文字垂直居中。 */
.hero-lead {
  display: flex;
  align-items: center;
  gap: 14px;
  min-width: 0;
}

/* 2×2 拼贴：缝用主题分隔色，缺图的格子是 surface 底，不会出现空洞。 */
.hero-art {
  display: grid;
  grid-template-columns: repeat(2, 1fr);
  grid-template-rows: repeat(2, 1fr);
  gap: 1px;
  flex: none;
  width: 56px;
  height: 56px;
  border-radius: var(--r-md);
  overflow: hidden;
  background: var(--line-strong);
  /* 拼贴像一张实体卡片贴在柔光上，阴影压得很轻。 */
  box-shadow: 0 2px 6px rgba(38, 34, 26, 0.1), 0 8px 18px rgba(38, 34, 26, 0.12);
}

.cell {
  background-color: var(--surface);
  background-position: center;
  background-size: cover;
}

.hero-text h2 {
  margin: 2px 0 6px;
  font-size: var(--fs-2xl);
  font-weight: 500;
  letter-spacing: -0.01em;
  transition: color 0.13s ease;
}

/* 数字单独染强调色：一眼看到今天有多少首，也给标题一个视觉落点。 */
.hero-text h2 .count {
  font-style: normal;
  color: var(--accent);
}

.hero-text:hover h2 {
  color: var(--accent);
}

.eyebrow {
  display: flex;
  align-items: center;
  gap: 8px;
  font-size: var(--fs-xs);
  letter-spacing: 0.08em;
  color: var(--faint);
}

/* 「正在听今日推荐」的常驻标记：列表收起时，页面靠这里告诉用户在听哪一首。 */
.live {
  display: inline-flex;
  align-items: center;
  gap: 5px;
  letter-spacing: 0;
  color: var(--accent);
  font-variant-numeric: tabular-nums;
}

.dot {
  width: 5px;
  height: 5px;
  border-radius: 50%;
  background: currentColor;
  animation: live-pulse 1.8s ease-in-out infinite;
}

/* 暂停时不能继续闪，否则像是在播。 */
.dot.paused {
  animation: none;
  opacity: 0.45;
}

@keyframes live-pulse {
  0%,
  100% {
    opacity: 1;
  }
  50% {
    opacity: 0.35;
  }
}

.sub {
  font-size: var(--fs-sm);
  color: var(--muted);
  max-width: 46ch;
}

.actions {
  display: flex;
  gap: 8px;
  flex: none;
  flex-wrap: wrap;
}

.section {
  margin: 22px 0 10px;
  font-size: var(--fs-sm);
  font-weight: 500;
  color: var(--muted);
}

.artists {
  display: grid;
  grid-template-columns: repeat(auto-fill, minmax(96px, 1fr));
  gap: 16px 14px;
}

.artist {
  display: flex;
  flex-direction: column;
  align-items: center;
  gap: 6px;
  min-width: 0;
  text-align: center;
}

.art {
  position: relative;
  display: block;
  width: 100%;
}

.face {
  display: block;
  width: 100%;
  aspect-ratio: 1;
  border-radius: 50%;
  object-fit: cover;
  background: var(--surface);
  transition: opacity 0.15s ease;
}

/* 头像右下角的小播放键：hover 才出现，正在播 / 暂停时常驻。 */
.play {
  position: absolute;
  right: 0;
  bottom: 0;
  display: flex;
  align-items: center;
  justify-content: center;
  width: 24px;
  height: 24px;
  border-radius: 50%;
  color: var(--on-media);
  background: var(--scrim);
  opacity: 0;
  transition: opacity 0.13s ease, background 0.13s ease;
}

.artist:hover .play,
.play.on,
.play:focus-visible {
  opacity: 1;
}

.play:hover {
  background: var(--scrim-strong);
}

.play.on {
  background: var(--accent);
}

.play.busy {
  opacity: 0.5;
  pointer-events: none;
}

/* 取流中：和「正在播」一样常驻，显示音条 */
.play.loading {
  opacity: 1;
  pointer-events: none;
}

.play .play-loading {
  height: 11px;
}

small.live {
  color: var(--accent);
}

.artist:hover .face {
  opacity: 0.82;
}

.placeholder {
  display: flex;
  align-items: center;
  justify-content: center;
  color: var(--faint);
}

.artist strong {
  max-width: 100%;
  font-size: var(--fs-sm);
  font-weight: 500;
}

.artist small {
  font-size: var(--fs-xs);
  color: var(--faint);
}
</style>
