import { createRouter, createWebHashHistory, type RouteRecordRaw } from "vue-router";
import MainLayout from "./layouts/MainLayout.vue";
import AlbumView from "./views/AlbumView.vue";
import ArtistView from "./views/ArtistView.vue";
import DailyView from "./views/DailyView.vue";
import DiscoverView from "./views/DiscoverView.vue";
import FavoritesView from "./views/FavoritesView.vue";
import HistoryView from "./views/HistoryView.vue";
import LoginView from "./views/LoginView.vue";
import PlaylistView from "./views/PlaylistView.vue";
import SearchView from "./views/SearchView.vue";
import SettingsView from "./views/SettingsView.vue";
import UnlockView from "./views/UnlockView.vue";
import { syncHistoryButtons } from "./composables/useHistoryNav";

declare module "vue-router" {
  interface RouteMeta {
    /** 需要登录会话才能进入；父路由声明后子路由一并继承。 */
    requiresAuth?: boolean;
    /** 页面名：区分当前是哪一页（窗口标题、调试、后续面包屑都用这一份）。 */
    title?: string;
  }
}

/**
 * 桌面应用用 hash 路由：Tauri 生产环境是自定义协议 + 静态文件，
 * 没有服务端 rewrite，hash 刷新一定落在 index.html 上。
 *
 * 路由分两层：/login 是独立的登录门，其余页面都挂在 MainLayout 下面，
 * 外壳（侧栏 / 标题栏 / 播放栏）只挂载一次，切页面只换中间那块。
 * 会话能不能进由 useAuth 的守卫决定，这里只描述「谁挂在哪」。
 */
const routes: RouteRecordRaw[] = [
  { path: "/login", name: "login", component: LoginView, meta: { title: "登录" } },
  // 有保存的会话、但当前构建还没拿到钥匙串授权：先停在这里，用户点按钮才弹系统框。
  { path: "/unlock", name: "unlock", component: UnlockView, meta: { title: "授权" } },
  {
    path: "/",
    component: MainLayout,
    // 主界面下的页面都要会话：meta 由父路由合并给子路由，守卫只查这一处。
    meta: { requiresAuth: true },
    children: [
      { path: "", redirect: { name: "discover" } },
      { path: "discover", name: "discover", component: DiscoverView, meta: { title: "发现" } },
      { path: "daily", name: "daily", component: DailyView, meta: { title: "今日推荐" } },
      { path: "favorites", name: "favorites", component: FavoritesView, meta: { title: "我的收藏" } },
      { path: "history", name: "history", component: HistoryView, meta: { title: "播放记录" } },
      { path: "search", name: "search", component: SearchView, meta: { title: "搜索" } },
      { path: "settings", name: "settings", component: SettingsView, meta: { title: "设置" } },
      // 歌单的 kind 进 URL：自建与公开歌单的 id 空间不同，可能重号，只带 id 会串台。
      {
        path: "playlist/:kind/:id",
        name: "playlist",
        component: PlaylistView,
        props: true,
        meta: { title: "歌单" },
      },
      { path: "album/:id", name: "album", component: AlbumView, props: true, meta: { title: "专辑" } },
      { path: "artist/:id", name: "artist", component: ArtistView, props: true, meta: { title: "歌手" } },
    ],
  },
  { path: "/:rest(.*)", redirect: { name: "discover" } },
];

export const router = createRouter({
  history: createWebHashHistory(),
  routes,
});

router.afterEach((to) => {
  // 「返回 / 前进」按钮的可用状态跟着真实历史走，不再自己维护栈。
  syncHistoryButtons();
  // 无边框窗口没有系统标题栏，这条留给调试 / WebView：一眼看出当前落在哪一页。
  document.title = to.meta.title ? `${to.meta.title} · 听屿` : "听屿";
});
