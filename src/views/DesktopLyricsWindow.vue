<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, reactive, ref, watch } from "vue";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import Icon from "../components/Icon.vue";
import {
  api,
  artistText,
  DESKTOP_LYRICS_EVENTS,
  PLAYER_EVENTS,
  type DesktopLyricsSettings,
  type DesktopLyricsStatus,
  type LyricLine,
  type LyricsDoc,
  type PlaybackState,
  type PlayerSnapshot,
  type Track,
} from "../api";
import { normalizeLyricsDoc } from "../lyricsDoc";
import {
  DEFAULT_DESKTOP_LYRICS_SETTINGS,
  hexToRgb,
  lyricFontStack,
  rgbaFromHex,
} from "../lyricsStyle";

/**
 * 桌面歌词窗口的根组件。
 *
 * 这个窗口不走路由 / 登录外壳：它只做两件事——把播放器事件里的当前行画出来，
 * 以及提供「锁定 / 关闭」两个窗口级操作。播放时钟仍归 Rust，换歌时由
 * player-track 广播一份完整现场；窗口隐藏期间不取歌词，重新显示时再追平。
 *
 * 外观设置由 Rust 广播；这里只消费，不反向保存。第一帧先保持透明，等设置
 * 读到后再淡入，避免自定义颜色先闪一下默认样式。
 */
const track = ref<Track | null>(null);
const position = ref(0);
const buffering = ref(false);
const lyrics = ref<LyricsDoc | null>(null);
const lyricsLoading = ref(false);
const locked = ref(false);
const shown = ref(true);
const hovered = ref(false);
const lockedBadge = ref(false);
const lastSeq = ref(0);
const ready = ref(false);
const settings = reactive<DesktopLyricsSettings>({ ...DEFAULT_DESKTOP_LYRICS_SETTINGS });

let lockedBadgeTimer: number | undefined;
let readyFallback: number | undefined;
let lyricsSeq = 0;
let loadingForId: string | null = null;
let settingsRevision = 0;
const lyricCache = new Map<string, LyricsDoc | null>();
let unlisteners: UnlistenFn[] = [];

const isClear = computed(() => settings.backgroundOpacity <= 0.001);

/**
 * 颜色/字号/字体全部走 CSS 变量：设置页预览和歌词窗共用同一套计算，
 * 修改后不需要重建 DOM，只改根节点上的变量即可。
 */
const deckStyle = computed<Record<string, string>>(() => {
  const textRgb = hexToRgb(settings.textColor);
  const background = rgbaFromHex(settings.backgroundColor, settings.backgroundOpacity, [18, 18, 23]);
  return {
    "--lyrics-font-family": lyricFontStack(settings.fontFamily),
    "--lyrics-font-size": String(settings.fontSize) + "px",
    "--lyrics-text-rgb": textRgb,
    "--lyrics-surface": background,
  };
});

function hasText(line: { text: string; translation?: string }): boolean {
  return line.text.trim().length > 0 || (line.translation ?? "").trim().length > 0;
}

/** 桌面歌词只展示有时间轴的正文行；纯文本歌词退回静态展示。 */
const visibleLines = computed(() => {
  const lines = lyrics.value?.lines ?? [];
  const timed = lines.filter((line) => line.timeMs !== null && hasText(line));
  if (timed.length) return timed;
  return lines.filter(hasText);
});

const synced = computed(() => visibleLines.value.some((line) => line.timeMs !== null));

/**
 * 当前行。第一句之前停在第 0 行（而不是空行），长间奏停在上一次唱到的位置；
 * 最后一句之后不会再往前跳。
 */
const activeIndex = computed(() => {
  const lines = visibleLines.value;
  if (!lines.length) return -1;
  if (!synced.value) return 0;
  const positionMs = position.value * 1000;
  let found = 0;
  for (let index = 0; index < lines.length; index += 1) {
    const time = lines[index].timeMs;
    if (typeof time === "number" && time <= positionMs) found = index;
  }
  return found;
});

const currentLine = computed(() => visibleLines.value[activeIndex.value] ?? null);
const currentText = computed(() => {
  const line = currentLine.value;
  if (!line) return "";
  return line.text.trim() || (line.translation ?? "").trim();
});
const currentTranslation = computed(() => {
  const line = currentLine.value;
  if (!line) return "";
  const text = line.text.trim();
  const translation = (line.translation ?? "").trim();
  return text && translation ? translation : "";
});

type LineSlot = {
  key: string;
  /** 位置固定：左上 / 右下，只换字不挪字。 */
  slot: "top" | "bottom";
  role: "current" | "next";
  text: string;
  translation: string;
};

/** 行在整份歌词里的下标是稳定的；切歌 / 换歌词文本时 key 才变化。 */
function lineKeyFor(line: LyricLine, index: number): string {
  return [track.value?.id ?? "none", index, line.timeMs ?? "meta", line.text].join("|");
}

/**
 * 双行模式的两个固定位置，只换字不挪字：
 * - 当前句按奇偶落在右下 / 左上，下一句在另一个位置；
 * - 当前句唱完后，它所在的位置换成下下句，另一个位置保持不动——
 *   因为下一句本来就已经显示在界面上了。
 */
const lineSlots = computed<LineSlot[]>(() => {
  const lines = visibleLines.value;
  const index = activeIndex.value;
  const current = lines[index];
  if (!current) return [];
  const currentOnTop = index % 2 === 1;
  const currentSlot: LineSlot = {
    key: lineKeyFor(current, index),
    slot: currentOnTop ? "top" : "bottom",
    role: "current",
    text: currentText.value,
    translation: settings.showTranslation ? currentTranslation.value : "",
  };
  const next = lines[index + 1];
  if (!next) return [currentSlot];
  const nextSlot: LineSlot = {
    key: lineKeyFor(next, index + 1),
    slot: currentOnTop ? "bottom" : "top",
    role: "next",
    text: next.text.trim() || (next.translation ?? "").trim(),
    translation: "",
  };
  // 数组顺序只用于 DOM 顺序；位置由 slot 的绝对定位决定。
  return currentOnTop ? [currentSlot, nextSlot] : [nextSlot, currentSlot];
});

function applySettings(next: DesktopLyricsSettings): void {
  Object.assign(settings, next);
  settingsRevision += 1;
  ready.value = true;
}

function applySnapshot(snapshot: PlayerSnapshot): void {
  if (snapshot.seq < lastSeq.value) return;
  const previousId = track.value?.id ?? null;
  lastSeq.value = snapshot.seq;
  track.value = snapshot.track;
  position.value = snapshot.position;
  buffering.value = snapshot.buffering;
  if ((snapshot.track?.id ?? null) !== previousId) {
    lyricsSeq += 1;
    loadingForId = null;
    lyrics.value = null;
    lyricsLoading.value = false;
    ensureLyrics();
  }
}

function onTick(payload: PlaybackState, readyEvent: boolean): void {
  if (payload.seq !== lastSeq.value) return;
  position.value = payload.position;
  if (readyEvent) buffering.value = false;
}

async function refreshSnapshot(): Promise<void> {
  try {
    applySnapshot(await api.playerSnapshot());
  } catch {
    // 窗口刚创建时 IPC 可能还没就绪；下一次 tick / shown 会补上。
  }
}

function ensureLyrics(): void {
  const current = track.value;
  if (!current || !shown.value) return;
  const cached = lyricCache.get(current.id);
  if (cached !== undefined) {
    // 旧版本缓存里的 "原文^译文" 还没拆开，读缓存时补一次，避免必须切歌重取。
    const value = cached ? normalizeLyricsDoc(cached) : null;
    if (value !== cached) lyricCache.set(current.id, value);
    lyrics.value = value;
    lyricsLoading.value = false;
    return;
  }
  if (lyricsLoading.value && loadingForId === current.id) return;
  void loadLyrics(current);
}

async function loadLyrics(current: Track): Promise<void> {
  const seq = ++lyricsSeq;
  loadingForId = current.id;
  lyricsLoading.value = true;
  lyrics.value = null;
  try {
    const doc = await api.lyrics(current.id, current.title, artistText(current));
    const value = doc.lines?.length ? normalizeLyricsDoc(doc) : null;
    lyricCache.set(current.id, value);
    if (seq === lyricsSeq) lyrics.value = value;
  } catch {
    // 取不到歌词不影响播放；缓存 null，避免每次显示都重试同一首。
    lyricCache.set(current.id, null);
    if (seq === lyricsSeq) lyrics.value = null;
  } finally {
    if (seq === lyricsSeq) {
      lyricsLoading.value = false;
      loadingForId = null;
    }
  }
}

function pulseLock(): void {
  lockedBadge.value = true;
  if (lockedBadgeTimer !== undefined) window.clearTimeout(lockedBadgeTimer);
  lockedBadgeTimer = window.setTimeout(() => {
    lockedBadgeTimer = undefined;
    lockedBadge.value = false;
  }, 1800);
}

watch(locked, (value) => {
  if (value) pulseLock();
  else {
    lockedBadge.value = false;
    if (lockedBadgeTimer !== undefined) {
      window.clearTimeout(lockedBadgeTimer);
      lockedBadgeTimer = undefined;
    }
  }
});

function applyStatus(status: DesktopLyricsStatus): void {
  locked.value = status.locked;
}

function onPointerEnter(): void {
  if (!locked.value) hovered.value = true;
}

/**
 * 点击也算一次「进入」：只靠 pointerenter 时，窗口未聚焦（macOS 的 mouseMoved
 * 只发给 key window）或指针本来就在窗内时，第一次点按可能什么都看不到。
 * pointerdown 不经过 Tauri 拖拽守卫，能在同一帧把控制条叫出来。
 */
function onPointerDown(): void {
  if (!locked.value) hovered.value = true;
}

function onPointerLeave(): void {
  hovered.value = false;
}

async function lockWindow(): Promise<void> {
  try {
    applyStatus(await api.desktopLyricsSetLocked(true));
  } catch {
    /* 设置失败时保持可交互 */
  }
}

async function closeWindow(): Promise<void> {
  try {
    await api.desktopLyricsClose();
  } catch {
    /* 窗口已被系统关闭：不做补救，下一次从主界面重新打开 */
  }
}

async function openSettings(): Promise<void> {
  try {
    await api.desktopLyricsOpenSettings();
  } catch {
    /* 主窗口唤不起来时保持歌词窗；用户仍可从主界面进设置 */
  }
}

function onKeydown(event: KeyboardEvent): void {
  if (event.key === "Escape") void closeWindow();
}

onMounted(async () => {
  document.documentElement.classList.add("desktop-lyrics-window");
  document.getElementById("app")?.classList.add("desktop-lyrics-app");
  window.addEventListener("keydown", onKeydown);
  // 读设置 / IPC 万一卡住，也不能让整扇窗一直透明：兜底先按默认样式露面。
  readyFallback = window.setTimeout(() => {
    ready.value = true;
  }, 800);

  const handles = await Promise.all([
    listen<PlayerSnapshot>(PLAYER_EVENTS.track, (event) => applySnapshot(event.payload)).catch(() => null),
    listen<PlaybackState>(PLAYER_EVENTS.ready, (event) => onTick(event.payload, true)).catch(() => null),
    listen<PlaybackState>(PLAYER_EVENTS.tick, (event) => onTick(event.payload, false)).catch(() => null),
    listen<DesktopLyricsStatus>(DESKTOP_LYRICS_EVENTS.state, (event) => applyStatus(event.payload)).catch(() => null),
    listen<DesktopLyricsSettings>(DESKTOP_LYRICS_EVENTS.settings, (event) => applySettings(event.payload)).catch(() => null),
    listen(DESKTOP_LYRICS_EVENTS.shown, () => {
      shown.value = true;
      void refreshSnapshot();
      ensureLyrics();
    }).catch(() => null),
    listen(DESKTOP_LYRICS_EVENTS.hidden, () => {
      shown.value = false;
      hovered.value = false;
    }).catch(() => null),
  ]);
  unlisteners = handles.filter((handle): handle is UnlistenFn => Boolean(handle));

  await Promise.all([
    refreshSnapshot(),
    api.desktopLyricsStatus().then(applyStatus).catch(() => undefined),
    api.desktopLyricsSettings()
      .then((initial) => {
        // 事件比首次读取更晚 / 更早都可能；已经收到事件时不回退到旧值。
        if (settingsRevision === 0) applySettings(initial);
      })
      .catch(() => undefined),
  ]);
  ready.value = true;
  if (readyFallback !== undefined) {
    window.clearTimeout(readyFallback);
    readyFallback = undefined;
  }
  ensureLyrics();
});

onBeforeUnmount(() => {
  window.removeEventListener("keydown", onKeydown);
  if (lockedBadgeTimer !== undefined) window.clearTimeout(lockedBadgeTimer);
  if (readyFallback !== undefined) window.clearTimeout(readyFallback);
  unlisteners.forEach((unlisten) => unlisten());
  unlisteners = [];
  document.documentElement.classList.remove("desktop-lyrics-window");
  document.getElementById("app")?.classList.remove("desktop-lyrics-app");
});
</script>

<template>
  <div
    class="deck"
    :class="{
      'is-hover': hovered,
      'is-locked': locked,
      'is-ready': ready,
      'is-clear': isClear,
      'is-vertical': settings.orientation === 'vertical',
    }"
    :style="deckStyle"
    data-tauri-drag-region
    @pointerenter="onPointerEnter"
    @pointerdown="onPointerDown"
    @pointerleave="onPointerLeave"
  >
    <div class="sheen" aria-hidden="true" />

    <div class="stage" data-tauri-drag-region>
      <template v-if="currentText">
        <div
          v-if="settings.orientation === 'vertical' && settings.mode === 'double'"
          class="vslots"
        >
          <div
            v-for="entry in lineSlots"
            :key="entry.key"
            class="vslot"
            :class="entry.slot === 'top' ? 'is-top' : 'is-bottom'"
          >
            <div class="vslot-group">
              <div
                class="vslot-text"
                :class="entry.role === 'current' ? 'is-current' : 'is-next'"
              >{{ entry.text }}</div>
              <div v-if="entry.translation" class="vslot-translation">{{ entry.translation }}</div>
            </div>
          </div>
        </div>
        <div v-else-if="settings.orientation === 'vertical'" class="vertical-vtext">
          <div class="vcol is-current">{{ currentText }}</div>
          <div
            v-if="settings.showTranslation && currentTranslation"
            class="vcol is-translation"
          >{{ currentTranslation }}</div>
        </div>
        <div v-else-if="settings.mode === 'double'" class="rolling-lines">
          <div
            v-for="entry in lineSlots"
            :key="entry.key"
            class="lyric-line"
            :class="entry.slot === 'top' ? 'is-top' : 'is-bottom'"
          >
            <div :class="entry.role === 'current' ? 'current' : 'next'">{{ entry.text }}</div>
            <div v-if="entry.translation" class="translation">{{ entry.translation }}</div>
          </div>
        </div>
        <div v-else class="current-block">
          <div class="current">{{ currentText }}</div>
          <div
            v-if="settings.showTranslation && currentTranslation"
            class="translation"
          >{{ currentTranslation }}</div>
        </div>
      </template>

      <div v-else class="idle">
        <div class="idle-title">
          <template v-if="!track">桌面歌词</template>
          <template v-else-if="lyricsLoading">正在获取歌词…</template>
          <template v-else-if="buffering">正在准备播放…</template>
          <template v-else>暂无歌词</template>
        </div>
        <div v-if="!track" class="idle-note">在播放器中开始播放后，歌词会出现在这里</div>
        <div v-if="track" class="idle-artist">{{ artistText(track) || "未知艺人" }}</div>
      </div>
    </div>

    <div class="chrome" :class="{ visible: hovered && !locked }">
      <button class="chrome-btn" title="打开设置" aria-label="打开设置" @click="openSettings">
        <Icon name="gear" :size="14" />
      </button>
      <button class="chrome-btn" title="锁定（鼠标穿透）" aria-label="锁定桌面歌词" @click="lockWindow">
        <Icon name="lock" :size="14" />
      </button>
      <button class="chrome-btn" title="关闭桌面歌词" aria-label="关闭桌面歌词" @click="closeWindow">
        <Icon name="close" :size="15" />
      </button>
    </div>

    <Transition name="fade">
      <div v-if="locked && lockedBadge" class="lock-badge">
        <Icon name="lock" :size="12" />
        <span>已锁定</span>
      </div>
    </Transition>
  </div>
</template>

<style>
/* 桌面歌词窗口没有主界面的底色与圆角：整窗透明，只让卡片自己画半透明底色和圆角。 */
html.desktop-lyrics-window,
html.desktop-lyrics-window body,
html.desktop-lyrics-window #app {
  background: transparent !important;
}

html.desktop-lyrics-window #app {
  border-radius: 0;
  overflow: hidden;
}
</style>

<style scoped>
.deck {
  position: relative;
  width: 100%;
  height: 100%;
  overflow: hidden;
  border-radius: 0;
  opacity: 0;
  font-family: var(--lyrics-font-family, -apple-system, BlinkMacSystemFont, "PingFang SC", "Microsoft YaHei", sans-serif);
  color: rgb(var(--lyrics-text-rgb, 255, 255, 255));
  background-color: var(--lyrics-surface, rgba(18, 18, 23, 0.58));
  background-image:
    linear-gradient(180deg, rgba(255, 255, 255, 0.045), transparent 62%),
    radial-gradient(120% 180% at 16% 0%, rgba(255, 255, 255, 0.09), transparent 56%);
  box-shadow:
    inset 0 0 0 1px rgba(255, 255, 255, 0.1),
    0 18px 50px rgba(0, 0, 0, 0.34);
  transition:
    opacity 0.16s ease,
    background-color 0.2s ease,
    box-shadow 0.2s ease,
    color 0.2s ease;
  user-select: none;
}

.deck.is-ready {
  opacity: 1;
}

.deck.is-hover {
  box-shadow:
    inset 0 0 0 1px rgba(255, 255, 255, 0.16),
    0 18px 54px rgba(0, 0, 0, 0.4);
}

/* 背景透明度拉到 0：只留字和文字阴影，不画底色、边框、进度条。 */
.deck.is-vertical .stage {
  /* 竖条只有 176 宽，收窄左右内边距，给竖排文字留空间。 */
  padding: 24px 18px;
}

.deck.is-vertical .idle-title {
  font-size: 18px;
}

.deck.is-clear,
.deck.is-clear.is-hover {
  background-color: transparent;
  background-image: none;
  box-shadow: none;
}

.deck.is-clear .sheen {
  display: none;
}

.sheen {
  position: absolute;
  inset-inline: 10%;
  top: 0;
  height: 1px;
  background: linear-gradient(90deg, transparent, rgba(255, 255, 255, 0.26), transparent);
  pointer-events: none;
}

/* 文字层不接收指针：点击落在根节点上，整块歌词窗都能拖动。 */
.stage {
  position: absolute;
  inset: 0;
  display: flex;
  flex-direction: column;
  align-items: center;
  justify-content: center;
  gap: 4px;
  padding: 20px 44px 22px;
  text-align: center;
  pointer-events: none;
  text-shadow:
    0 1px 2px rgba(0, 0, 0, 0.6),
    0 0 12px rgba(0, 0, 0, 0.32);
}

/* 双行切换区：
 * 左上、右下是两个固定位置，只换字不挪字。当前句按奇偶落在其中一个位置，
 * 唱完后它所在的位置换成下下句，另一个位置保持不动。不做任何切换动画。 */
.rolling-lines {
  --line-area-h: calc(var(--lyrics-font-size, 22px) * 2.2 + 16px);
  position: absolute;
  inset: 20px 44px 22px;
  pointer-events: none;
}

/* 竖向一竖：当前句居中，翻译在它旁边。 */
.vertical-vtext {
  position: absolute;
  inset: 0;
  display: flex;
  flex-direction: row-reverse;
  align-items: center;
  justify-content: center;
  gap: 6px;
  padding: 24px 16px;
  pointer-events: none;
}

.vcol {
  writing-mode: vertical-rl;
  text-orientation: mixed;
  /* 超长句在竖排里自然折到左边下一列，不截断文字；窗口太窄时由外层裁掉。 */
  max-height: 100%;
  font-size: var(--lyrics-font-size, 22px);
  line-height: 1.3;
  letter-spacing: 0.08em;
  color: rgba(var(--lyrics-text-rgb, 255, 255, 255), 0.32);
}

.vcol.is-current {
  color: rgb(var(--lyrics-text-rgb, 255, 255, 255));
}

.vcol.is-translation {
  font-size: max(11px, calc(var(--lyrics-font-size, 22px) * 0.56));
  letter-spacing: 0.04em;
  color: rgb(var(--lyrics-text-rgb, 255, 255, 255));
}

.vcol.is-next {
  color: rgba(var(--lyrics-text-rgb, 255, 255, 255), 0.4);
}

/* 竖向两竖：左上 / 右下两个固定位置，复用横向双行的 slot 逻辑。
 * 当前句唱完后只替换它所在角落的文字，另一个角不挪动。 */
.vslots {
  position: absolute;
  inset: 0;
  pointer-events: none;
}

.vslot {
  position: absolute;
  max-width: 100%;
  pointer-events: none;
}

.vslot.is-top {
  top: 24px;
  left: 16px;
}

.vslot.is-bottom {
  right: 16px;
  bottom: 24px;
}

.vslot-group {
  display: flex;
  gap: 6px;
}

.vslot.is-top .vslot-group {
  flex-direction: row;
  align-items: flex-start;
}

.vslot.is-bottom .vslot-group {
  flex-direction: row-reverse;
  align-items: flex-end;
}

.vslot-text,
.vslot-translation {
  writing-mode: vertical-rl;
  text-orientation: mixed;
  /* 超长句在竖排里自然折到左侧下一列。 */
  max-height: calc(100vh - 48px);
  line-height: 1.3;
}

.vslot-text {
  font-size: var(--lyrics-font-size, 22px);
  letter-spacing: 0.08em;
  color: rgba(var(--lyrics-text-rgb, 255, 255, 255), 0.4);
}

.vslot-text.is-current {
  color: rgb(var(--lyrics-text-rgb, 255, 255, 255));
}

.vslot-translation {
  font-size: max(11px, calc(var(--lyrics-font-size, 22px) * 0.56));
  letter-spacing: 0.04em;
  color: rgb(var(--lyrics-text-rgb, 255, 255, 255));
}

.lyric-line {
  position: absolute;
  left: 0;
  right: 0;
  display: flex;
  height: var(--line-area-h);
  flex-direction: column;
}

/* 下一句贴顶、当前句贴底：单行歌词不会在行框里留下半截空白。 */
.lyric-line.is-top {
  top: 0;
  justify-content: flex-start;
  text-align: left;
}

.lyric-line.is-bottom {
  top: calc(100% - var(--line-area-h));
  justify-content: flex-end;
  text-align: right;
}

.current-block {
  display: flex;
  min-height: calc(var(--lyrics-font-size, 22px) * 2.2);
  max-width: 100%;
  flex-direction: column;
  align-items: center;
  justify-content: center;
}

.current {
  display: -webkit-box;
  overflow: hidden;
  max-width: 100%;
  font-size: var(--lyrics-font-size, 22px);
  font-weight: 400;
  line-height: 1.3;
  letter-spacing: 0.01em;
  color: rgb(var(--lyrics-text-rgb, 255, 255, 255));
  -webkit-line-clamp: 2;
  -webkit-box-orient: vertical;
}

.translation {
  max-width: 100%;
  margin-top: 3px;
  overflow: hidden;
  font-size: max(11px, calc(var(--lyrics-font-size, 22px) * 0.56));
  font-weight: 400;
  line-height: 1.4;
  color: rgba(var(--lyrics-text-rgb, 255, 255, 255), 0.62);
  white-space: nowrap;
  text-overflow: ellipsis;
}

.next {
  overflow: hidden;
  font-size: var(--lyrics-font-size, 22px);
  font-weight: 400;
  line-height: 1.3;
  color: rgba(var(--lyrics-text-rgb, 255, 255, 255), 0.55);
  white-space: nowrap;
  text-overflow: ellipsis;
}

.idle {
  display: flex;
  flex-direction: column;
  align-items: center;
  gap: 6px;
}

.idle-title {
  max-width: 88%;
  overflow: hidden;
  font-size: min(22px, var(--lyrics-font-size, 22px));
  font-weight: 600;
  letter-spacing: 0.01em;
  white-space: nowrap;
  text-overflow: ellipsis;
  color: rgb(var(--lyrics-text-rgb, 255, 255, 255));
}

.idle-note {
  font-size: 12px;
  line-height: 1.5;
  color: rgba(var(--lyrics-text-rgb, 255, 255, 255), 0.62);
}

.idle-artist {
  max-width: 80%;
  overflow: hidden;
  font-size: 11px;
  color: rgba(var(--lyrics-text-rgb, 255, 255, 255), 0.26);
  white-space: nowrap;
  text-overflow: ellipsis;
}

.chrome {
  position: absolute;
  top: 8px;
  right: 8px;
  display: flex;
  align-items: center;
  gap: 2px;
  padding: 3px;
  border-radius: 999px;
  background: rgba(10, 10, 14, 0.54);
  box-shadow: inset 0 0 0 1px rgba(255, 255, 255, 0.08);
  -webkit-backdrop-filter: blur(12px);
  backdrop-filter: blur(12px);
  opacity: 0;
  visibility: hidden;
  transform: translateY(-4px);
  pointer-events: none;
  transition:
    opacity 0.16s ease,
    transform 0.18s cubic-bezier(0.32, 0.72, 0, 1),
    visibility 0s linear 0.18s;
}

.chrome.visible {
  opacity: 1;
  visibility: visible;
  transform: none;
  pointer-events: auto;
  transition:
    opacity 0.16s ease,
    transform 0.18s cubic-bezier(0.32, 0.72, 0, 1),
    visibility 0s;
}

.chrome-btn {
  display: flex;
  width: 25px;
  height: 25px;
  flex: none;
  align-items: center;
  justify-content: center;
  border-radius: 50%;
  color: rgba(255, 255, 255, 0.72);
  transition:
    background-color 0.14s ease,
    color 0.14s ease;
}

.chrome-btn:hover {
  background: rgba(255, 255, 255, 0.12);
  color: #fff;
}

.lock-badge {
  position: absolute;
  top: 10px;
  right: 12px;
  display: flex;
  align-items: center;
  gap: 4px;
  padding: 3px 8px;
  border-radius: 999px;
  background: rgba(10, 10, 14, 0.5);
  box-shadow: inset 0 0 0 1px rgba(255, 255, 255, 0.08);
  color: rgba(255, 255, 255, 0.56);
  font-size: 10px;
  pointer-events: none;
}

.fade-enter-active,
.fade-leave-active {
  transition: opacity 0.18s ease;
}

.fade-enter-from,
.fade-leave-to {
  opacity: 0;
}

@media (prefers-reduced-motion: reduce) {
  .fade-enter-active,
  .fade-leave-active,
  .chrome,
  .deck {
    transition-duration: 1ms;
  }
}
</style>
