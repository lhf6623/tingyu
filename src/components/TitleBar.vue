<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, ref } from "vue";
import Icon from "./Icon.vue";
import { artistText, type ArtistHit, type Track } from "../api";
import { useNav } from "../composables/useNav";
import { useSearch } from "../composables/useSearch";
import { useWindowControls } from "../composables/useWindowControls";

const nav = useNav();
const { canBack, back: goBack, canForward, forward: goForward } = nav;
const search = useSearch();
const { keyword, suggestions, artistSuggestions, suggesting, history } = search;

const open = ref(false);
const active = ref(-1);
const searchBox = ref<HTMLElement | null>(null);
const inputRef = ref<HTMLInputElement | null>(null);

const { maximized, minimize, toggleMaximize, close } = useWindowControls();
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
  nav.goRoot({ name: "search" });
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
  nav.goRoot({ name: "search" });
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
  nav.go({ name: "artist", id: artist.id, title: artist.name });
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
  <header class="titlebar" data-tauri-drag-region>
    <div class="history">
      <button class="nav-btn" :disabled="!canBack" title="返回" @click="goBack()">
        <Icon name="back" :size="17" />
      </button>
      <button class="nav-btn" :disabled="!canForward" title="前进" @click="goForward()">
        <Icon name="forward" :size="17" />
      </button>
    </div>

    <div class="drag" data-tauri-drag-region />

    <div ref="searchBox" class="search">
      <button class="search-btn" title="打开搜索页" @click="openSearchPage">
        <Icon name="search" :size="15" />
      </button>
      <input
        ref="inputRef"
        v-model="keyword"
        type="text"
        placeholder="搜索歌曲、艺人"
        spellcheck="false"
        @focus="onFocus"
        @click="onFocus"
        @input="onInput"
        @keydown="onKeydown"
      />

      <div v-if="open" class="dropdown">
        <template v-if="!typed">
          <template v-if="history.length">
            <div class="dd-head">
              <span>最近搜索</span>
              <button class="dd-clear" @click="search.clearHistory()">清空</button>
            </div>
            <button
              v-for="(item, index) in history"
              :key="item"
              class="dd-row"
              :class="{ active: active === index }"
              @mousedown.prevent="goResults(item)"
            >
              <span class="dd-title ellipsis">{{ item }}</span>
            </button>
          </template>
          <div v-else class="dd-empty">输入关键词开始搜索</div>
        </template>

        <template v-else>
          <div v-if="suggesting && !suggestions.length && !artistSuggestions.length" class="dd-empty">
            搜索中…
          </div>

          <template v-if="suggestions.length">
            <div class="dd-head"><span>歌曲</span></div>
            <button
              v-for="(track, index) in suggestions"
              :key="`track-${track.id}`"
              class="dd-row"
              :class="{ active: active === index }"
              @mousedown.prevent="goResults(suggestionLabel(track))"
            >
              <span class="dd-text">
                <span class="dd-title ellipsis">{{ track.title }}</span>
                <span class="dd-sub ellipsis">{{ artistText(track) }}</span>
              </span>
            </button>
          </template>

          <template v-if="artistSuggestions.length">
            <div class="dd-head group"><span>歌手</span></div>
            <button
              v-for="(artist, index) in artistSuggestions"
              :key="`artist-${artist.id}`"
              class="dd-row"
              :class="{ active: active === artistOffset + index }"
              @mousedown.prevent="openArtist(artist)"
            >
              <img v-if="artist.coverUrl" class="dd-avatar" :src="artist.coverUrl" alt="" />
              <span v-else class="dd-avatar dd-avatar-empty">
                <Icon name="person" :size="13" />
              </span>
              <span class="dd-text">
                <span class="dd-title ellipsis">{{ artist.name }}</span>
                <span v-if="artistSub(artist)" class="dd-sub ellipsis">{{ artistSub(artist) }}</span>
              </span>
            </button>
          </template>

          <button
            class="dd-row dd-search"
            :class="{ active: active === rowCount - 1 }"
            @mousedown.prevent="submit()"
          >
            搜索 “{{ keyword }}”
          </button>
        </template>
      </div>
    </div>

    <div class="controls">
      <button class="ctl" title="最小化" @click="minimize">
        <Icon name="win-min" :size="15" />
      </button>
      <button class="ctl" :title="maximized ? '还原' : '最大化'" @click="toggleMaximize">
        <Icon :name="maximized ? 'win-restore' : 'win-max'" :size="15" />
      </button>
      <button class="ctl close" title="关闭" @click="close">
        <Icon name="close" :size="15" />
      </button>
    </div>
  </header>
</template>

<style scoped>
.titlebar {
  display: flex;
  align-items: center;
  gap: 10px;
  width: 100%;
  height: var(--titlebar-h);
  flex: none;
  padding-left: 16px;
  /* 标题栏属于第二层面板内部，沿用面板底色，不再画下边线 */
  background: transparent;
  user-select: none;
  position: relative;
  z-index: 40;
}

.history {
  display: flex;
  align-items: center;
  gap: 2px;
  flex: none;
}

.nav-btn {
  display: flex;
  align-items: center;
  justify-content: center;
  width: 26px;
  height: 26px;
  border-radius: var(--r-sm);
  color: var(--muted);
}

.nav-btn:hover:not(:disabled) {
  color: var(--text);
  background: var(--surface);
}

.nav-btn:disabled {
  opacity: 0.25;
  cursor: default;
}

.drag {
  flex: 1;
  height: 100%;
}

.search {
  /* 绝对定位居中：左右两侧的剩余空间全部留给拖拽区，搜索框不参与 flex 分配。 */
  position: absolute;
  left: 50%;
  top: 50%;
  transform: translate(-50%, -50%);
  display: flex;
  align-items: center;
  gap: 6px;
  height: 28px;
  width: 280px;
  padding: 0 11px;
  border-radius: var(--r-md);
  color: var(--faint);
  /* 输入框靠色块凹陷表达，聚焦时再沉一档，不用描边 */
  background: var(--surface);
  transition: background 0.14s ease;
}

.search:focus-within {
  background: var(--base);
}

.search-btn {
  display: flex;
  align-items: center;
  color: var(--faint);
}

.search-btn:hover {
  color: var(--text);
}

.search input {
  flex: 1;
  min-width: 0;
  font-size: 12.5px;
  color: var(--text);
}

.dropdown {
  position: absolute;
  top: calc(100% + 6px);
  right: -8px;
  width: 340px;
  max-height: 360px;
  overflow-y: auto;
  padding: 6px;
  background: var(--bg);
  border-radius: var(--r-lg);
  box-shadow: var(--pop-shadow);
}

.dd-head {
  display: flex;
  align-items: center;
  justify-content: space-between;
  padding: 4px 8px 6px;
  font-size: 11px;
  color: var(--faint);
}

/* 第二组（歌手）用一条细线跟上方的歌曲区分层，比加粗标题更轻。 */
.dd-head.group {
  margin-top: 4px;
  padding-top: 8px;
  border-top: 1px solid color-mix(in srgb, var(--text) 8%, transparent);
}

.dd-clear:hover {
  color: var(--danger);
}

.dd-row {
  display: flex;
  align-items: center;
  gap: 9px;
  width: 100%;
  padding: 7px 8px;
  border-radius: var(--r-sm);
  text-align: left;
  color: var(--text);
}

.dd-row:hover,
.dd-row.active {
  background: var(--surface);
}

.dd-avatar {
  flex: none;
  width: 24px;
  height: 24px;
  border-radius: 50%;
  object-fit: cover;
  background: var(--base);
}

.dd-avatar-empty {
  display: flex;
  align-items: center;
  justify-content: center;
  color: var(--faint);
}

.dd-text {
  display: flex;
  flex-direction: column;
  min-width: 0;
}

.dd-title {
  font-size: 12.5px;
}

.dd-sub {
  font-size: 11px;
  color: var(--faint);
}

.dd-search {
  font-size: 12px;
  color: var(--muted);
}

.dd-empty {
  padding: 10px 8px;
  font-size: 12px;
  color: var(--faint);
}

.controls {
  display: flex;
  align-items: stretch;
  height: 100%;
  flex: none;
}

.ctl {
  display: flex;
  align-items: center;
  justify-content: center;
  width: 44px;
  color: var(--muted);
}

.ctl:hover {
  color: var(--text);
  background: var(--surface);
}

.ctl.close:hover {
  color: #fff;
  background: #c8443c;
}
</style>
