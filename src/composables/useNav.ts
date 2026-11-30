import { computed, ref } from "vue";

export type Route =
  | { name: "discover" }
  | { name: "favorites" }
  | { name: "history" }
  | { name: "search" }
  | { name: "settings" }
  /** 今日推荐的完整列表页，从发现页点进去。 */
  | { name: "daily" }
  | { name: "playlist"; id: string; kind: string; title: string; coverUrl?: string }
  | { name: "album"; id: string; title: string; coverUrl?: string }
  | { name: "artist"; id: string; title: string };

const route = ref<Route>({ name: "discover" });
/** 返回栈：进入详情页时压入的来源页。 */
const backStack = ref<Route[]>([]);
/** 前进栈：被返回操作让出的页面，前进时按后进先出取回。 */
const forwardStack = ref<Route[]>([]);

/**
 * 路由身份，只用于历史栈去重：同一个内容不重复压栈。
 * 与 App.vue 的视图 key 是两套规则——那边只按 name 隔离滚动条，这里必须带内容 id，
 * 否则「歌单 A → 歌单 B」会被当成同一页，back 回不去 A。
 */
function routeKey(value: Route): string {
  switch (value.name) {
    case "playlist":
      // 自建/公开歌单的 id 空间不同，可能重号，必须带 kind。
      return `playlist:${value.kind}:${value.id}`;
    case "album":
    case "artist":
      return `${value.name}:${value.id}`;
    default:
      return value.name;
  }
}

export function useNav() {
  /** 新导航会截断前进历史，和浏览器的地址栏行为一致。 */
  function go(next: Route) {
    // 点当前页不写历史：否则重复点侧栏栏目/歌单会一直压栈，且无意义地清空前进栈。
    if (routeKey(route.value) === routeKey(next)) {
      // 同一页附带的标题、封面等数据仍同步，但历史记录保持原样。
      route.value = next;
      return;
    }
    backStack.value.push(route.value);
    forwardStack.value = [];
    route.value = next;
  }

  /** 切换主栏目（发现/收藏/播放记录/设置/搜索）也压栈，让返回按钮能逐页回退。 */
  function goRoot(next: Route) {
    go(next);
  }

  /** 硬重置：登录/登出后清空全部历史，避免返回到上一个会话的页面。 */
  function reset(next: Route = { name: "discover" }) {
    backStack.value = [];
    forwardStack.value = [];
    route.value = next;
  }

  function back() {
    const previous = backStack.value.pop();
    if (!previous) return;
    forwardStack.value.push(route.value);
    route.value = previous;
  }

  function forward() {
    const next = forwardStack.value.pop();
    if (!next) return;
    backStack.value.push(route.value);
    route.value = next;
  }

  return {
    route,
    // 响应式：标题栏按钮据此启用/禁用
    canBack: computed(() => backStack.value.length > 0),
    canForward: computed(() => forwardStack.value.length > 0),
    go,
    goRoot,
    reset,
    back,
    forward,
  };
}
