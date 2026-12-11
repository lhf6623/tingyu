<script setup lang="ts">
import { computed } from "vue";
import { useRoute, useRouter } from "vue-router";
import { useSidebar } from "../../stores/useSidebar";
import Icon from "../../components/Icon.vue";
import SidebarAccount from "./SidebarAccount.vue";
import SidebarHeader from "./SidebarHeader.vue";
import SidebarPlaylists from "./SidebarPlaylists.vue";
import SidebarRailItem from "./SidebarRailItem.vue";

/**
 * 左侧栏外壳：只负责轨道宽度、顶部、主导航和三个功能区的拼装。
 * 具体职责拆在：
 *   SidebarHeader     —— 字标 + 收起按钮
 *   SidebarRailItem   —— 导航/歌单共用的行（选中底色、收拢动画、文字裁切）
 *   SidebarPlaylists  —— 我的歌单：数据、分区标题、列表、空状态
 *   SidebarAccount    —— 底部账号按钮，设置入口在账号菜单里
 */
const props = defineProps<{
  authenticated: boolean;
  accountLabel?: string;
  expireTime?: string;
}>();

const emit = defineEmits<{ logout: []; relogin: [] }>();

const router = useRouter();
const route = useRoute();
const { collapsed, toggle: toggleSidebar } = useSidebar();

type RootTab = "discover" | "favorites" | "history";

const items: { name: RootTab; label: string; icon: string }[] = [
  { name: "discover", label: "发现", icon: "spark" },
  { name: "favorites", label: "我的收藏", icon: "heart" },
  { name: "history", label: "播放记录", icon: "clock" },
];

// 详情页不属于任何主栏目，侧栏不高亮，避免看起来像跳到了「我的收藏」。
const active = computed(() => String(route.name ?? ""));

function select(name: RootTab) {
  // 点当前栏目不压历史：vue-router 对同一地址本来就忽略，这里提前挡一下省一次导航。
  if (route.name !== name) void router.push({ name });
}
</script>

<template>
  <nav
    class="sidebar-rail relative col-start-1 row-start-1 flex min-h-0 min-w-0 flex-col"
    :class="{ 'is-collapsed': collapsed }"
  >
    <SidebarHeader :collapsed="collapsed" @toggle="toggleSidebar" />

    <SidebarRailItem
      v-for="item in items"
      :key="item.name"
      variant="nav"
      :collapsed="collapsed"
      :active="active === item.name"
      :label="item.label"
      :title="collapsed ? item.label : undefined"
      @click="select(item.name)"
    >
      <Icon :name="item.icon" :size="collapsed ? 20 : 17" />
    </SidebarRailItem>

    <SidebarPlaylists :authenticated="props.authenticated" :collapsed="collapsed" />

    <SidebarAccount
      :authenticated="props.authenticated"
      :account-label="props.accountLabel"
      :expire-time="props.expireTime"
      :collapsed="collapsed"
      @relogin="emit('relogin')"
      @logout="emit('logout')"
    />
  </nav>
</template>

<style scoped>
/* 轨道宽度由自己管：外层 grid 列是 auto，会逐帧跟着宽度走。 */
.sidebar-rail {
  width: var(--nav-w);
  transition: width 180ms cubic-bezier(0.2, 0, 0, 1);
}

.sidebar-rail.is-collapsed {
  width: var(--nav-w-collapsed);
}

/* 侧栏的歌单滚动区不要让原生滚动条占槽位：
   一是收起时 48px 轨道会把 28px 封面挤偏，二是形态切换时歌单行会突然变宽。
   滚动仍由 ScrollArea 的自绘滑块接管，滑块浮在行右缘之外。 */
.sidebar-rail :deep(.sa-host)::-webkit-scrollbar {
  width: 0;
  height: 0;
}

@media (prefers-reduced-motion: reduce) {
  .sidebar-rail {
    transition: none;
  }
}
</style>
