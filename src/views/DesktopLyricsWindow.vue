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
  const nextText = next.text.trim();
  const nextTranslation = (next.translation ?? "").trim();
  const nextSlot: LineSlot = {
    key: lineKeyFor(next, index + 1),
    slot: currentOnTop ? "bottom" : "top",
    role: "next",
    text: nextText || nextTranslation,
    // 下一句同样给译文；纯译文行已经把译文当正文，不再重复画一遍。
    translation: settings.showTranslation && nextText ? nextTranslation : "",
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
    class="deck relative h-full w-full select-none overflow-hidden"
    :class="{
      'is-hover': hovered,
      'is-ready': ready,
      'is-clear': isClear,
    }"
    :style="deckStyle"
    data-tauri-drag-region
    @pointerenter="onPointerEnter"
    @pointerdown="onPointerDown"
    @pointerleave="onPointerLeave"
  >
    <div
      v-if="!isClear"
      class="pointer-events-none absolute inset-x-[10%] top-0 h-px bg-[linear-gradient(90deg,transparent,rgba(255,255,255,0.26),transparent)]"
      aria-hidden="true"
    />

    <div
      class="pointer-events-none absolute inset-0 flex flex-col items-center justify-center gap-1 text-center [text-shadow:0_1px_2px_rgba(0,0,0,0.6),0_0_12px_rgba(0,0,0,0.32)]"
      :class="settings.orientation === 'vertical' ? 'p-[24px_18px]' : 'px-11 pt-5 pb-[22px]'"
      data-tauri-drag-region
    >
      <template v-if="currentText">
        <div
          v-if="settings.orientation === 'vertical' && settings.mode === 'double'"
          class="pointer-events-none absolute inset-0"
        >
          <div
            v-for="entry in lineSlots"
            :key="entry.key"
            class="pointer-events-none absolute max-w-full"
            :class="entry.slot === 'top' ? 'left-4 top-6' : 'bottom-6 right-4'"
          >
            <div
              class="flex gap-1.5"
              :class="entry.slot === 'top' ? 'flex-row items-start' : 'flex-row-reverse items-end'"
            >
              <div
                class="[writing-mode:vertical-rl] [text-orientation:mixed] max-h-[calc(100vh_-_48px)] text-[length:var(--lyrics-font-size)] leading-[1.3] tracking-[0.08em]"
                :class="
                  entry.role === 'current'
                    ? 'text-[rgb(var(--lyrics-text-rgb))]'
                    : 'text-[rgba(var(--lyrics-text-rgb),0.4)]'
                "
              >{{ entry.text }}</div>
              <div
                v-if="entry.translation"
                class="[writing-mode:vertical-rl] [text-orientation:mixed] max-h-[calc(100vh_-_48px)] text-[length:var(--lyrics-translation-size)] leading-[1.3] tracking-[0.04em]"
                :class="
                  entry.role === 'current'
                    ? 'text-[rgb(var(--lyrics-text-rgb))]'
                    : 'text-[rgba(var(--lyrics-text-rgb),0.32)]'
                "
              >{{ entry.translation }}</div>
            </div>
          </div>
        </div>
        <div
          v-else-if="settings.orientation === 'vertical'"
          class="pointer-events-none absolute inset-0 flex flex-row-reverse items-center justify-center gap-1.5 p-[24px_16px]"
        >
          <div
            class="[writing-mode:vertical-rl] [text-orientation:mixed] max-h-full text-[length:var(--lyrics-font-size)] leading-[1.3] tracking-[0.08em] text-[rgb(var(--lyrics-text-rgb))]"
          >{{ currentText }}</div>
          <div
            v-if="settings.showTranslation && currentTranslation"
            class="[writing-mode:vertical-rl] [text-orientation:mixed] max-h-full text-[length:var(--lyrics-translation-size)] leading-[1.3] tracking-[0.04em] text-[rgb(var(--lyrics-text-rgb))]"
          >{{ currentTranslation }}</div>
        </div>
        <div
          v-else-if="settings.mode === 'double'"
          class="pointer-events-none absolute inset-x-11 top-5 bottom-[22px]"
        >
          <div
            v-for="entry in lineSlots"
            :key="entry.key"
            class="absolute inset-x-0 flex h-[var(--lyrics-line-area)] flex-col"
            :class="
              entry.slot === 'top'
                ? 'top-0 justify-start text-left'
                : 'top-[calc(100%_-_var(--lyrics-line-area))] justify-end text-right'
            "
          >
            <div
              :class="
                entry.role === 'current'
                  ? 'line-clamp-2 max-w-full text-[length:var(--lyrics-font-size)] leading-[1.3] tracking-[0.01em]'
                  : 'overflow-hidden whitespace-nowrap text-ellipsis text-[length:var(--lyrics-font-size)] leading-[1.3] text-[rgba(var(--lyrics-text-rgb),0.55)]'
              "
            >{{ entry.text }}</div>
            <div
              v-if="entry.translation"
              class="mt-[3px] max-w-full overflow-hidden whitespace-nowrap text-ellipsis text-[length:var(--lyrics-translation-size)] leading-[1.4]"
              :class="
                entry.role === 'current'
                  ? 'text-[rgba(var(--lyrics-text-rgb),0.62)]'
                  : 'text-[rgba(var(--lyrics-text-rgb),0.32)]'
              "
            >{{ entry.translation }}</div>
          </div>
        </div>
        <div
          v-else
          class="flex min-h-[var(--lyrics-line-height)] max-w-full flex-col items-center justify-center"
        >
          <div
            class="line-clamp-2 max-w-full text-[length:var(--lyrics-font-size)] leading-[1.3] tracking-[0.01em]"
          >{{ currentText }}</div>
          <div
            v-if="settings.showTranslation && currentTranslation"
            class="mt-[3px] max-w-full overflow-hidden whitespace-nowrap text-ellipsis text-[length:var(--lyrics-translation-size)] leading-[1.4] text-[rgba(var(--lyrics-text-rgb),0.62)]"
          >{{ currentTranslation }}</div>
        </div>
      </template>

      <div v-else class="flex flex-col items-center gap-1.5">
        <div
          class="max-w-[88%] overflow-hidden text-ellipsis whitespace-nowrap font-semibold tracking-[0.01em] text-[rgb(var(--lyrics-text-rgb))]"
          :class="
            settings.orientation === 'vertical'
              ? 'text-lg'
              : 'text-[length:min(22px,var(--lyrics-font-size))]'
          "
        >
          <template v-if="!track">桌面歌词</template>
          <template v-else-if="lyricsLoading">正在获取歌词…</template>
          <template v-else-if="buffering">正在准备播放…</template>
          <template v-else>暂无歌词</template>
        </div>
        <div
          v-if="!track"
          class="text-sm leading-[1.5] text-[rgba(var(--lyrics-text-rgb),0.62)]"
        >在播放器中开始播放后，歌词会出现在这里</div>
        <div
          v-if="track"
          class="max-w-[80%] overflow-hidden text-ellipsis whitespace-nowrap text-xs text-[rgba(var(--lyrics-text-rgb),0.26)]"
        >{{ artistText(track) || "未知艺人" }}</div>
      </div>
    </div>

    <div
      class="chrome absolute right-2 top-2 flex items-center gap-0.5 rounded-full bg-[rgba(10,10,14,0.54)] p-[3px] shadow-[inset_0_0_0_1px_rgba(255,255,255,0.08)] backdrop-blur-[12px] [-webkit-backdrop-filter:blur(12px)]"
      :class="{ visible: hovered && !locked }"
    >
      <button
        class="flex h-[25px] w-[25px] flex-none items-center justify-center rounded-full text-[rgba(255,255,255,0.72)] transition-colors duration-[140ms] hover:bg-[rgba(255,255,255,0.12)] hover:text-white"
        title="打开设置"
        aria-label="打开设置"
        @click="openSettings"
      >
        <Icon name="gear" :size="14" />
      </button>
      <button
        class="flex h-[25px] w-[25px] flex-none items-center justify-center rounded-full text-[rgba(255,255,255,0.72)] transition-colors duration-[140ms] hover:bg-[rgba(255,255,255,0.12)] hover:text-white"
        title="锁定（鼠标穿透）"
        aria-label="锁定桌面歌词"
        @click="lockWindow"
      >
        <Icon name="lock" :size="14" />
      </button>
      <button
        class="flex h-[25px] w-[25px] flex-none items-center justify-center rounded-full text-[rgba(255,255,255,0.72)] transition-colors duration-[140ms] hover:bg-[rgba(255,255,255,0.12)] hover:text-white"
        title="关闭桌面歌词"
        aria-label="关闭桌面歌词"
        @click="closeWindow"
      >
        <Icon name="close" :size="15" />
      </button>
    </div>

    <Transition name="fade">
      <div
        v-if="locked && lockedBadge"
        class="pointer-events-none absolute right-3 top-2.5 flex items-center gap-1 rounded-full bg-[rgba(10,10,14,0.5)] px-2 py-[3px] text-2xs text-[rgba(255,255,255,0.56)] shadow-[inset_0_0_0_1px_rgba(255,255,255,0.08)]"
      >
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
/* scoped 里只留三类：设置项驱动的「皮肤」与过渡、控制条的显隐时序、
 * Vue <Transition> 类与 reduced-motion 兜底。布局 / 字号 / 文字层级都在模板的工具类里。
 *
 * 背景、光晕、阴影都吃 deckStyle 写进根节点的 CSS 变量，改设置时靠 transition
 * 平滑过渡；这类变量驱动的过渡工具类表达不了，留在 CSS。 */
.deck {
  /* 由字号派生的行高 / 译文尺寸：工具类里用 var() 取，免得把 calc 写进 class。 */
  --lyrics-line-height: calc(var(--lyrics-font-size, 22px) * 2.2);
  --lyrics-line-area: calc(var(--lyrics-line-height) + 16px);
  --lyrics-translation-size: max(11px, calc(var(--lyrics-font-size, 22px) * 0.56));
  opacity: 0;
  font-family: var(
    --lyrics-font-family,
    -apple-system,
    BlinkMacSystemFont,
    "PingFang SC",
    "Microsoft YaHei",
    sans-serif
  );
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
.deck.is-clear,
.deck.is-clear.is-hover {
  background-color: transparent;
  background-image: none;
  box-shadow: none;
}

/* 控制条显隐：出现时立刻可见，消失时等淡出（0.18s）走完再切 visibility。 */
.chrome {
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
