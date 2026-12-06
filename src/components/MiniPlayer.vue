<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, ref, watch } from "vue";
import { getCurrentWindow } from "@tauri-apps/api/window";
import Icon from "./Icon.vue";
import { api, artistText } from "../api";
import { useCoverTint } from "../composables/useCoverTint";
import { usePointerInside } from "../composables/usePointerInside";
import { useWindowControls } from "../composables/useWindowControls";
import { useLibrary } from "../stores/useLibrary";
import { exitMini, isMini, isRestoring } from "../stores/useMini";
import { PLAY_MODE_META, usePlayer } from "../stores/usePlayer";

/**
 * 迷你胶囊。
 *
 * 和歌词页同一路数：这一层不跟主界面的明暗主题走，而是一块「用这首歌封面调出来的
 * 深色玻璃」——模糊封面 + 主色底 + 白字。尺寸压到 340×64，只留封面、歌名/艺人/时间、
 * 三个播放键和收起/关闭；进度是贴底的一条线。
 *
 * 窗口还是同一个窗口（见 stores/useMini.ts），这里只负责铺满这块 340×64 的区域。
 */
const player = usePlayer();
const { state, current, progress } = player;
const { close } = useWindowControls();
const library = useLibrary();

const modeIcon = computed(() => PLAY_MODE_META[state.mode].icon);
const modeLabel = computed(() => PLAY_MODE_META[state.mode].label);

/** 收藏状态和列表共用会话内覆盖；这里不做 toast（窗口只有 340×64，弹层会糊满胶囊）。 */
const favorite = computed(() => (current.value ? library.isFavorite(current.value) : false));
const favoriteBusy = ref(false);

async function toggleFavorite() {
  const track = current.value;
  if (!track || favoriteBusy.value) return;
  favoriteBusy.value = true;
  try {
    const exists = await api.favoriteExist(track.id);
    await api.setFavorite(track.id, !exists);
    library.setFavorite(track.id, !exists);
  } catch {
    // 失败就保持原状，心形不翻，用户能看出没成功。
  } finally {
    favoriteBusy.value = false;
  }
}

/** 封面主色和歌词页共用一个取色实现；迷你条打开时才取，没打开过的歌不多下一次下载。 */
const { stage } = useCoverTint(
  computed(() => current.value?.coverUrl),
  isMini,
);

// 固定给一个初始色，取色晚到时 --mini-tint 才能从深灰平滑过渡到封面主色，
// 不会在胶囊已经出现后突然跳一下。
const capsuleStyle = computed(() => ({ "--mini-tint": stage.value ?? "#303038" }));
const backdropStyle = computed(() => ({
  backgroundImage: current.value?.coverUrl ? `url("${current.value.coverUrl}")` : "none",
}));

const subText = computed(() => (current.value ? artistText(current.value) : ""));

const bar = ref<HTMLDivElement | null>(null);
const seeking = ref(false);

function ratioFromEvent(event: PointerEvent): number {
  const element = bar.value;
  if (!element) return 0;
  const rect = element.getBoundingClientRect();
  return Math.min(Math.max((event.clientX - rect.left) / rect.width, 0), 1);
}

function onSeekDown(event: PointerEvent) {
  if (event.button !== 0 || !current.value) return;
  (event.currentTarget as HTMLElement).setPointerCapture?.(event.pointerId);
  seeking.value = true;
  player.seek(ratioFromEvent(event));
}

function onSeekMove(event: PointerEvent) {
  if (seeking.value) player.seek(ratioFromEvent(event));
}

function onSeekUp(event: PointerEvent) {
  if (!seeking.value) return;
  seeking.value = false;
  player.seek(ratioFromEvent(event));
}

/**
 * macOS 上 acceptFirstMouse 与 start_dragging 会在同一帧抢事件：窗口未聚焦时第一次按下，
 * 激活和拖拽同时发生，拖拽用的坐标基准还没更新，窗口会跳一下。
 * 第一次只激活，第二次才真正拖——和标题栏的 installDragFocusGuard 同一策略。
 */
let blurred = false;

/**
 * 失焦后 CSS :hover 不会更新（macOS AppKit 的 key-window 限制）。迷你态
 * 失焦时由 usePointerInside 补一份「指针在胶囊内」的状态；窗口重新聚焦后
 * 立刻停掉，交回给原生 :hover。歌词页用的是同一份检测。
 */
const {
  inside: pointerInside,
  start: startPointerWatch,
  stop: stopPointerWatch,
} = usePointerInside();

function onWindowBlur() {
  blurred = true;
  if (isMini.value) startPointerWatch();
}

function onWindowFocus() {
  blurred = false;
  stopPointerWatch();
}

async function onBarPointerDown(event: PointerEvent) {
  if (event.button !== 0) return;
  const target = event.target as HTMLElement | null;
  if (target?.closest("button, .progress")) return;
  if (blurred || !document.hasFocus()) {
    try {
      await getCurrentWindow().setFocus();
    } catch {
      /* 浏览器预览没有窗口 */
    }
    return;
  }
  try {
    await getCurrentWindow().startDragging();
  } catch {
    /* 浏览器预览没有窗口 */
  }
}

function onKeydown(event: KeyboardEvent) {
  if (event.key === "Escape") void exitMini();
}

/**
 * 迷你胶囊的圆角是 18px，比主界面的 12px 大；#app 自己还有一层底色，
 * 不把它让出来，四角会露出主界面的米白/深灰。这里只切一个类，样式在 styles.css。
 */
function syncShell(mini: boolean) {
  document.getElementById("app")?.classList.toggle("mini-capsule", mini);
}

watch(isMini, syncShell, { immediate: true });

// 进迷你但窗口没聚焦（例如从别的应用里切过来）时也要补 hover；
// 聚焦状态下由 CSS :hover 负责，不跑轮询。
watch(isMini, (mini) => {
  if (mini) {
    if (!document.hasFocus()) startPointerWatch();
  } else {
    stopPointerWatch();
  }
});

onMounted(() => {
  window.addEventListener("keydown", onKeydown);
  window.addEventListener("blur", onWindowBlur);
  window.addEventListener("focus", onWindowFocus);
  // 应用启动时可能已经处于失焦状态，不会再有 blur 事件。
  if (isMini.value && !document.hasFocus()) startPointerWatch();
});

onBeforeUnmount(() => {
  window.removeEventListener("keydown", onKeydown);
  window.removeEventListener("blur", onWindowBlur);
  window.removeEventListener("focus", onWindowFocus);
  stopPointerWatch();
  syncShell(false);
});
</script>

<template>
  <Transition name="mini-capsule">
    <div
      v-if="isMini"
      class="mini fixed inset-0 z-[60] select-none overflow-hidden rounded-xl bg-[#1a1a1f] text-on-media"
      :class="{ 'pointer-inside': pointerInside, restoring: isRestoring }"
      :style="capsuleStyle"
      @pointerdown="onBarPointerDown"
    >
      <div
        class="pointer-events-none absolute -inset-[40%] scale-[1.15] bg-cover bg-center opacity-55 blur-[30px] brightness-[.85] saturate-[1.15]"
        :style="backdropStyle"
        aria-hidden="true"
      />
      <div class="shade absolute inset-0" aria-hidden="true" />

      <div
        class="content relative z-[1] grid h-full grid-cols-[44px_minmax(0,1fr)_auto] items-center gap-2.5 px-2.5 pb-1.5"
      >
        <button
          class="group/cover relative h-11 w-11 flex-none overflow-hidden bg-[rgba(255,255,255,.08)] shadow-[0_6px_18px_rgba(0,0,0,.42)]"
          title="退出迷你播放器"
          aria-label="退出迷你播放器"
          @click="exitMini"
        >
          <img
            v-if="current?.coverUrl"
            class="block h-full w-full object-cover"
            :src="current.coverUrl"
            alt=""
          />
          <span v-else class="block h-full w-full" />
          <span
            class="pointer-events-none absolute inset-0 flex items-center justify-center bg-veil text-on-media opacity-0 transition-opacity duration-150 group-hover/cover:opacity-100 group-focus-visible/cover:opacity-100"
          >
            <Icon name="pip" :size="13" />
          </span>
        </button>

        <div class="relative h-full min-w-0">
          <div class="meta absolute inset-0 flex min-w-0 flex-col justify-center">
            <div
              class="truncate text-sm font-semibold leading-[1.3] tracking-[0.01em] [text-shadow:0_1px_10px_rgba(0,0,0,.35)]"
            >
              {{ current?.title ?? "未在播放" }}
            </div>
            <div
              class="mt-0.5 truncate text-2xs leading-[1.2] tabular-nums text-[rgba(255,255,255,.56)]"
            >
              {{ subText }}
            </div>
          </div>

          <div class="transport absolute inset-0 flex items-center justify-center gap-0.5">
            <button
              class="mini-icon-btn text-[rgba(255,255,255,.74)]"
              title="上一首"
              :disabled="!current"
              @click="player.previous()"
            >
              <Icon name="prev" :size="16" />
            </button>
            <button
              class="mx-px flex h-8 w-8 flex-none items-center justify-center rounded-full bg-on-media text-[#17171a] shadow-[0_2px_10px_rgba(0,0,0,.35)] transition-transform duration-150 disabled:opacity-30"
              :class="current ? 'hover:scale-[1.06]' : ''"
              :disabled="!current"
              :title="state.buffering ? '正在加载…' : '播放 / 暂停'"
              @click="player.toggle()"
            >
              <span v-if="state.buffering" class="play-loading" aria-hidden="true"><i /><i /><i /></span>
              <Icon v-else :name="state.playing ? 'pause' : 'play'" :size="18" />
            </button>
            <button
              class="mini-icon-btn text-[rgba(255,255,255,.74)]"
              title="下一首"
              :disabled="!current"
              @click="player.next()"
            >
              <Icon name="next" :size="16" />
            </button>
          </div>
        </div>

        <div class="ml-0.5 flex flex-none items-center">
          <button class="mini-icon-btn text-[rgba(255,255,255,.74)]" :title="modeLabel" @click="player.cycleMode()">
            <Icon :name="modeIcon" :size="20" />
          </button>
          <button
            class="mini-icon-btn"
            :class="favorite ? 'text-on-media' : 'text-[rgba(255,255,255,.74)]'"
            :disabled="!current || favoriteBusy"
            :title="favorite ? '取消收藏' : '收藏'"
            @click="toggleFavorite"
          >
            <Icon :name="favorite ? 'heart-filled' : 'heart'" :size="20" />
          </button>
          <button class="mini-icon-btn-narrow ml-0.5" title="回到主窗口" @click="exitMini">
            <Icon name="pip" :size="19" />
          </button>
          <button class="mini-icon-btn-narrow ml-0.5" title="关闭到托盘" @click="close">
            <Icon name="close" :size="19" />
          </button>
        </div>
      </div>

      <div
        class="progress group/progress absolute inset-x-0 bottom-0 z-[2] h-4 cursor-pointer"
        @pointerdown.stop="onSeekDown"
        @pointermove="onSeekMove"
        @pointerup="onSeekUp"
        @pointercancel="onSeekUp"
      >
        <div
          ref="bar"
          class="absolute bottom-0 left-[18px] right-[18px] h-[3px] rounded-pill bg-[rgba(255,255,255,.18)] transition-[height] duration-150 group-hover/progress:h-[5px]"
        >
          <div
            class="absolute inset-y-0 left-0 rounded-pill bg-[linear-gradient(90deg,rgba(255,255,255,.55),rgba(255,255,255,.95))]"
            :style="{ width: progress * 100 + '%' }"
          />
        </div>
      </div>
    </div>
  </Transition>
</template>

<style scoped>
/* 到这里只剩「状态切换 + 过渡 + 氛围」三类必须手写：
 * 1. --mini-tint 是可过渡的 <color>，工具类表达不了自定义属性过渡；
 * 2. 遮罩的两层渐变依赖 --mini-tint 的 color-mix；
 * 3. meta / transport 的 hover 换位、进场/退场和 restoring 都靠 Vue 的
 *    过渡类名与 pointer-inside 同时命中，属于行为而不是装饰。 */
.mini {
  transition: --mini-tint 0.35s ease;
}

.shade {
  background:
    radial-gradient(
      130% 150% at 0% 0%,
      color-mix(in srgb, var(--mini-tint, #303038) 70%, transparent),
      transparent 62%
    ),
    linear-gradient(
      105deg,
      rgba(10, 10, 12, 0.86),
      rgba(10, 10, 12, 0.58) 60%,
      rgba(10, 10, 12, 0.82)
    );
  box-shadow: inset 0 0 0 1px rgba(255, 255, 255, 0.08);
}

/* 中间这一块空闲时放歌名/艺人，悬停时原地换成播放三键。两者都绝对定位，
 * 宽度不变，所以右侧四个常驻按钮不会被挤动。 */
.meta {
  transition:
    opacity 0.12s ease,
    visibility 0s linear 0.12s;
}

.transport {
  opacity: 0;
  visibility: hidden;
  pointer-events: none;
  transform: translateX(4px);
  transition:
    opacity 0.14s ease,
    transform 0.16s cubic-bezier(0.32, 0.72, 0, 1),
    visibility 0s linear 0.14s;
}

/* pointer-inside 是失焦时的 :hover 替身：窗口不是 key window，WebKit 不会
 * 更新 hover 状态，只能由 Rust 侧把「光标在胶囊内」发过来。 */
.mini:hover .meta,
.mini.pointer-inside .meta {
  opacity: 0;
  visibility: hidden;
  transition:
    opacity 0.1s ease,
    visibility 0s linear 0.1s;
}

.mini:hover .transport,
.mini.pointer-inside .transport {
  opacity: 1;
  visibility: visible;
  pointer-events: auto;
  transform: none;
  transition:
    opacity 0.14s ease,
    transform 0.16s cubic-bezier(0.32, 0.72, 0, 1),
    visibility 0s;
}

/* 进场只给内容做淡入，不给整块胶囊做 opacity：整块从 0 开始时，底下主界面的
 * 米白底会在 180ms 里透出来，看起来就是「白底闪一下再变封面色」。背景和遮罩
 * 第一帧就铺满，内容再轻微上浮，窗口一出现就是最终底色。
 * 退场不一样：窗口会先恢复成大窗，整块胶囊必须跟着淡出，否则会反过来盖住
 * 刚恢复的主界面。 */
.mini-capsule-enter-active .content,
.mini-capsule-enter-active .progress {
  transition:
    opacity 0.18s ease,
    transform 0.18s cubic-bezier(0.32, 0.72, 0, 1);
}

.mini-capsule-enter-from .content,
.mini-capsule-enter-from .progress {
  opacity: 0;
  transform: translateY(4px);
}

.mini-capsule-leave-active {
  transition: opacity 0.18s ease;
}

.mini-capsule-leave-to {
  opacity: 0;
}

/* 还原大窗的这几十毫秒里，胶囊先当整窗遮罩：内容收掉，只留背景和遮罩，
 * 避免 300×64 的布局被直接拉成整窗。等窗口到位、isMini 置 false 后再淡出。 */
.mini.restoring .content,
.mini.restoring .progress,
.mini-capsule-leave-active .content,
.mini-capsule-leave-active .progress {
  opacity: 0;
  visibility: hidden;
}
</style>
