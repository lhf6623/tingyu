<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, ref } from "vue";
import { useRouter } from "vue-router";
import Icon from "./Icon.vue";
import { artistText, type ArtistHit, type Track } from "../api";
import WindowControls from "./WindowControls.vue";
import { useHistoryNav } from "../composables/useHistoryNav";
import { useSearch } from "../stores/useSearch";

const router = useRouter();
const { canBack, back: goBack, canForward, forward: goForward } = useHistoryNav();
const search = useSearch();
const { keyword, suggestions, artistSuggestions, suggesting, history } = search;

const open = ref(false);
const active = ref(-1);
const searchBox = ref<HTMLElement | null>(null);
const inputRef = ref<HTMLInputElement | null>(null);

let debounce: number | undefined;
/**
 * 窗口失焦后输入框仍保持 DOM 焦点，重新聚焦时 WebView 会补发一次 focus/click，
 * 把刚收起的下拉框又打开。失焦到重新聚焦后的一小段时间内抑制这条被动路径，
 * 只有用户真正重新点击输入框才打开下拉框。
 */
let suppressRefocus = false;
let refocusTimer: number | undefined;

const typed = computed(() => keyword.value.trim().length > 0);

/** 歌手段在扁平行列表里的起始下标，键盘上下移动要跨两组。 */
const artistOffset = computed(() => suggestions.value.length);

/** 可选中行数：无输入时是历史条数，有输入时是歌曲 + 歌手 + 末尾的「搜索关键词」。 */
const rowCount = computed(() =>
  typed.value ? suggestions.value.length + artistSuggestions.value.length + 1 : history.value.length,
);

function openDropdown() {
  open.value = true;
  active.value = -1;
}

function closeDropdown() {
  open.value = false;
  active.value = -1;
}

function onInput() {
  openDropdown();
  window.clearTimeout(debounce);
  debounce = window.setTimeout(() => void search.suggest(keyword.value), 350);
}

/**
 * focus 和 click 都走这里：输入框已经聚焦时再点不会触发 focus，
 * 而 Esc 收起、点拖拽区这些情况下输入框可能一直保持聚焦，只靠 focus 会打不开。
 */
function onFocus() {
  // 窗口重新聚焦的瞬间输入框会被补发事件，这次不算用户的主动搜索，不弹下拉。
  if (suppressRefocus) return;
  if (open.value) return;
  openDropdown();
  if (typed.value) void search.suggest(keyword.value);
}

function goResults(query: string) {
  const text = query.trim();
  if (!text) return;
  closeDropdown();
  void search.runSearch(text, true);
  void router.push({ name: "search" });
}

function submit() {
  goResults(keyword.value);
}

/**
 * 点放大镜进搜索页空白态，清掉输入免得带一个没有结果的词过去。
 * 搜索页现在只渲染列表，所以光标要落回输入框——否则用户得自己找框。
 */
function openSearchPage() {
  closeDropdown();
  search.reset();
  void router.push({ name: "search" });
  inputRef.value?.focus();
}

function suggestionLabel(track: Track) {
  return `${track.title} ${artistText(track)}`.trim();
}

/** 歌手行的副标题：风格 · N 首，缺哪个就少哪段。 */
function artistSub(artist: ArtistHit) {
  const parts: string[] = [];
  if (artist.style) parts.push(artist.style);
  if (artist.count) parts.push(`${artist.count} 首`);
  return parts.join(" · ");
}

/** 选中歌手就进歌手页（选中歌曲走 goResults 进搜索结果页）。 */
function openArtist(artist: ArtistHit) {
  closeDropdown();
  window.clearTimeout(debounce);
  search.remember(keyword.value);
  void router.push({ name: "artist", params: { id: artist.id } });
}

function onKeydown(event: KeyboardEvent) {
  const rows = rowCount.value;
  if (event.key === "Escape") {
    closeDropdown();
    return;
  }
  if (!open.value || rows === 0) return;
  if (event.key === "ArrowDown") {
    event.preventDefault();
    active.value = (active.value + 1) % rows;
  } else if (event.key === "ArrowUp") {
    event.preventDefault();
    active.value = active.value <= 0 ? rows - 1 : active.value - 1;
  } else if (event.key === "Enter") {
    event.preventDefault();
    if (active.value < 0) {
      submit();
      return;
    }
    if (!typed.value) {
      goResults(history.value[active.value] ?? keyword.value);
      return;
    }
    // 按行种类分派：歌曲 → 结果页，歌手 → 歌手页，剩下的就是「搜索关键词」那一行。
    const track = suggestions.value[active.value];
    if (track) {
      goResults(suggestionLabel(track));
      return;
    }
    const artist = artistSuggestions.value[active.value - artistOffset.value];
    if (artist) {
      openArtist(artist);
      return;
    }
    submit();
  }
}

/**
 * 用 pointerdown 捕获阶段判断：比 click 更早，拖拽标题栏、点窗口按钮都能立刻收起。
 * 只把搜索框（含下拉本身）当内部，标题栏其余区域一律算外部。
 */
function onDocumentPointerDown(event: PointerEvent) {
  if (!open.value) return;
  if (!searchBox.value?.contains(event.target as Node)) closeDropdown();
}

/** 点到其它应用或拖窗时浏览器窗口会失焦：收起下拉并记住这次失焦。 */
function onWindowBlur() {
  closeDropdown();
  suppressRefocus = true;
}

/**
 * 重新聚焦后输入框会补发 focus/click（acceptFirstMouse 让聚焦那次点击也进来了），
 * 留一小段时间吞掉这条被动事件；之后用户再点输入框才正常打开下拉。
 */
function onWindowFocus() {
  window.clearTimeout(refocusTimer);
  refocusTimer = window.setTimeout(() => {
    suppressRefocus = false;
  }, 250);
}

onMounted(() => {
  window.addEventListener("pointerdown", onDocumentPointerDown, true);
  window.addEventListener("blur", onWindowBlur);
  window.addEventListener("focus", onWindowFocus);
});

onBeforeUnmount(() => {
  window.clearTimeout(debounce);
  window.clearTimeout(refocusTimer);
  window.removeEventListener("pointerdown", onDocumentPointerDown, true);
  window.removeEventListener("blur", onWindowBlur);
  window.removeEventListener("focus", onWindowFocus);
});
</script>

<template>
  <header
    class="relative z-40 flex h-[var(--titlebar-h)] w-full flex-none select-none items-center gap-2.5 bg-transparent pl-4"
    data-tauri-drag-region
  >
    <div class="flex flex-none items-center gap-0.5">
      <button
        class="flex h-[26px] w-[26px] items-center justify-center rounded-sm text-muted enabled:hover:bg-surface enabled:hover:text-ink disabled:cursor-default disabled:opacity-25"
        :disabled="!canBack"
        title="返回"
        @click="goBack()"
      >
        <Icon name="back" :size="17" />
      </button>
      <button
        class="flex h-[26px] w-[26px] items-center justify-center rounded-sm text-muted enabled:hover:bg-surface enabled:hover:text-ink disabled:cursor-default disabled:opacity-25"
        :disabled="!canForward"
        title="前进"
        @click="goForward()"
      >
        <Icon name="forward" :size="17" />
      </button>
    </div>

    <div class="h-full flex-1" data-tauri-drag-region />

    <div
      ref="searchBox"
      class="absolute left-1/2 top-1/2 flex h-7 w-[280px] -translate-x-1/2 -translate-y-1/2 items-center gap-1.5 rounded-md bg-surface px-[11px] text-faint transition-colors focus-within:bg-shell"
    >
      <button class="flex items-center text-faint hover:text-ink" title="打开搜索页" @click="openSearchPage">
        <Icon name="search" :size="15" />
      </button>
      <input
        ref="inputRef"
        v-model="keyword"
        class="min-w-0 flex-1 text-sm text-ink"
        type="text"
        placeholder="搜索歌曲、艺人"
        spellcheck="false"
        @focus="onFocus"
        @click="onFocus"
        @input="onInput"
        @keydown="onKeydown"
      />

      <div
        v-if="open"
        class="absolute -right-2 top-[calc(100%+6px)] max-h-[360px] w-[340px] overflow-y-auto rounded-lg bg-panel p-1.5 shadow-pop"
      >
        <template v-if="!typed">
          <template v-if="history.length">
            <div class="flex items-center justify-between px-2 pt-1 pb-1.5 text-xs text-faint">
              <span>最近搜索</span>
              <button class="hover:text-danger" @click="search.clearHistory()">清空</button>
            </div>
            <button
              v-for="(item, index) in history"
              :key="item"
              class="flex w-full items-center gap-2 rounded-sm px-2 py-1.5 text-left text-ink hover:bg-surface"
              :class="{ 'bg-surface': active === index }"
              @mousedown.prevent="goResults(item)"
            >
              <span class="text-sm ellipsis">{{ item }}</span>
            </button>
          </template>
          <div v-else class="px-2 py-2.5 text-sm text-faint">输入关键词开始搜索</div>
        </template>

        <template v-else>
          <div
            v-if="suggesting && !suggestions.length && !artistSuggestions.length"
            class="px-2 py-2.5 text-sm text-faint"
          >
            搜索中…
          </div>

          <template v-if="suggestions.length">
            <div class="flex items-center justify-between px-2 pt-1 pb-1.5 text-xs text-faint">
              <span>歌曲</span>
            </div>
            <button
              v-for="(track, index) in suggestions"
              :key="`track-${track.id}`"
              class="flex w-full items-center gap-2 rounded-sm px-2 py-1.5 text-left text-ink hover:bg-surface"
              :class="{ 'bg-surface': active === index }"
              @mousedown.prevent="goResults(suggestionLabel(track))"
            >
              <span class="flex min-w-0 flex-col">
                <span class="text-sm ellipsis">{{ track.title }}</span>
                <span class="text-xs text-faint ellipsis">{{ artistText(track) }}</span>
              </span>
            </button>
          </template>

          <template v-if="artistSuggestions.length">
            <div
              class="mt-1 flex items-center justify-between border-t border-solid border-[color-mix(in_srgb,var(--text)_8%,transparent)] px-2 pt-2 pb-1.5 text-xs text-faint"
            >
              <span>歌手</span>
            </div>
            <button
              v-for="(artist, index) in artistSuggestions"
              :key="`artist-${artist.id}`"
              class="flex w-full items-center gap-2 rounded-sm px-2 py-1.5 text-left text-ink hover:bg-surface"
              :class="{ 'bg-surface': active === artistOffset + index }"
              @mousedown.prevent="openArtist(artist)"
            >
              <img
                v-if="artist.coverUrl"
                class="h-6 w-6 flex-none rounded-full bg-shell object-cover"
                :src="artist.coverUrl"
                alt=""
              />
              <span
                v-else
                class="flex h-6 w-6 flex-none items-center justify-center rounded-full bg-shell text-faint"
              >
                <Icon name="person" :size="13" />
              </span>
              <span class="flex min-w-0 flex-col">
                <span class="text-sm ellipsis">{{ artist.name }}</span>
                <span v-if="artistSub(artist)" class="text-xs text-faint ellipsis">{{ artistSub(artist) }}</span>
              </span>
            </button>
          </template>

          <button
            class="flex w-full items-center gap-2 rounded-sm px-2 py-1.5 text-left text-sm text-muted hover:bg-surface"
            :class="{ 'bg-surface': active === rowCount - 1 }"
            @mousedown.prevent="submit()"
          >
            搜索 “{{ keyword }}”
          </button>
        </template>
      </div>
    </div>

    <WindowControls />
  </header>
</template>
