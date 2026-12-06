<script setup lang="ts">
import { computed, nextTick, onBeforeUnmount, onMounted, ref, watch } from "vue";
import Icon from "./Icon.vue";
import LyricsControls from "./LyricsControls.vue";
import WindowControls from "./WindowControls.vue";
import { artistText } from "../api";
import { useCoverTint } from "../composables/useCoverTint";
import { usePointerInside } from "../composables/usePointerInside";
import { usePlayer } from "../stores/usePlayer";

/**
 * 歌词覆盖层。
 *
 * 不做成独立路由：走路由就得卸载下层的侧栏和列表，返回时全部重建，
 * 而歌词本身是「在播放时临时看一眼」的操作，关掉应当原样回到原位置。
 * 这一层盖住整个窗口（含标题栏与播放栏），窗口控制与播放控制由它自己提供。
 *
 * 视觉上把封面主色铺成「一整间颜色房间」：没有色板、没有分栏线，
 * 封面、标题、歌词、播放控制全部浮在同一块颜色里，白字统一层级。
 * 光只从两处来：封面后方的一团柔光，以及当前句位置的阅读灯。
 */
const player = usePlayer();
const { state, current } = player;

/**
 * 失焦后延迟收起上下控制带，把整页让给封面和歌词。
 * 给 2 秒缓冲：切到别的窗口看一眼、马上切回来，不会立刻闪一下；
 * 重新聚焦立即滑回，不延迟。
 *
 * 失焦后鼠标移入也要能把控制带叫回来：macOS 的 WKWebView 在窗口不是 key
 * window 时不会更新 :hover，所以用 usePointerInside 补一份光标位置。
 * 鼠标移出后仍按这里的 2 秒缓冲收起。
 */
const HIDE_CHROME_DELAY_MS = 2000;

const {
  inside: pointerInside,
  start: startPointerWatch,
  stop: stopPointerWatch,
} = usePointerInside();

const chromeHidden = ref(false);
let hideChromeTimer: number | undefined;

function clearHideChromeTimer() {
  if (hideChromeTimer === undefined) return;
  window.clearTimeout(hideChromeTimer);
  hideChromeTimer = undefined;
}

function scheduleHideChrome() {
  clearHideChromeTimer();
  if (pointerInside.value) return;
  hideChromeTimer = window.setTimeout(() => {
    hideChromeTimer = undefined;
    if (!pointerInside.value) chromeHidden.value = true;
  }, HIDE_CHROME_DELAY_MS);
}

function onWindowBlur() {
  if (!state.lyricsOpen) return;
  startPointerWatch();
  scheduleHideChrome();
}

function onWindowFocus() {
  stopPointerWatch();
  clearHideChromeTimer();
  chromeHidden.value = false;
}

// 失焦时鼠标进入就展开控制带；移出后重新开始 2 秒收起倒计时。
watch(pointerInside, (inside) => {
  if (!state.lyricsOpen) return;
  if (inside) {
    clearHideChromeTimer();
    chromeHidden.value = false;
  } else if (!document.hasFocus()) {
    scheduleHideChrome();
  }
});

// 歌词层打开时如果窗口已经失焦，也要补上 pointer watch。
watch(
  () => state.lyricsOpen,
  (open) => {
    if (!open) {
      stopPointerWatch();
      clearHideChromeTimer();
      return;
    }
    if (document.hasFocus()) {
      stopPointerWatch();
      clearHideChromeTimer();
      chromeHidden.value = false;
    } else {
      // 重新打开时先给 2 秒宽限；鼠标已经在里面的话首轮事件会取消倒计时。
      chromeHidden.value = false;
      startPointerWatch();
      scheduleHideChrome();
    }
  },
);

onMounted(() => {
  window.addEventListener("blur", onWindowBlur);
  window.addEventListener("focus", onWindowFocus);
  if (state.lyricsOpen && !document.hasFocus()) {
    startPointerWatch();
    scheduleHideChrome();
  }
});

const scroller = ref<HTMLDivElement | null>(null);
const lineEls = ref<HTMLElement[]>([]);
/**
 * 上下留白 = 可视高度的一半，第一句和最后一句也能滚到正中。
 * 固定 vh 在窗口高度不同时做不到这件事，所以按实际高度算。
 */
const pad = ref(0);
let resizeObserver: ResizeObserver | undefined;

function syncPad() {
  const box = scroller.value;
  pad.value = box ? Math.max(box.clientHeight / 2 - 22, 0) : 0;
}

/**
 * 歌词里的空行（间奏占位）原来会渲染成一排 ♪，很杂。
 * 这里只保留有文字的行；时间戳信息仍然保留，跳转和定位不受影响。
 */
const visibleLines = computed(() =>
  (state.lyrics?.lines ?? []).filter(
    (line) => line.text.trim().length > 0 || (line.translation ?? "").trim().length > 0,
  ),
);

const activeIndex = computed(() => {
  if (!state.lyrics?.synced) return -1;
  const positionMs = state.position * 1000;
  const lines = visibleLines.value;
  let found = -1;
  for (let i = 0; i < lines.length; i += 1) {
    const time = lines[i].timeMs;
    if (typeof time !== "number") continue;
    if (time <= positionMs) found = i;
    else break;
  }
  return found;
});

/** 把当前句滚到垂直居中；打开时直接定位，播放中跟随时用平滑滚动。 */
async function scrollToActive(smooth: boolean) {
  const index = activeIndex.value;
  if (index < 0) return;
  await nextTick();
  const el = lineEls.value[index];
  const box = scroller.value;
  if (!el || !box) return;
  const target = el.offsetTop - box.clientHeight / 2 + el.clientHeight / 2;
  box.scrollTo({ top: Math.max(target, 0), behavior: smooth ? "smooth" : "auto" });
}

watch(
  () => activeIndex.value,
  () => void scrollToActive(true),
);

// 关闭后 DOM 被移除，重开时不会触发 activeIndex 变化，需要主动定位一次。
watch(
  () => state.lyricsOpen,
  (open) => {
    if (open) void scrollToActive(false);
    else lineEls.value = [];
  },
);

// 容器高度变化（窗口缩放、切歌后歌词区变高）时重算留白。
watch(
  scroller,
  (box) => {
    resizeObserver?.disconnect();
    if (!box) return;
    syncPad();
    resizeObserver = new ResizeObserver(syncPad);
    resizeObserver.observe(box);
  },
  { flush: "post" },
);

onBeforeUnmount(() => {
  resizeObserver?.disconnect();
  stopPointerWatch();
  clearHideChromeTimer();
  window.removeEventListener("blur", onWindowBlur);
  window.removeEventListener("focus", onWindowFocus);
});

watch(
  () => current.value?.id,
  () => {
    lineEls.value = [];
    scroller.value?.scrollTo({ top: 0 });
  },
);

function setLineRef(el: Element | null, index: number) {
  if (el instanceof HTMLElement) lineEls.value[index] = el;
}

function jump(timeMs: number | null) {
  if (timeMs === null || !state.duration) return;
  player.seek(timeMs / 1000 / state.duration);
}

/**
 * 只有歌词层打开时才取主色；取到之前房间是中性深底，取到后整块背景淡入。
 * 灰阶封面不会硬染色，得到一块深灰房间；文字始终是白色。
 */
const { stage } = useCoverTint(
  computed(() => current.value?.coverUrl),
  computed(() => state.lyricsOpen),
);

const roomStyle = computed(() => (stage.value ? { "--stage": stage.value } : {}));
</script>

<template>
  <Transition name="lyrics-sheet">
    <div
      v-if="state.lyricsOpen"
      class="overlay"
      :class="{ unfocused: chromeHidden }"
      :style="roomStyle"
    >
      <!-- 一整间房间的光：封面后方一团柔光，右侧纸面再补一点，四周压暗 -->
      <div class="room-light" aria-hidden="true" />
      <div class="room-shade" aria-hidden="true" />

      <header class="top" data-tauri-drag-region>
        <button
          class="collapse"
          title="收起歌词"
          aria-label="收起歌词"
          @click="player.closeLyrics()"
        >
          <Icon name="down" :size="16" />
          收起
        </button>
        <div class="spacer" data-tauri-drag-region />
        <WindowControls />
      </header>

      <!-- 封面不再放在色板里，直接浮在房间中 -->
      <aside class="cover-col">
        <div class="cover-wrap">
          <img v-if="current?.coverUrl" class="cover" :src="current.coverUrl" alt="" />
          <span v-else class="cover" />
        </div>

        <div v-if="current" class="meta-text">
          <h1 class="title">{{ current.title }}</h1>
          <p class="artists">{{ artistText(current) || "未知艺人" }}</p>
          <p v-if="current.album" class="album">{{ current.album.title }}</p>
        </div>
      </aside>

      <!-- 歌词直接写在房间的墙上，没有第二块底色 -->
      <section class="lyric-side">
        <div class="lyrics-stage">
          <div class="spotlight" aria-hidden="true" />

          <div v-if="!current" class="empty">还没有播放中的歌曲</div>
          <template v-else>
            <div v-if="state.lyricsLoading" class="hint">正在获取歌词…</div>
            <div v-else-if="!state.lyrics" class="hint">这首歌没有可用歌词</div>
            <div
              v-else
              ref="scroller"
              class="lines noscroll"
              :style="{ paddingTop: pad + 'px', paddingBottom: pad + 'px' }"
            >
              <p
                v-for="(line, index) in visibleLines"
                :key="index"
                :ref="(el) => setLineRef(el as Element | null, index)"
                class="line"
                :class="{
                  active: index === activeIndex,
                  tappable: line.timeMs !== null,
                  meta: line.timeMs === null,
                }"
                @click="jump(line.timeMs)"
              >
                <span class="text">{{ line.text }}</span>
                <span v-if="line.translation" class="translation">{{ line.translation }}</span>
              </p>
            </div>
          </template>
        </div>
      </section>

      <div v-if="current" class="transport-wrap">
        <LyricsControls />
      </div>
    </div>
  </Transition>
</template>

<style scoped>
.overlay {
  /* 歌词页不跟主界面明暗切换：它是一间独立的颜色房间，白字是唯一前景。
   * 这些变量会继续传给 WindowControls / LyricsControls，打开后整层统一。 */
  --stage: #25242a;
  --text: #ffffff;
  --muted: rgba(255, 255, 255, 0.7);
  --faint: rgba(255, 255, 255, 0.44);
  --line-strong: rgba(255, 255, 255, 0.22);
  --surface: rgba(255, 255, 255, 0.1);
  --accent: #ffffff;
  --lyrics-accent: #ffffff;
  --lyrics-accent-ink: var(--stage);
  position: fixed;
  inset: 0;
  z-index: 50;
  display: grid;
  grid-template-columns: clamp(220px, 28vw, 300px) minmax(0, 1fr);
  grid-template-rows: minmax(0, 1fr) auto;
  column-gap: clamp(32px, 5vw, 72px);
  padding: calc(var(--titlebar-h) + 18px) clamp(28px, 4.5vw, 64px) 0;
  border-radius: var(--win-radius);
  background-color: var(--stage);
  overflow: hidden;
  will-change: transform;
  transition: background-color 0.6s ease;
}

/* 房间的灯：封面后方一团白光，歌词一侧一层更淡的光；四周压暗成房间的边。 */
.room-light,
.room-shade {
  position: absolute;
  inset: 0;
  z-index: 0;
  pointer-events: none;
}

.room-light {
  background:
    radial-gradient(62% 60% at 24% 40%, rgba(255, 255, 255, 0.16) 0%, rgba(255, 255, 255, 0) 70%),
    radial-gradient(48% 46% at 71% 52%, rgba(255, 255, 255, 0.06) 0%, rgba(255, 255, 255, 0) 72%);
}

.room-shade {
  background:
    radial-gradient(135% 125% at 50% 36%, rgba(0, 0, 0, 0) 42%, rgba(0, 0, 0, 0.34) 100%),
    linear-gradient(180deg, rgba(0, 0, 0, 0) 58%, rgba(0, 0, 0, 0.32) 100%);
  transition: opacity 0.4s ease;
}

/* 控制带退场后，内容连同光一起轻轻落到视觉中心：
 * 原来歌词区被底部控制带压缩，重心偏高；落 26px 后上下留白才均匀。 */
.cover-col,
.lyric-side,
.room-light {
  transition: transform 0.4s cubic-bezier(0.32, 0.72, 0, 1);
}

.overlay.unfocused .cover-col,
.overlay.unfocused .lyric-side,
.overlay.unfocused .room-light {
  transform: translateY(26px);
}

/* 底部压暗本来是为控制带做对比，控制带走了就不用那么重。 */
.overlay.unfocused .room-shade {
  opacity: 0.72;
}

/* 入口在底部播放栏，所以整页从视口下沿升上来，收起时原路落回去。
 * 进场用「先快后缓」，手势感更自然；离场稍快并先慢后快，读作往下滑走。 */
.lyrics-sheet-enter-active {
  transition:
    transform 0.32s cubic-bezier(0.32, 0.72, 0, 1),
    background-color 0.6s ease;
}

.lyrics-sheet-leave-active {
  transition:
    transform 0.24s cubic-bezier(0.4, 0, 1, 1),
    background-color 0.6s ease;
  pointer-events: none;
}

.lyrics-sheet-enter-from,
.lyrics-sheet-leave-to {
  transform: translateY(100%);
}

@media (prefers-reduced-motion: reduce) {
  .lyrics-sheet-enter-active,
  .lyrics-sheet-leave-active,
  .top,
  .transport-wrap,
  .cover-col,
  .lyric-side,
  .room-light,
  .room-shade {
    transition-duration: 1ms;
  }
}

/* ---- 顶部：同一片颜色上的白色按钮 ---- */
.top {
  position: absolute;
  inset: 0 0 auto 0;
  z-index: 3;
  display: flex;
  align-items: center;
  height: var(--titlebar-h);
  padding: 0 clamp(12px, 2vw, 24px);
  transition:
    transform 0.28s cubic-bezier(0.32, 0.72, 0, 1),
    opacity 0.2s ease;
  will-change: transform, opacity;
}

/* 失焦一段时间后：顶部整条往上滑出窗口。 */
.overlay.unfocused .top {
  transform: translateY(-100%);
  opacity: 0;
  pointer-events: none;
}

.collapse {
  display: flex;
  align-items: center;
  gap: 4px;
  height: 26px;
  font-size: var(--fs-sm);
  color: var(--text);
  padding: 0 9px 0 6px;
  border-radius: var(--r-sm);
  transition:
    color 0.13s ease,
    background 0.13s ease;
}

.collapse:hover {
  background: var(--surface);
}

.collapse:focus-visible {
  outline: 2px solid rgba(255, 255, 255, 0.7);
  outline-offset: 2px;
}

.spacer {
  flex: 1;
  align-self: stretch;
}

/* ---- 左：浮在房间里的封面与曲目信息 ---- */
.cover-col {
  position: relative;
  z-index: 1;
  grid-column: 1;
  grid-row: 1;
  min-height: 0;
  display: flex;
  flex-direction: column;
  justify-content: center;
  gap: 24px;
}

.cover-wrap {
  position: relative;
  width: 100%;
  max-width: 300px;
  aspect-ratio: 1;
  flex: none;
}

.cover {
  display: block;
  width: 100%;
  height: 100%;
  object-fit: cover;
  border-radius: var(--r-xl);
  background: rgba(255, 255, 255, 0.08);
  box-shadow:
    0 34px 70px rgba(0, 0, 0, 0.4),
    inset 0 0 0 1px rgba(255, 255, 255, 0.16),
    0 0 80px rgba(255, 255, 255, 0.08);
}

.meta-text {
  color: var(--text);
  padding: 0 2px;
}

.title {
  font-size: var(--fs-hero);
  font-weight: 500;
  line-height: 1.3;
  letter-spacing: 0.01em;
  word-break: break-word;
  text-wrap: balance;
}

.artists {
  margin-top: 8px;
  font-size: var(--fs-base);
  color: var(--muted);
}

.album {
  margin-top: 4px;
  font-size: var(--fs-sm);
  color: var(--faint);
  word-break: break-word;
}

/* ---- 右：直接写在房间里的歌词与阅读灯 ---- */
.lyric-side {
  position: relative;
  z-index: 1;
  grid-column: 2;
  grid-row: 1;
  min-width: 0;
  min-height: 0;
  display: flex;
  flex-direction: column;
}

.lyrics-stage {
  position: relative;
  flex: 1;
  min-height: 0;
  display: flex;
  flex-direction: column;
}

/* 当前句的阅读灯：固定在歌词区中线，歌词在它上面滚过。 */
.spotlight {
  position: absolute;
  left: 50%;
  top: 50%;
  width: min(680px, 100%);
  height: min(260px, 46%);
  transform: translate(-50%, -50%);
  border-radius: 50%;
  background: radial-gradient(ellipse 50% 50% at 50% 50%, rgba(255, 255, 255, 0.1) 0%, transparent 70%);
  pointer-events: none;
}

.lines {
  position: relative;
  z-index: 1;
  flex: 1;
  width: 100%;
  max-width: 640px;
  margin: 0 auto;
  overflow-y: auto;
  scrollbar-width: none;
  /* 上下边缘淡出，滚动时不会看见文字被切断。 */
  mask-image: linear-gradient(to bottom, transparent, #000 16%, #000 84%, transparent);
  -webkit-mask-image: linear-gradient(to bottom, transparent, #000 16%, #000 84%, transparent);
}

.line {
  padding: 12px 0;
  font-size: var(--fs-xl);
  line-height: 1.75;
  color: var(--muted);
  text-align: center;
  transition: color 0.25s ease;
}

.line.tappable {
  cursor: pointer;
}

.line:hover {
  color: var(--text);
}

.line.active {
  color: var(--text);
  font-weight: 600;
}

/* 词曲编曲这类署名没有时间戳，压小一档，不和歌词抢注意力。 */
.line.meta {
  padding: 4px 0;
  font-size: var(--fs-base);
  color: var(--faint);
}

.line.meta.active {
  color: var(--muted);
  font-weight: 400;
}

.text {
  display: block;
}

.translation {
  display: block;
  margin-top: 5px;
  font-size: var(--fs-base);
  font-weight: 400;
  color: var(--faint);
}

.line.active .translation {
  color: rgba(255, 255, 255, 0.62);
}

/* ---- 底部：跨整页的白色控制带，成为房间的地面 ---- */
.transport-wrap {
  position: relative;
  z-index: 1;
  grid-column: 1 / -1;
  grid-row: 2;
  width: 100%;
  max-width: 760px;
  margin: 0 auto;
  padding: 10px 0 26px;
  transition:
    transform 0.28s cubic-bezier(0.32, 0.72, 0, 1),
    opacity 0.2s ease;
  will-change: transform, opacity;
}

/* 失焦一段时间后：底部控制带整条往下滑出窗口。 */
.overlay.unfocused .transport-wrap {
  transform: translateY(100%);
  opacity: 0;
  pointer-events: none;
}

.hint {
  flex: 1;
  display: flex;
  align-items: center;
  justify-content: center;
  font-size: var(--fs-base);
  color: var(--faint);
  text-align: center;
}

.empty {
  flex: 1;
  display: flex;
  align-items: center;
  justify-content: center;
  font-size: var(--fs-base);
  color: var(--faint);
}
</style>

<style>
/* WebView 的默认滚动条在浅色主题下是一条很扎眼的白条，歌词区不需要它。 */
.noscroll::-webkit-scrollbar {
  width: 0;
  height: 0;
}
</style>
