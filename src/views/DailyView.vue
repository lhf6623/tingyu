<script setup lang="ts">
import { computed, onActivated, onMounted } from "vue";
import DetailHeader from "../components/DetailHeader.vue";
import TrackList from "../components/TrackList.vue";
import { useListPlayback } from "../composables/useListPlayback";
import { dailyCovers, useDiscover } from "../stores/useDiscover";
import { usePlayer } from "../stores/usePlayer";
import ScrollArea from "../components/ScrollArea.vue";

const player = usePlayer();
const { current } = player;
// 与发现页共用同一份数据：换了一批，点进来看到的就是新的一批。
const discover = useDiscover();
const { feed, feedId, loading } = discover;

const tracks = computed(() => feed.value?.daily.tracks ?? []);
const day = computed(() => feed.value?.daily.day ?? "");
const source = computed(() => feed.value?.daily.source);

/** 2×2 拼贴：和发现页 hero 共用同一份素材，只是这里放大到 96。 */
const covers = computed(() => dailyCovers(feed.value));

const subtitle = computed(() => (day.value ? `Today · ${day.value}` : ""));
const meta = computed(() => {
  const base = `${tracks.value.length} 首`;
  return source.value === "favorites" ? `${base} · 收藏还不够多，先用你自己的歌顶上` : base;
});

onMounted(() => void discover.ensure());
onActivated(() => void discover.ensure());

const { play, playAll } = useListPlayback(() => tracks.value, () => ({
  type: "discover",
  id: feedId.value,
}));
</script>

<template>
  <ScrollArea class="sa-page">
    <section class="page pb-6">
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

      <div v-if="!feed" class="flex flex-col items-start gap-2.5 py-10 text-sm text-faint">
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
