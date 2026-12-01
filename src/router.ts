import { createRouter, createWebHashHistory, type RouteRecordRaw } from "vue-router";
import AlbumView from "./views/AlbumView.vue";
import ArtistView from "./views/ArtistView.vue";
import DailyView from "./views/DailyView.vue";
import DiscoverView from "./views/DiscoverView.vue";
import FavoritesView from "./views/FavoritesView.vue";
import HistoryView from "./views/HistoryView.vue";
import PlaylistView from "./views/PlaylistView.vue";
import SearchView from "./views/SearchView.vue";
import SettingsView from "./views/SettingsView.vue";
import { syncHistoryButtons } from "./composables/useHistoryNav";

/**
 * 桌面应用用 hash 路由：Tauri 生产环境是自定义协议 + 静态文件，
 * 没有服务端 rewrite，hash 刷新一定落在 index.html 上。
 */
const routes: RouteRecordRaw[] = [
  { path: "/", redirect: { name: "discover" } },
  { path: "/discover", name: "discover", component: DiscoverView },
  { path: "/daily", name: "daily", component: DailyView },
  { path: "/favorites", name: "favorites", component: FavoritesView },
  { path: "/history", name: "history", component: HistoryView },
  { path: "/search", name: "search", component: SearchView },
  { path: "/settings", name: "settings", component: SettingsView },
  // 歌单的 kind 进 URL：自建与公开歌单的 id 空间不同，可能重号，只带 id 会串台。
  { path: "/playlist/:kind/:id", name: "playlist", component: PlaylistView, props: true },
  { path: "/album/:id", name: "album", component: AlbumView, props: true },
  { path: "/artist/:id", name: "artist", component: ArtistView, props: true },
  { path: "/:rest(.*)", redirect: { name: "discover" } },
];

export const router = createRouter({
  history: createWebHashHistory(),
  routes,
});

// 「返回 / 前进」按钮的可用状态跟着真实历史走，不再自己维护栈。
router.afterEach(() => syncHistoryButtons());
