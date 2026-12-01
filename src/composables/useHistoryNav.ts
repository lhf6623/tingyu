import { computed, ref } from "vue";
import { useRouter } from "vue-router";

/**
 * 标题栏「返回 / 前进」按钮的可用状态。
 *
 * vue-router 会把每条历史记录的 back / current / forward / position 写进 history.state，
 * 所以这两个状态可以直接读，不需要再自己维护一套栈（那正是旧 useNav 在干的事）。
 *
 * floor 是「会话基线」：登录 / 登出后把它抬到当前下标，返回按钮不会退到上一个会话的页面。
 */
type AppHistoryState = { back?: string | null; forward?: string | null; position?: number } | null;

const floor = ref(0);
const canBackRef = ref(false);
const canForwardRef = ref(false);

function readState(): AppHistoryState {
  return (window.history.state as AppHistoryState) ?? null;
}

/** 路由每次变化后调用（在 router.ts 的 afterEach 里注册一次）。 */
export function syncHistoryButtons() {
  const state = readState();
  const position = typeof state?.position === "number" ? state.position : 0;
  canBackRef.value = Boolean(state?.back) && position > floor.value;
  canForwardRef.value = Boolean(state?.forward);
}

/** 登录 / 登出后调用：以当前历史下标为新基线。 */
export function resetHistoryFloor() {
  const state = readState();
  floor.value = typeof state?.position === "number" ? state.position : 0;
  canBackRef.value = false;
  canForwardRef.value = false;
}

export function useHistoryNav() {
  const router = useRouter();
  return {
    canBack: computed(() => canBackRef.value),
    canForward: computed(() => canForwardRef.value),
    back: () => void router.back(),
    forward: () => void router.forward(),
  };
}
