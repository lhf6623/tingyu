<script setup lang="ts">
import { onActivated, onMounted, ref } from "vue";
import TrackList from "../components/TrackList.vue";
import Icon from "../components/Icon.vue";
import { api, errorText, type Track } from "../api";
import { usePlayer } from "../stores/usePlayer";
import { useToast } from "../stores/useToast";
import ScrollArea from "../components/ScrollArea.vue";

const player = usePlayer();
const { current } = player;
const toast = useToast();

const recent = ref<Track[]>([]);
const loading = ref(false);
const loaded = ref(false);
const loadError = ref(false);

async function loadRecent() {
  if (loading.value) return;
  loading.value = true;
  loadError.value = false;
  try {
    recent.value = await api.recent();
    loaded.value = true;
  } catch (error) {
    loadError.value = true;
    toast.error(`加载播放记录失败：${errorText(error)}`);
  } finally {
    loading.value = false;
  }
}

// 首次挂载拉一次；之后每次从别的页面切回来都重新拉——
// 本软件内播放会上报到账号历史，切回来必须看到刚听的那首，而不是进来时的那份快照。
onMounted(() => {
  if (!loaded.value) void loadRecent();
});
onActivated(() => {
  if (loaded.value) void loadRecent();
});

const source = { type: "history" as const, id: "account" };

function play(track: Track, index: number) {
  player.playList(recent.value, index, source);
}

function playAll() {
  if (recent.value.length) player.playList(recent.value, 0, source);
}
</script>

<template>
  <ScrollArea class="sa-page">
    <section class="page pb-6">
      <header class="mb-2 flex items-baseline gap-2.5">
        <h2 class="text-lg font-medium">播放记录</h2>
        <span v-if="recent.length" class="text-sm text-faint">{{ recent.length }} 首</span>
        <div class="flex-1" />
        <button class="btn-ghost" :disabled="loading" @click="loadRecent">
          {{ loading ? "加载中…" : "刷新" }}
        </button>
        <button
          class="btn-primary"
          :disabled="!recent.length || player.isLoadingSource(source)"
          @click="playAll"
        >
          <span v-if="player.isLoadingSource(source)" class="play-loading">
            <i /><i /><i />
          </span>
          <Icon v-else name="play" :size="14" />
          {{ player.isLoadingSource(source) ? "正在加载…" : "播放全部" }}
        </button>
      </header>

      <p class="mb-3 text-xs text-faint">来自账号的最近播放，只读展示。</p>

      <TrackList
        :tracks="recent"
        :current-id="current?.id"
        :show-album="false"
        :dense="true"
        :loading="!loaded && loading"
        empty-text="账号里还没有播放记录"
        @play="play"
      />

      <div v-if="loadError && loaded" class="flex min-h-[44px] items-center justify-center text-sm text-faint">
        <button class="btn-ghost" @click="loadRecent">加载失败，点击重试</button>
      </div>
    </section>
  </ScrollArea>
</template>
