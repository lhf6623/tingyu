<script setup lang="ts">
import { computed, nextTick, onBeforeUnmount, onMounted, ref, watch } from "vue";
import Icon from "./Icon.vue";
import LyricsControls from "./LyricsControls.vue";
import WindowControls from "./WindowControls.vue";
import { artistText } from "../api";
import { useCoverTint } from "../composables/useCoverTint";
import { usePointerInside } from "../composables/usePointerInside";
import { useDesktopLyrics } from "../stores/useDesktopLyrics";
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
const { toggle: toggleDesktopLyrics } = useDesktopLyrics();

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

/**
 * 歌词行有四种视觉状态：普通 / 当前 / 署名（无时间戳）/ 署名为当前。
 * 工具类按状态互斥给，避免和后写的 hover/active 互相覆盖。
 */
function lineClass(line: { timeMs: number | null }, active: boolean): string {
  const meta = line.timeMs === null;
  const layout = meta ? "py-1 text-base" : "py-3 text-xl";
  const state = meta
    ? active
      ? "font-normal text-muted"
      : "text-faint"
    : active
      ? "font-semibold text-ink"
      : "text-muted hover:text-ink";
  return `${layout} text-center leading-[1.75] transition-colors ${state}${meta ? "" : " cursor-pointer"}`;
}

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

      <header
        class="top absolute inset-x-0 top-0 z-[3] flex h-[var(--titlebar-h)] items-center px-[clamp(12px,2vw,24px)]"
        data-tauri-drag-region
      >
        <button
          class="flex h-[26px] items-center gap-1 rounded-sm pl-1.5 pr-[9px] text-sm text-ink transition-colors hover:bg-surface focus-visible:outline focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-[rgba(255,255,255,.7)]"
          title="收起歌词"
          aria-label="收起歌词"
          @click="player.closeLyrics()"
        >
          <Icon name="down" :size="16" />
          收起
        </button>
        <button
          class="ml-1 flex h-[26px] w-[26px] items-center justify-center rounded-sm text-ink transition-colors hover:bg-surface focus-visible:outline focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-[rgba(255,255,255,.7)]"
          title="桌面歌词"
          aria-label="打开桌面歌词"
          @click="toggleDesktopLyrics"
        >
          <Icon name="desktop-lyrics" :size="15" />
        </button>
        <div class="flex-1 self-stretch" data-tauri-drag-region />
        <WindowControls />
      </header>

      <!-- 封面不再放在色板里，直接浮在房间中 -->
      <aside class="cover-col relative z-[1] col-start-1 row-start-1 flex min-h-0 flex-col justify-center gap-6">
        <div class="relative aspect-square w-full max-w-[300px] flex-none">
          <img
            v-if="current?.coverUrl"
            class="block h-full w-full rounded-xl bg-[rgba(255,255,255,.08)] object-cover shadow-[0_34px_70px_rgba(0,0,0,.4),inset_0_0_0_1px_rgba(255,255,255,.16),0_0_80px_rgba(255,255,255,.08)]"
            :src="current.coverUrl"
            alt=""
          />
          <span
            v-else
            class="block h-full w-full rounded-xl bg-[rgba(255,255,255,.08)] shadow-[0_34px_70px_rgba(0,0,0,.4),inset_0_0_0_1px_rgba(255,255,255,.16),0_0_80px_rgba(255,255,255,.08)]"
          />
        </div>

        <div v-if="current" class="px-0.5 text-ink">
          <h1
            class="text-hero font-medium leading-[1.3] tracking-[0.01em] [word-break:break-word] [text-wrap:balance]"
          >
            {{ current.title }}
          </h1>
          <p class="mt-2 text-base text-muted">{{ artistText(current) || "未知艺人" }}</p>
          <p v-if="current.album" class="mt-1 text-sm text-faint [word-break:break-word]">
            {{ current.album.title }}
          </p>
        </div>
      </aside>

      <!-- 歌词直接写在房间的墙上，没有第二块底色 -->
      <section class="lyric-side relative z-[1] col-start-2 row-start-1 flex min-h-0 min-w-0 flex-col">
        <div class="relative flex min-h-0 flex-1 flex-col">
          <div
            class="pointer-events-none absolute left-1/2 top-1/2 h-[min(260px,46%)] w-[min(680px,100%)] -translate-x-1/2 -translate-y-1/2 rounded-full bg-[radial-gradient(ellipse_50%_50%_at_50%_50%,rgba(255,255,255,.1)_0%,transparent_70%)]"
            aria-hidden="true"
          />

          <div
            v-if="!current"
            class="flex flex-1 items-center justify-center text-center text-base text-faint"
          >
            还没有播放中的歌曲
          </div>
          <template v-else>
            <div
              v-if="state.lyricsLoading"
              class="flex flex-1 items-center justify-center text-center text-base text-faint"
            >
              正在获取歌词…
            </div>
            <div
              v-else-if="!state.lyrics"
              class="flex flex-1 items-center justify-center text-center text-base text-faint"
            >
              暂无歌词
            </div>
            <div
              v-else
              ref="scroller"
              class="lines noscroll relative z-[1] mx-auto w-full max-w-[640px] flex-1 overflow-y-auto"
              :style="{ paddingTop: pad + 'px', paddingBottom: pad + 'px' }"
            >
              <p
                v-for="(line, index) in visibleLines"
                :key="index"
                :ref="(el) => setLineRef(el as Element | null, index)"
                :class="lineClass(line, index === activeIndex)"
                @click="jump(line.timeMs)"
              >
                <span class="block">{{ line.text }}</span>
                <span
                  v-if="line.translation"
                  class="mt-[5px] block text-base font-normal"
                  :class="index === activeIndex ? 'text-[rgba(255,255,255,.62)]' : 'text-faint'"
                >{{ line.translation }}</span>
              </p>
            </div>
          </template>
        </div>
      </section>

      <div
        v-if="current"
        class="transport-wrap relative z-[1] col-span-full row-start-2 mx-auto w-full max-w-[760px] px-0 pt-2.5 pb-[26px]"
      >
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

/* ---- 底部：跨整页的白色控制带，成为房间的地面 ---- */
.transport-wrap {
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

.lines {
  scrollbar-width: none;
  /* 上下边缘淡出，滚动时不会看见文字被切断。 */
  mask-image: linear-gradient(to bottom, transparent, #000 16%, #000 84%, transparent);
  -webkit-mask-image: linear-gradient(to bottom, transparent, #000 16%, #000 84%, transparent);
}
</style>

<style>
/* WebView 的默认滚动条在浅色主题下是一条很扎眼的白条，歌词区不需要它。 */
.noscroll::-webkit-scrollbar {
  width: 0;
  height: 0;
}
</style>
