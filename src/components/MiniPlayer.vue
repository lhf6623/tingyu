<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, ref, watch } from "vue";
import { getCurrentWindow } from "@tauri-apps/api/window";
import Icon from "./Icon.vue";
import { api, artistText, maskDuration } from "../api";
import { useCoverTint } from "../composables/useCoverTint";
import { useWindowControls } from "../composables/useWindowControls";
import { useLibrary } from "../stores/useLibrary";
import { exitMini, isMini } from "../stores/useMini";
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
          <div class="actions">
            <button class="icon-btn" title="上一首" :disabled="!current" @click="player.previous()">
              <Icon name="prev" :size="12" />
            </button>
            <button
              class="play"
              :disabled="!current"
              :title="state.buffering ? '正在加载…' : '播放 / 暂停'"
              @click="player.toggle()"
            >
              <span v-if="state.buffering" class="play-loading" aria-hidden="true"><i /><i /><i /></span>
              <Icon v-else :name="state.playing ? 'pause' : 'play'" :size="12" />
            </button>
            <button class="icon-btn" title="下一首" :disabled="!current" @click="player.next()">
              <Icon name="next" :size="12" />
            </button>
          </div>

          <div class="state">
            <button class="icon-btn" :title="modeLabel" @click="player.cycleMode()">
              <Icon :name="modeIcon" :size="12" />
            </button>
            <button
              class="icon-btn fav"
              :class="{ on: favorite }"
              :disabled="!current || favoriteBusy"
              :title="favorite ? '取消收藏' : '收藏'"
              @click="toggleFavorite"
            >
              <Icon :name="favorite ? 'heart-filled' : 'heart'" :size="12" />
            </button>
            <button class="icon-btn narrow" title="退出迷你播放器" @click="exitMini">
              <Icon name="win-restore" :size="11" />
            </button>
            <button class="icon-btn narrow" title="关闭到托盘" @click="close">
              <Icon name="close" :size="11" />
            </button>
          </div>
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

/* 右侧固定四个常驻按钮（循环、收藏、退出迷你、关闭）；只有播放 / 上一首 / 下一首
 * 收在悬停滑出的 .actions 里。用 max-width 参与 grid 布局，文字会跟着收窄，而不是被盖住。 */
.controls {
  display: flex;
  align-items: center;
  gap: 0;
  flex: none;
}

.actions {
  display: flex;
  align-items: center;
  justify-content: flex-end;
  gap: 0;
  max-width: 0;
  overflow: hidden;
  opacity: 0;
  visibility: hidden;
  pointer-events: none;
  transform: translateX(6px);
  transition:
    max-width 0.18s cubic-bezier(0.32, 0.72, 0, 1),
    opacity 0.16s ease,
    transform 0.18s cubic-bezier(0.32, 0.72, 0, 1),
    visibility 0s linear 0.18s;
}

.mini:hover .actions {
  max-width: 76px;
  opacity: 1;
  visibility: visible;
  pointer-events: auto;
  transform: none;
  transition:
    max-width 0.18s cubic-bezier(0.32, 0.72, 0, 1),
    opacity 0.16s ease,
    transform 0.18s cubic-bezier(0.32, 0.72, 0, 1),
    visibility 0s;
}

.state {
  display: flex;
  align-items: center;
  gap: 0;
  flex: none;
  margin-left: 2px;
}

/* 退出 / 关闭是窗口级操作，和收藏之间留一点呼吸，避免四个图标挤成一条。 */
.state .narrow {
  margin-left: 2px;
}

.icon-btn {
  display: flex;
  align-items: center;
  justify-content: center;
  width: 22px;
  height: 22px;
  border-radius: 7px;
  color: rgba(255, 255, 255, 0.74);
  flex: none;
  transition:
    color 0.12s ease,
    background-color 0.12s ease;
}

/* 收藏选中：实心白心和其它线性图标拉开，不再额外引入颜色。 */
.icon-btn.fav.on {
  color: #fff;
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
  width: 16px;
  height: 16px;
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
  width: 26px;
  height: 26px;
  margin: 0 1px;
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

/* 进度回到最底部，但不再是一刀切的全宽白线：
 * 用 mask 在左右各 22px 内渐隐，避开 18px 圆角，看起来像胶囊底边漏出的一条光。
 * 命中区覆盖整条底边（16px 高），点击 / 拖动都按滑轨实际宽度算比例。 */
.progress {
  position: absolute;
  left: 0;
  right: 0;
  bottom: 0;
  height: 16px;
  cursor: pointer;
  z-index: 2;
}

.rail {
  position: absolute;
  left: 0;
  right: 0;
  bottom: 0;
  height: 3px;
  background: rgba(255, 255, 255, 0.14);
  -webkit-mask-image: linear-gradient(
    90deg,
    transparent 0,
    #000 22px,
    #000 calc(100% - 22px),
    transparent 100%
  );
  mask-image: linear-gradient(
    90deg,
    transparent 0,
    #000 22px,
    #000 calc(100% - 22px),
    transparent 100%
  );
  transition: height 0.14s ease;
}

.fill {
  position: absolute;
  left: 0;
  top: 0;
  bottom: 0;
  background: linear-gradient(90deg, rgba(255, 255, 255, 0.5), rgba(255, 255, 255, 0.92));
  box-shadow: 0 0 8px rgba(255, 255, 255, 0.25);
}

/* 播放头是一小团柔光，不是硬点：贴着底边时最不容易显脏。 */
.fill::after {
  content: "";
  position: absolute;
  right: -2px;
  top: 50%;
  width: 9px;
  height: 9px;
  transform: translateY(-50%);
  border-radius: 50%;
  background: rgba(255, 255, 255, 0.85);
  filter: blur(3px);
}

.progress:hover .rail {
  height: 5px;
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
