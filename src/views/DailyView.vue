<script setup lang="ts">
import { computed, onActivated, onMounted } from "vue";
import DetailHeader from "../components/DetailHeader.vue";
import TrackList from "../components/TrackList.vue";
import type { Track } from "../api";
import { useDiscover } from "../composables/useDiscover";
import { usePlayer } from "../composables/usePlayer";
import ScrollArea from "../components/ScrollArea.vue";

const player = usePlayer();
const { current } = player;
// 与发现页共用同一份数据：换了一批，点进来看到的就是新的一批。
const discover = useDiscover();
const { feed, feedId, loading } = discover;

const tracks = computed(() => feed.value?.daily.tracks ?? []);
const day = computed(() => feed.value?.daily.day ?? "");
const source = computed(() => feed.value?.daily.source);

/** 2×2 拼贴：取有封面的前 4 首，和发现页 hero 上那块一致，只是放大到 96。 */
const covers = computed(() => {
  const list = tracks.value
    .map((track) => track.coverUrl)
    .filter((url): url is string => Boolean(url))
    .slice(0, 4);
  return Array.from({ length: 4 }, (_, at) => list[at] ?? "");
});

const subtitle = computed(() => (day.value ? `Today · ${day.value}` : ""));
const meta = computed(() => {
  const base = `${tracks.value.length} 首`;
  return source.value === "favorites" ? `${base} · 收藏还不够多，先用你自己的歌顶上` : base;
});

onMounted(() => void discover.ensure());
onActivated(() => void discover.ensure());

function playAll() {
  if (tracks.value.length) {
    player.playList(tracks.value, 0, { type: "discover", id: feedId.value });
  }
}

function play(_track: Track, index: number) {
  player.playList(tracks.value, index, { type: "discover", id: feedId.value });
}
</script>

<template>
  <ScrollArea class="sa-page">
    <section class="page">
      <DetailHeader
        v-if="feed"
        :covers="covers"
        title="今日推荐"
        :subtitle="subtitle"
        :meta="meta"
        :playable="!!tracks.length"
        :loading="player.isLoadingSource({ type: 'discover', id: feedId })"
        @play-all="playAll"
      />

      <div v-if="!feed" class="state">
        <p v-if="loading">正在为你生成今日推荐…</p>
        <template v-else>
          <p>今日推荐暂时不可用。</p>
          <button class="btn-ghost" @click="discover.load()">重试</button>
        </template>
      </div>

      <TrackList
        v-else
        :tracks="tracks"
        :current-id="current?.id"
        empty-text="收藏一些歌曲后，这里会出现为你挑的歌"
        @play="play"
      />
    </section>
  </ScrollArea>
</template>

<style scoped>
.page {
  padding-bottom: 24px;
}

.state {
  display: flex;
  flex-direction: column;
  align-items: flex-start;
  gap: 10px;
  padding: 40px 0;
  font-size: 12px;
  color: var(--faint);
}
</style>
