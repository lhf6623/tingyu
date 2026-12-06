<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, ref, watch } from "vue";
import { getCurrentWindow } from "@tauri-apps/api/window";
import Icon from "./Icon.vue";
import { artistText, maskDuration } from "../api";
import { useCoverTint } from "../composables/useCoverTint";
import { useWindowControls } from "../composables/useWindowControls";
import { exitMini, isMini } from "../stores/useMini";
import { usePlayer } from "../stores/usePlayer";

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

/** 封面主色和歌词页共用一个取色实现；迷你条打开时才取，没打开过的歌不多下一次下载。 */
const { stage } = useCoverTint(
  computed(() => current.value?.coverUrl),
  isMini,
);

const capsuleStyle = computed(() => (stage.value ? { "--mini-tint": stage.value } : {}));
const backdropStyle = computed(() => ({
  backgroundImage: current.value?.coverUrl ? `url("${current.value.coverUrl}")` : "none",
}));

const subText = computed(() => {
  if (!current.value) return "";
  const time =
    state.duration > 0
      ? `${maskDuration(state.position * 1000)} / ${maskDuration(state.duration * 1000)}`
      : maskDuration(state.position * 1000);
  return [artistText(current.value), time].filter(Boolean).join(" · ");
});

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

function onWindowBlur() {
  blurred = true;
}

function onWindowFocus() {
  blurred = false;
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

onMounted(() => {
  window.addEventListener("keydown", onKeydown);
  window.addEventListener("blur", onWindowBlur);
  window.addEventListener("focus", onWindowFocus);
});

onBeforeUnmount(() => {
  window.removeEventListener("keydown", onKeydown);
  window.removeEventListener("blur", onWindowBlur);
  window.removeEventListener("focus", onWindowFocus);
  syncShell(false);
});
</script>

<template>
  <Transition name="mini-capsule">
    <div v-if="isMini" class="mini" :style="capsuleStyle" @pointerdown="onBarPointerDown">
      <div class="backdrop" :style="backdropStyle" aria-hidden="true" />
      <div class="shade" aria-hidden="true" />

      <div class="content">
        <button class="cover-btn" title="退出迷你播放器" aria-label="退出迷你播放器" @click="exitMini">
          <img v-if="current?.coverUrl" class="cover" :src="current.coverUrl" alt="" />
          <span v-else class="cover" />
          <span class="cover-hint"><Icon name="win-restore" :size="12" /></span>
        </button>

        <div class="meta">
          <div class="title">{{ current?.title ?? "未在播放" }}</div>
          <div class="sub">{{ subText }}</div>
        </div>

        <div class="controls">
          <button class="icon-btn" title="上一首" :disabled="!current" @click="player.previous()">
            <Icon name="prev" :size="13" />
          </button>
          <button
            class="play"
            :disabled="!current"
            :title="state.buffering ? '正在加载…' : '播放 / 暂停'"
            @click="player.toggle()"
          >
            <span v-if="state.buffering" class="play-loading" aria-hidden="true"><i /><i /><i /></span>
            <Icon v-else :name="state.playing ? 'pause' : 'play'" :size="13" />
          </button>
          <button class="icon-btn" title="下一首" :disabled="!current" @click="player.next()">
            <Icon name="next" :size="13" />
          </button>
          <button class="icon-btn narrow" title="退出迷你播放器" @click="exitMini">
            <Icon name="win-restore" :size="11" />
          </button>
          <button class="icon-btn narrow" title="关闭到托盘" @click="close">
            <Icon name="close" :size="11" />
          </button>
        </div>
      </div>

      <div
        class="progress"
        @pointerdown.stop="onSeekDown"
        @pointermove="onSeekMove"
        @pointerup="onSeekUp"
        @pointercancel="onSeekUp"
      >
        <div ref="bar" class="rail">
          <div class="fill" :style="{ width: progress * 100 + '%' }" />
          <div v-if="state.duration > 0" class="dot" :style="{ left: progress * 100 + '%' }" />
        </div>
      </div>
    </div>
  </Transition>
</template>

<style scoped>
/* 整块胶囊：默认深灰底，封面主色由 --mini-tint 叠上来；不支持 color-mix 时这层仍然能看。 */
.mini {
  position: fixed;
  inset: 0;
  z-index: 60;
  border-radius: 18px;
  overflow: hidden;
  background: #1a1a1f;
  color: #fff;
  user-select: none;
}

/* 模糊封面只是氛围，不参与识别；真正的封面在左边的小方块里。 */
.backdrop {
  position: absolute;
  inset: -40%;
  background-size: cover;
  background-position: center;
  filter: blur(30px) saturate(1.15) brightness(0.85);
  transform: scale(1.15);
  opacity: 0.55;
}

.shade {
  position: absolute;
  inset: 0;
  background: linear-gradient(105deg, rgba(10, 10, 12, 0.86), rgba(10, 10, 12, 0.58) 60%, rgba(10, 10, 12, 0.82));
  background:
    radial-gradient(130% 150% at 0% 0%, color-mix(in srgb, var(--mini-tint, #303038) 70%, transparent), transparent 62%),
    linear-gradient(105deg, rgba(10, 10, 12, 0.86), rgba(10, 10, 12, 0.58) 60%, rgba(10, 10, 12, 0.82));
  box-shadow: inset 0 0 0 1px rgba(255, 255, 255, 0.08);
}

.content {
  position: relative;
  z-index: 1;
  height: 100%;
  display: grid;
  grid-template-columns: 44px minmax(0, 1fr) auto;
  align-items: center;
  gap: 10px;
  padding: 0 10px 6px;
}

.cover-btn {
  position: relative;
  width: 44px;
  height: 44px;
  border-radius: 12px;
  overflow: hidden;
  background: rgba(255, 255, 255, 0.08);
  box-shadow: 0 6px 18px rgba(0, 0, 0, 0.42);
  flex: none;
}

.cover {
  display: block;
  width: 100%;
  height: 100%;
  object-fit: cover;
}

.cover-hint {
  position: absolute;
  inset: 0;
  display: flex;
  align-items: center;
  justify-content: center;
  color: #fff;
  background: rgba(0, 0, 0, 0.42);
  opacity: 0;
  transition: opacity 0.14s ease;
}

.cover-btn:hover .cover-hint,
.cover-btn:focus-visible .cover-hint {
  opacity: 1;
}

.meta {
  min-width: 0;
  align-self: center;
  padding-top: 1px;
}

.title {
  font-size: 12.5px;
  font-weight: 600;
  line-height: 1.3;
  letter-spacing: 0.01em;
  white-space: nowrap;
  overflow: hidden;
  text-overflow: ellipsis;
  text-shadow: 0 1px 10px rgba(0, 0, 0, 0.35);
}

.sub {
  margin-top: 2px;
  font-size: 10px;
  line-height: 1.2;
  color: rgba(255, 255, 255, 0.56);
  font-variant-numeric: tabular-nums;
  white-space: nowrap;
  overflow: hidden;
  text-overflow: ellipsis;
}

.controls {
  display: flex;
  align-items: center;
  gap: 1px;
  flex: none;
}

.icon-btn {
  display: flex;
  align-items: center;
  justify-content: center;
  width: 22px;
  height: 22px;
  border-radius: 7px;
  color: rgba(255, 255, 255, 0.74);
  transition:
    color 0.12s ease,
    background-color 0.12s ease;
}

.icon-btn:hover {
  color: #fff;
  background: rgba(255, 255, 255, 0.12);
}

.icon-btn:disabled {
  opacity: 0.28;
  background: none;
}

.icon-btn.narrow {
  width: 18px;
  height: 18px;
  color: rgba(255, 255, 255, 0.4);
}

.icon-btn.narrow:hover {
  color: #fff;
}

/* 播放键是整条里唯一的实心块：白底深色图标，和歌词页的白色控件保持同一套「反白」逻辑。 */
.play {
  display: flex;
  align-items: center;
  justify-content: center;
  width: 28px;
  height: 28px;
  margin: 0 2px;
  border-radius: 50%;
  background: #fff;
  color: #17171a;
  box-shadow: 0 2px 10px rgba(0, 0, 0, 0.35);
  transition: transform 0.14s ease;
  flex: none;
}

.play:hover {
  transform: scale(1.06);
}

.play:disabled {
  opacity: 0.3;
  transform: none;
}

/* 进度不再贴死底边：缩成一条悬空的小滑轨（左右各留 12px、离底 8px），
 * 圆头、白点游标，和右边的圆形播放键是同一套圆角语言。
 * 命中区仍然是整条底边，拖起来不用瞄准。 */
.progress {
  position: absolute;
  left: 0;
  right: 0;
  bottom: 0;
  height: 18px;
  padding: 0 10px 8px;
  display: flex;
  align-items: flex-end;
  cursor: pointer;
  z-index: 2;
}

.rail {
  position: relative;
  width: 100%;
  height: 3px;
  border-radius: var(--r-pill);
  background: rgba(255, 255, 255, 0.16);
  transition:
    height 0.14s ease,
    background-color 0.14s ease;
}

.fill {
  position: absolute;
  left: 0;
  top: 0;
  bottom: 0;
  border-radius: var(--r-pill);
  background: linear-gradient(90deg, rgba(255, 255, 255, 0.58), rgba(255, 255, 255, 0.96));
}

/* 游标是整条里第二个「实心白点」，跟播放键呼应；0 时长时没有意义，隐藏。 */
.dot {
  position: absolute;
  top: 50%;
  width: 5px;
  height: 5px;
  margin-left: -2.5px;
  transform: translateY(-50%);
  border-radius: 50%;
  background: #fff;
  box-shadow: 0 0 7px rgba(255, 255, 255, 0.55);
  transition:
    width 0.14s ease,
    height 0.14s ease,
    margin-left 0.14s ease;
}

.progress:hover .rail {
  height: 4px;
  background: rgba(255, 255, 255, 0.22);
}

.progress:hover .dot {
  width: 7px;
  height: 7px;
  margin-left: -3.5px;
}

.mini-capsule-enter-active,
.mini-capsule-leave-active {
  transition:
    opacity 0.18s ease,
    transform 0.18s cubic-bezier(0.32, 0.72, 0, 1);
}

.mini-capsule-enter-from,
.mini-capsule-leave-to {
  opacity: 0;
  transform: translateY(6px) scale(0.985);
}
</style>
