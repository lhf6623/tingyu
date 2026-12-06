<script setup lang="ts">
import { computed, onMounted, ref } from "vue";
import { api, errorText } from "../api";
import { useAuth } from "../stores/useAuth";
import { useCache } from "../stores/useCache";
import { usePlayer, type PlayMode } from "../stores/usePlayer";
import {
  SHORTCUT_LABELS,
  SHORTCUT_ORDER,
  formatCombo,
  useShortcuts,
  type ShortcutAction,
} from "../stores/useShortcuts";
import { ACCENTS, THEME_MODES, useTheme } from "../stores/useTheme";
import { useToast } from "../stores/useToast";
import { useWindowControls } from "../composables/useWindowControls";
import ScrollArea from "../components/ScrollArea.vue";

// 账号信息直接读会话 store：外壳不再按路由特判后往下传 props。
const { accountLabel, expireTime, logout } = useAuth();

// 构建时注入（vite.config.ts 从 package.json 读），版本号不在这里手写。
const version = __APP_VERSION__;

const player = usePlayer();
const { state } = player;
const toast = useToast();
const cache = useCache();
const { openDevtools } = useWindowControls();
// 解构后 mode / accent 是顶层 ref，模板里会自动解包成值。
const { mode: themeMode, accent: themeAccent, setMode, setAccent } = useTheme();

// 解构出来的 bindings / globalOn / recording / error 是顶层 ref，模板里直接当值用。
const {
  bindings,
  globalOn,
  recording,
  error: shortcutError,
  startRecording,
  setGlobal,
  resetAll,
} = useShortcuts();

function keyText(action: ShortcutAction): string {
  return recording.value === action ? "按下组合键…" : formatCombo(bindings.value[action]);
}

const cacheBytes = ref(0);

const modeText = computed(() => {
  const map: Record<PlayMode, string> = {
    "repeat-all": "列表循环",
    order: "顺序播放",
    "repeat-one": "单曲循环",
    shuffle: "随机播放",
  };
  return map[state.mode];
});

const cacheText = computed(() => {
  const bytes = cacheBytes.value;
  if (bytes <= 0) return "空";
  if (bytes < 1024) return `${bytes} B`;
  if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(1)} KB`;
  return `${(bytes / 1024 / 1024).toFixed(1)} MB`;
});

const expireText = computed(() => {
  const raw = expireTime.value;
  if (!raw || raw.length < 8) return "未知";
  return `${raw.slice(0, 4)}-${raw.slice(4, 6)}-${raw.slice(6, 8)}`;
});

async function refreshCache() {
  try {
    cacheBytes.value = await api.lyricsCacheSize();
  } catch {
    cacheBytes.value = 0;
  }
}

/** 清掉页面级缓存，收藏 / 歌单 / 最近播放在下次进入时重新请求。 */
function refreshData() {
  cache.invalidate();
  toast.info("已清空页面缓存，切换页面会重新加载");
}

/** 整个 WebView 重新加载，用于开发时拉取最新前端代码，免去重启应用。 */
function reloadUI() {
  window.location.reload();
}

async function clearCache() {
  try {
    const freed = await api.clearLyricsCache();
    toast.info(freed > 0 ? "歌词缓存已清除" : "缓存本来就是空的");
    await refreshCache();
  } catch (error) {
    toast.error(errorText(error));
  }
}

onMounted(() => void refreshCache());
</script>

<template>
  <ScrollArea class="sa-page">
    <section class="page pb-6 [container-type:inline-size]">
      <header class="mb-4.5"><h2 class="text-lg font-medium">设置</h2></header>

      <div class="cols grid grid-cols-2 items-start gap-x-3.5">
        <div class="min-w-0">
          <div class="mb-3.5 rounded-lg bg-surface px-4.5 pb-4 pt-3.5">
            <h3 class="mb-1.5 text-sm font-medium text-muted">外观</h3>
            <div class="flex items-center justify-between py-2">
              <span class="text-base">主题</span>
              <div class="flex gap-0.5 rounded-md bg-shell p-[3px]">
                <button
                  v-for="item in THEME_MODES"
                  :key="item.value"
                  class="rounded-sm px-3 py-[3px] text-sm"
                  :class="
                    themeMode === item.value
                      ? 'bg-panel text-ink shadow-[0_1px_3px_rgba(0,0,0,.09)]'
                      : 'text-faint'
                  "
                  @click="setMode(item.value)"
                >
                  {{ item.label }}
                </button>
              </div>
            </div>
            <div class="flex items-center justify-between py-2">
              <span class="text-base">强调色</span>
              <div class="flex items-center gap-3 pr-1">
                <button
                  v-for="item in ACCENTS"
                  :key="item.value"
                  class="relative h-[17px] w-[17px] flex-none rounded-full transition-transform hover:scale-[1.12]"
                  :class="
                    themeAccent === item.value
                      ? `after:absolute after:-inset-1 after:rounded-full after:border-2 after:border-solid after:border-muted after:content-['']`
                      : ''
                  "
                  :style="{ background: item.swatch }"
                  :title="item.label"
                  :aria-label="item.label"
                  :aria-pressed="themeAccent === item.value"
                  @click="setAccent(item.value)"
                />
              </div>
            </div>
            <p class="mt-2 text-xs leading-[1.7] text-faint">「跟随系统」随系统深浅模式自动切换。</p>
          </div>

          <div class="mb-3.5 rounded-lg bg-surface px-4.5 pb-4 pt-3.5">
            <h3 class="mb-1.5 text-sm font-medium text-muted">播放</h3>
            <div class="flex items-center justify-between py-2">
              <span class="text-base">音质</span>
              <div class="flex gap-0.5 rounded-md bg-shell p-[3px]">
                <button
                  class="rounded-sm px-3 py-[3px] text-sm"
                  :class="
                    state.quality === 'standard'
                      ? 'bg-panel text-ink shadow-[0_1px_3px_rgba(0,0,0,.09)]'
                      : 'text-faint'
                  "
                  @click="player.setQuality('standard')"
                >
                  标准
                </button>
                <button
                  class="rounded-sm px-3 py-[3px] text-sm"
                  :class="
                    state.quality === 'lossless'
                      ? 'bg-panel text-ink shadow-[0_1px_3px_rgba(0,0,0,.09)]'
                      : 'text-faint'
                  "
                  @click="player.setQuality('lossless')"
                >
                  无损
                </button>
              </div>
            </div>
            <div class="flex items-center justify-between py-2">
              <span class="text-base">播放模式</span>
              <button class="text-sm text-muted hover:text-ink" @click="player.cycleMode()">
                {{ modeText }} ›
              </button>
            </div>
            <p class="mt-2 text-xs leading-[1.7] text-faint">无损需账号权限，实际音质以服务端为准。</p>
          </div>

          <div class="mb-3.5 rounded-lg bg-surface px-4.5 pb-4 pt-3.5">
            <h3 class="mb-1.5 text-sm font-medium text-muted">窗口</h3>
            <div class="flex items-center justify-between py-2">
              <span class="text-base">关闭窗口时最小化到托盘</span>
              <button
                class="relative h-[19px] w-[34px] flex-none rounded-lg transition-colors"
                :class="state.closeToTray ? 'bg-accent' : 'bg-line'"
                :aria-pressed="state.closeToTray"
                @click="player.setCloseToTray(!state.closeToTray)"
              >
                <span
                  class="absolute left-0.5 top-0.5 h-[15px] w-[15px] rounded-full bg-panel transition-transform"
                  :class="state.closeToTray ? 'translate-x-[15px]' : ''"
                />
              </button>
            </div>
            <p class="mt-2 text-xs leading-[1.7] text-faint">关闭后应用在托盘继续运行，右键托盘图标可退出。</p>
          </div>

          <div class="mb-3.5 rounded-lg bg-surface px-4.5 pb-4 pt-3.5">
            <h3 class="mb-1.5 text-sm font-medium text-muted">快捷键</h3>
            <div v-for="action in SHORTCUT_ORDER" :key="action" class="flex items-center justify-between py-2">
              <span class="text-base">{{ SHORTCUT_LABELS[action] }}</span>
              <span class="flex items-center gap-2.5">
                <button
                  class="min-w-[110px] flex-none rounded-sm border border-solid border-b-2 bg-panel px-3 py-[3px] text-center text-sm"
                  :class="
                    recording === action
                      ? 'border-accent text-accent'
                      : 'border-line text-muted hover:text-ink'
                  "
                  @click="startRecording(action)"
                >
                  {{ keyText(action) }}
                </button>
                <span class="flex items-center gap-1.5" title="系统级快捷键，窗口未聚焦时也生效">
                  <span class="text-xs text-faint">全局</span>
                  <button
                    class="relative h-[19px] w-[34px] flex-none rounded-lg transition-colors"
                    :class="globalOn[action] ? 'bg-accent' : 'bg-line'"
                    :aria-pressed="globalOn[action]"
                    @click="setGlobal(action, !globalOn[action])"
                  >
                    <span
                      class="absolute left-0.5 top-0.5 h-[15px] w-[15px] rounded-full bg-panel transition-transform"
                      :class="globalOn[action] ? 'translate-x-[15px]' : ''"
                    />
                  </button>
                </span>
              </span>
            </div>
            <p v-if="shortcutError" class="mt-1.5 text-xs text-danger">{{ shortcutError }}</p>
            <div class="flex items-center justify-between py-2">
              <span class="text-base">恢复默认键位</span>
              <button class="rounded-sm bg-panel px-[13px] py-1 text-sm text-muted hover:text-ink" @click="resetAll">
                重置
              </button>
            </div>
            <p class="mt-2 text-xs leading-[1.7] text-faint">
              Esc 取消录制，Delete 清除键位；「全局」打开后窗口未聚焦也生效。
            </p>
          </div>
        </div>

        <div class="min-w-0">
          <div class="mb-3.5 rounded-lg bg-surface px-4.5 pb-4 pt-3.5">
            <h3 class="mb-1.5 text-sm font-medium text-muted">缓存</h3>
            <div class="flex items-center justify-between py-2">
              <span class="text-base">重新加载界面</span>
              <button class="rounded-sm bg-panel px-[13px] py-1 text-sm text-muted hover:text-ink" @click="reloadUI">
                重新加载
              </button>
            </div>
            <div class="flex items-center justify-between py-2">
              <span class="text-base">打开控制台</span>
              <button class="rounded-sm bg-panel px-[13px] py-1 text-sm text-muted hover:text-ink" @click="openDevtools">
                打开
              </button>
            </div>
            <div class="flex items-center justify-between py-2">
              <span class="text-base">刷新收藏与歌单</span>
              <button class="rounded-sm bg-panel px-[13px] py-1 text-sm text-muted hover:text-ink" @click="refreshData">
                刷新
              </button>
            </div>
            <div class="flex items-center justify-between py-2">
              <span class="text-base">歌词缓存</span>
              <span class="text-sm text-faint">{{ cacheText }}</span>
            </div>
            <div class="flex items-center justify-between py-2">
              <span class="text-base">清除歌词缓存</span>
              <button class="rounded-sm bg-panel px-[13px] py-1 text-sm text-danger" @click="clearCache">
                清除
              </button>
            </div>
            <p class="mt-2 text-xs leading-[1.7] text-faint">重新加载会刷新整个页面；歌词文本按 90 天缓存。</p>
          </div>

          <div class="mb-3.5 rounded-lg bg-surface px-4.5 pb-4 pt-3.5">
            <h3 class="mb-1.5 text-sm font-medium text-muted">账号</h3>
            <div class="flex items-center justify-between py-2">
              <span class="text-base">当前账号</span>
              <span class="text-sm text-faint">{{ accountLabel ?? "未登录" }}</span>
            </div>
            <div class="flex items-center justify-between py-2">
              <span class="text-base">音乐会话到期</span>
              <span class="text-sm text-faint">{{ expireText }}</span>
            </div>
            <div class="flex items-center justify-between py-2">
              <span class="text-base">退出登录</span>
              <button class="rounded-sm bg-panel px-[13px] py-1 text-sm text-danger" @click="logout()">
                退出
              </button>
            </div>
            <p class="mt-2 text-xs leading-[1.7] text-faint">会话失效后需重新扫码登录。</p>
          </div>

          <div class="mb-3.5 rounded-lg bg-surface px-4.5 pb-4 pt-3.5">
            <h3 class="mb-1.5 text-sm font-medium text-muted">关于</h3>
            <div class="flex items-center justify-between py-2">
              <span class="text-base">版本</span>
              <span class="text-sm text-faint">{{ version }}</span>
            </div>
            <p class="mt-2 text-xs leading-[1.7] text-faint">
              听屿 Tingyu · 非官方第三方桌面客户端，与任何音乐服务提供方无隶属或合作关系，仅供个人学习自用。
            </p>
          </div>
        </div>
      </div>
    </section>
  </ScrollArea>
</template>

<style scoped>
/* 两列铺满内容区。container query 按内容区自身宽度判断，
 * 比 viewport 媒体查询准——视口宽度还要先扣掉侧栏 202px。 */
@container (max-width: 694px) {
  .cols {
    grid-template-columns: minmax(0, 1fr);
  }
}
</style>
