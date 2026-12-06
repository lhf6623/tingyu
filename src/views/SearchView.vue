<script setup lang="ts">
import { computed, onActivated, onMounted } from "vue";
import TrackList from "../components/TrackList.vue";
import { type Track } from "../api";
import { useInfiniteScroll } from "../composables/useInfiniteScroll";
import { usePlayer } from "../stores/usePlayer";
import { useSearch } from "../stores/useSearch";
import ScrollArea from "../components/ScrollArea.vue";

const player = usePlayer();
const { current } = player;
const search = useSearch();
const { keyword, submitted, results, loading, hasMore } = search;

/**
 * 这个页面只负责「列表」。输入框只有标题栏那一个，
 * 不再在页内放第二个入口，免得用户以为还要再输一遍才能看到结果。
 */
const heading = computed(() => submitted.value);

/** 只有真的搜过才说「没找到」；光有关键词还没搜过，得提示去哪儿输入。 */
const emptyText = computed(() =>
  submitted.value ? "没有找到相关歌曲" : "在标题栏搜索框里输入歌名或歌手，选中候选即可查看结果",
);

/**
 * 兜底对账：候选点击与页面挂载存在竞争——`keyword` 已经有值但结果还没提交时，
 * 页面会停在空白列表上（用户还得手动再搜一次）。进页面时补一次搜索。
 */
function reconcile() {
  const text = keyword.value.trim();
  if (!text || text === submitted.value) return;
  void search.runSearch(text, true);
}

onMounted(reconcile);
onActivated(reconcile);

function loadMore() {
  void search.runSearch(submitted.value, false);
}

const { sentinel } = useInfiniteScroll(() => hasMore.value && !loading.value, loadMore);

function play(track: Track, index: number) {
  player.playList(results.value, index);
}
</script>

<template>
  <ScrollArea class="sa-page">
    <section class="page">
      <header class="result-head">
        <h2 class="ellipsis">{{ heading ? `“${heading}”` : "搜索" }}</h2>
        <span v-if="results.length" class="count">已加载 {{ results.length }} 首</span>
      </header>

      <TrackList
        :tracks="results"
        :current-id="current?.id"
        :loading="loading && !results.length"
        :empty-text="emptyText"
        @play="play"
      />

      <!-- 首屏由 TrackList 显示加载中，这里只管翻页，避免两处同时出现 -->
      <div v-if="loading ? results.length > 0 : hasMore" ref="sentinel" class="sentinel">
        <span v-if="loading">加载中…</span>
      </div>
    </section>
  </ScrollArea>
</template>

<style scoped>
.page {
  display: flex;
  flex-direction: column;
  height: 100%;
  padding-bottom: 24px;
  min-height: 0;
}

.result-head {
  display: flex;
  align-items: baseline;
  gap: 10px;
  margin-bottom: 8px;
  min-width: 0;
}

.result-head h2 {
  font-size: var(--fs-lg);
  font-weight: 500;
  min-width: 0;
}

.count {
  flex: none;
  font-size: var(--fs-xs);
  color: var(--faint);
}

.sentinel {
  display: flex;
  justify-content: center;
  align-items: center;
  min-height: 48px;
  font-size: var(--fs-sm);
  color: var(--faint);
}
</style>
