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
      class="mini"
      :class="{ 'pointer-inside': pointerInside, restoring: isRestoring }"
      :style="capsuleStyle"
      @pointerdown="onBarPointerDown"
    >
      <div class="backdrop" :style="backdropStyle" aria-hidden="true" />
      <div class="shade" aria-hidden="true" />

      <div class="content">
        <button class="cover-btn" title="退出迷你播放器" aria-label="退出迷你播放器" @click="exitMini">
          <img v-if="current?.coverUrl" class="cover" :src="current.coverUrl" alt="" />
          <span v-else class="cover" />
          <span class="cover-hint"><Icon name="pip" :size="13" /></span>
        </button>

        <div class="center">
          <div class="meta">
            <div class="title">{{ current?.title ?? "未在播放" }}</div>
            <div class="sub">{{ subText }}</div>
          </div>

          <div class="transport">
            <button class="icon-btn" title="上一首" :disabled="!current" @click="player.previous()">
              <Icon name="prev" :size="16" />
            </button>
            <button
              class="play"
              :disabled="!current"
              :title="state.buffering ? '正在加载…' : '播放 / 暂停'"
              @click="player.toggle()"
            >
              <span v-if="state.buffering" class="play-loading" aria-hidden="true"><i /><i /><i /></span>
              <Icon v-else :name="state.playing ? 'pause' : 'play'" :size="18" />
            </button>
            <button class="icon-btn" title="下一首" :disabled="!current" @click="player.next()">
              <Icon name="next" :size="16" />
            </button>
          </div>
        </div>

        <div class="state">
          <button class="icon-btn" :title="modeLabel" @click="player.cycleMode()">
            <Icon :name="modeIcon" :size="20" />
          </button>
          <button
            class="icon-btn fav"
            :class="{ on: favorite }"
            :disabled="!current || favoriteBusy"
            :title="favorite ? '取消收藏' : '收藏'"
            @click="toggleFavorite"
          >
            <Icon :name="favorite ? 'heart-filled' : 'heart'" :size="20" />
          </button>
          <button class="icon-btn narrow" title="回到主窗口" @click="exitMini">
            <Icon name="pip" :size="19" />
          </button>
          <button class="icon-btn narrow" title="关闭到托盘" @click="close">
            <Icon name="close" :size="19" />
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
  border-radius: var(--r-xl);
  overflow: hidden;
  background: #1a1a1f;
  color: var(--on-media);
  user-select: none;
  /* --mini-tint 在 styles.css 里用 @property 注册成了 color，这里等封面
   * 取色回来时缓慢过渡，避免底色从深灰直接跳到封面主色。 */
  transition: --mini-tint 0.35s ease;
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
  color: var(--on-media);
  background: var(--veil);
  opacity: 0;
  transition: opacity 0.14s ease;
}

.cover-btn:hover .cover-hint,
.cover-btn:focus-visible .cover-hint {
  opacity: 1;
}

/* 中间这一块空闲时放歌名/艺人，悬停时原地换成播放三键。两者都绝对定位，
 * 宽度不变，所以右侧四个常驻按钮不会被挤动。 */
.center {
  position: relative;
  min-width: 0;
  height: 100%;
}

.meta {
  position: absolute;
  inset: 0;
  display: flex;
  flex-direction: column;
  justify-content: center;
  min-width: 0;
  transition:
    opacity 0.12s ease,
    visibility 0s linear 0.12s;
}

.transport {
  position: absolute;
  inset: 0;
  display: flex;
  align-items: center;
  justify-content: center;
  gap: 2px;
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

.title {
  font-size: var(--fs-sm);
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
  font-size: var(--fs-2xs);
  line-height: 1.2;
  color: rgba(255, 255, 255, 0.56);
  font-variant-numeric: tabular-nums;
  white-space: nowrap;
  overflow: hidden;
  text-overflow: ellipsis;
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
  width: 28px;
  height: 28px;
  border-radius: var(--r-md);
  color: rgba(255, 255, 255, 0.74);
  flex: none;
  transition:
    color 0.12s ease,
    background-color 0.12s ease;
}

/* 收藏选中：实心白心和其它线性图标拉开，不再额外引入颜色。 */
.icon-btn.fav.on {
  color: var(--on-media);
}

.icon-btn:hover {
  color: var(--on-media);
  background: rgba(255, 255, 255, 0.12);
}

.icon-btn:disabled {
  opacity: 0.28;
  background: none;
}

.icon-btn.narrow {
  width: 24px;
  height: 24px;
  border-radius: var(--r-sm);
  color: rgba(255, 255, 255, 0.5);
}

.icon-btn.narrow:hover {
  color: var(--on-media);
}

/* 播放键是整条里唯一的实心块：白底深色图标，和歌词页的白色控件保持同一套「反白」逻辑。 */
.play {
  display: flex;
  align-items: center;
  justify-content: center;
  width: 32px;
  height: 32px;
  margin: 0 1px;
  border-radius: 50%;
  background: var(--on-media);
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

/* 进度贴着底边，但左右各缩进一个圆角半径（18px）：上一版用 mask 渐隐，
 * 0% 和 100% 附近会整段看不见。缩进之后首尾都完整落在直线段上，
 * 圆头轨道 + 圆头填充，两端都看得见。
 * 命中区仍是整条底边（16px 高），点击 / 拖动按轨道实际宽度算比例。 */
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
  left: 18px;
  right: 18px;
  bottom: 0;
  height: 3px;
  border-radius: var(--r-pill);
  background: rgba(255, 255, 255, 0.18);
  transition: height 0.14s ease;
}

.fill {
  position: absolute;
  left: 0;
  top: 0;
  bottom: 0;
  border-radius: var(--r-pill);
  background: linear-gradient(90deg, rgba(255, 255, 255, 0.55), rgba(255, 255, 255, 0.95));
}

.progress:hover .rail {
  height: 5px;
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
