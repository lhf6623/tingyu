<script lang="ts">
import { ref } from "vue";

/**
 * 去重集合跟着模块走，而不是跟着按钮实例走：同一首歌可能同时出现在列表、队列、
 * 播放栏，请求在途时三处要一起压暗，也避免并发点两次。
 */
const pending = ref(new Set<string>());
</script>

<script setup lang="ts">
import { computed, watch } from "vue";
import Icon from "./Icon.vue";
import { api, errorText, type Track } from "../api";
import { useLibrary } from "../stores/useLibrary";
import { useToast } from "../stores/useToast";

/**
 * 收藏心形。四个入口（列表行 / 队列 / 播放栏 / 迷你条）只差尺寸、配色和
 * 「未收藏 / 状态未知时要不要等 hover」：收藏状态、请求、tooltip 和禁用条件都收在这里。
 *
 * 请求也放在组件内部：先查服务端真实状态再取反，成功后同步 useLibrary 的
 * 会话覆盖，失败时提示（迷你条可静音）并保持原状。
 * 因此 track 可以不传（播放栏 / 迷你条没歌时）。
 */
type Variant = "row" | "queue" | "player" | "mini";

const props = withDefaults(
  defineProps<{
    track?: Track;
    variant: Variant;
    size?: number;
    /** 迷你胶囊只有 340×64，toast 会糊满整条。 */
    silent?: boolean;
    /**
     * 切歌时向服务端核对一次收藏状态。只有播放栏 / 迷你条需要：
     * 列表行数量多，逐行查询会把一页变成几十个请求。
     */
    hydrate?: boolean;
  }>(),
  { size: 16, silent: false, hydrate: false },
);

const library = useLibrary();
const toast = useToast();

/** undefined = 列表接口没给，也还没向服务端核对过。 */
const favorite = computed<boolean | undefined>(() =>
  props.track ? library.favoriteOf(props.track) : undefined,
);
const busy = computed(() => (props.track ? pending.value.has(props.track.id) : false));

/**
 * row：列表行里的小心形，已收藏常驻，未收藏只在 hover 整行时出现。
 * queue：队列行里同样默认藏起来，但底色是 muted，hover 时补一块按钮底。
 * player / mini：常驻控制键，只换颜色，不参与 hover 显隐。
 */
const APPEARANCE: Record<
  Variant,
  { button: string; base: string; active: string; reveal: boolean }
> = {
  row: {
    button: "flex w-[22px] flex-none items-center justify-center",
    base: "text-faint",
    active: "text-accent",
    reveal: true,
  },
  queue: {
    button: "flex h-5 w-5 flex-none items-center justify-center rounded-sm",
    base: "text-muted",
    active: "text-accent",
    reveal: true,
  },
  player: { button: "player-icon-btn", base: "text-muted", active: "text-accent", reveal: false },
  mini: {
    button: "mini-icon-btn",
    base: "text-[rgba(255,255,255,.74)]",
    active: "text-on-media",
    reveal: false,
  },
};

const appearance = computed(() => APPEARANCE[props.variant]);
const color = computed(() => (favorite.value === true ? appearance.value.active : appearance.value.base));

const stateClass = computed(() => {
  if (!appearance.value.reveal) return color.value;
  // 请求中压暗但保持可 hover；队列行还会在 hover 时补一块底色。
  if (props.variant === "queue") {
    const tint = favorite.value === true ? "" : " hover:text-ink";
    const opacity = busy.value ? "opacity-0 group-hover:opacity-50" : "opacity-0 group-hover:opacity-100";
    return `${color.value} ${opacity} hover:bg-surface${tint}`;
  }
  if (busy.value) return `${color.value} opacity-40 group-hover:opacity-100`;
  return `${color.value} ${favorite.value === true ? "opacity-100" : "opacity-0 group-hover:opacity-100"}`;
});

/** 播放栏和迷你条在请求中直接禁用；列表 / 队列只压暗，避免整行布局跳动。 */
const disabled = computed(
  () => !props.track || (props.variant !== "row" && props.variant !== "queue" && busy.value),
);

const actionLabel = computed(() => {
  if (favorite.value === true) return "取消收藏";
  if (favorite.value === false) return "收藏";
  // 还不知道服务端状态时，别把「未收藏」当成事实。
  return props.variant === "row" || props.variant === "queue" ? "切换收藏" : "收藏";
});
const title = computed(() => {
  if (props.variant === "row" || props.variant === "queue") {
    return favorite.value === undefined ? "先核对服务端收藏状态，再切换" : "收藏 / 取消收藏";
  }
  return actionLabel.value;
});

/**
 * 播放栏 / 迷你条切歌时补一次真实状态：歌单等接口不带 isFavorite，
 * 恢复现场后 Track.favorite 只是 false 兜底，不能直接当未收藏。
 */
watch(
  () => [props.hydrate, props.track?.id] as const,
  () => {
    if (props.hydrate && props.track) library.ensureFavorite(props.track);
  },
  { immediate: true },
);

async function toggleFavorite() {
  const track = props.track;
  if (!track || busy.value) return;
  const trackId = track.id;
  pending.value = new Set(pending.value).add(trackId);
  try {
    // 先查真实状态再取反，不盲切布尔值。
    const exists = await api.favoriteExist(trackId);
    await api.setFavorite(trackId, !exists);
    library.setFavorite(trackId, !exists);
    if (!props.silent) toast.info(exists ? "已取消收藏" : "已收藏");
  } catch (error) {
    if (!props.silent) toast.error(`操作失败：${errorText(error)}`);
  } finally {
    const next = new Set(pending.value);
    next.delete(trackId);
    pending.value = next;
  }
}

function onClick(event: MouseEvent) {
  event.stopPropagation();
  if (disabled.value) return;
  void toggleFavorite();
}
</script>

<template>
  <button
    :class="[appearance.button, stateClass]"
    :disabled="disabled"
    :title="title"
    :aria-label="actionLabel"
    @click="onClick"
    @dblclick.stop
  >
    <Icon :name="favorite === true ? 'heart-filled' : 'heart'" :size="size" />
  </button>
</template>
