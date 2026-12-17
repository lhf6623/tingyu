<script setup lang="ts">
import { computed, onMounted, ref } from "vue";
import { api, errorText, type LyricDisplayMode, type LyricFontFamily, type LyricOrientation } from "../api";
import Icon from "../components/Icon.vue";
import Range from "../components/Range.vue";
import { LYRIC_FONT_OPTIONS, lyricsSurfaceVars } from "../lyricsStyle";
import { useAuth } from "../stores/useAuth";
import { useCache } from "../stores/useCache";
import { useDesktopLyrics } from "../stores/useDesktopLyrics";
import { usePlayer, type PlayMode } from "../stores/usePlayer";
import {
  SHORTCUT_LABELS,
  SHORTCUT_ORDER,
  formatCombo,
  useShortcuts,
  type ShortcutAction,
} from "../stores/useShortcuts";
import { SIDEBAR_TOGGLE_COMBO } from "../stores/useSidebar";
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
const {
  open: desktopLyricsOpen,
  locked: desktopLyricsLocked,
  settings: lyricsSettings,
  toggle: toggleDesktopLyrics,
  setLocked: setDesktopLyricsLocked,
  updateSettings: updateLyricsSettings,
  resetSettings: resetLyricsSettings,
} = useDesktopLyrics();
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

const backgroundTransparencyPercent = computed(() =>
  Math.round((1 - lyricsSettings.backgroundOpacity) * 100),
);

/** 字号滑块的取值区间。 */
const FONT_SIZE_MIN = 14;
const FONT_SIZE_MAX = 40;

/**
 * 设置页里的迷你预览：皮肤变量和歌词窗共用 lyricsSurfaceVars，
 * 底纹 / 描边 / 文字阴影由 styles.css 的 .lyrics-surface 消费，改一处两边一致。
 */
const lyricsPreviewStyle = computed<Record<string, string>>(() =>
  lyricsSurfaceVars(lyricsSettings),
);

function setLyricsOrientation(orientation: LyricOrientation): void {
  updateLyricsSettings({ orientation });
}

function setLyricsMode(mode: LyricDisplayMode): void {
  updateLyricsSettings({ mode });
}

function setLyricsFontFamily(event: Event): void {
  updateLyricsSettings({ fontFamily: (event.target as HTMLSelectElement).value as LyricFontFamily });
}

function setLyricsFontSize(value: number): void {
  updateLyricsSettings({ fontSize: value });
}

function setLyricsBackgroundOpacity(value: number): void {
  // 滑块展示的是「透明度」：100% = 完全透明，0% = 实色；存储仍是 opacity。
  updateLyricsSettings({ backgroundOpacity: 1 - value / 100 });
}

function setLyricsTextColor(event: Event): void {
  updateLyricsSettings({ textColor: (event.target as HTMLInputElement).value });
}

function setLyricsBackgroundColor(event: Event): void {
  updateLyricsSettings({ backgroundColor: (event.target as HTMLInputElement).value });
}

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

async function openAudioLogFolder() {
  try {
    await api.openAudioLogFolder();
  } catch (error) {
    toast.error(errorText(error));
  }
}

async function markAudioStutter() {
  try {
    await api.markAudioStutter();
    toast.info("已把这个时刻记入音频日志");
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

      <div class="mb-3.5 rounded-lg bg-surface px-4.5 pb-4 pt-3.5">
        <div class="flex items-start justify-between gap-3">
          <div class="min-w-0">
            <h3 class="text-sm font-medium text-muted">桌面歌词</h3>
            <p class="mt-1 text-xs leading-[1.7] text-faint">
              独立置顶歌词窗。下面的样式会实时同步到歌词窗，改动自动保存。
            </p>
          </div>
          <button
            class="flex-none rounded-sm bg-panel px-3 py-1 text-sm text-muted transition-colors hover:text-ink"
            @click="resetLyricsSettings"
          >
            恢复默认
          </button>
        </div>

        <div class="lyrics-layout mt-3.5 grid gap-4">
          <div class="min-w-0">
            <div class="lyrics-preview-stage">
              <div
                class="lyrics-preview lyrics-surface"
                :style="lyricsPreviewStyle"
                :class="{
                  'is-clear': lyricsSettings.backgroundOpacity <= 0.001,
                  'is-double': lyricsSettings.mode === 'double',
                  'is-vertical': lyricsSettings.orientation === 'vertical',
                }"
              >
                <template v-if="lyricsSettings.orientation === 'vertical'">
                  <div v-if="lyricsSettings.mode === 'double'" class="preview-vslots">
                    <div class="preview-vslot is-top">
                      <div class="preview-vcol is-next">来抚慰我心</div>
                      <div
                        v-if="lyricsSettings.showTranslation"
                        class="preview-vcol is-translation-next"
                      >To soothe</div>
                    </div>
                    <div class="preview-vslot is-bottom">
                      <div class="preview-vcol is-current">看她的温柔</div>
                      <div v-if="lyricsSettings.showTranslation" class="preview-vcol is-translation">
                        Look at her
                      </div>
                    </div>
                  </div>
                  <div v-else class="preview-vtext">
                    <div class="preview-vcol is-current">看她的温柔</div>
                    <div v-if="lyricsSettings.showTranslation" class="preview-vcol is-translation">
                      Look at her
                    </div>
                  </div>
                </template>
                <template v-else>
                  <div v-if="lyricsSettings.mode === 'double'" class="preview-next-block">
                    <div class="preview-next">来抚慰我的心伤</div>
                    <div
                      v-if="lyricsSettings.showTranslation"
                      class="preview-next-translation"
                    >To soothe my heart</div>
                  </div>
                  <div class="preview-current-block">
                    <div class="preview-current">看她的温柔善良</div>
                    <div v-if="lyricsSettings.showTranslation" class="preview-translation">
                      Look at her gentle kindness
                    </div>
                  </div>
                </template>
              </div>
              <span class="preview-tag">实时预览</span>
            </div>

            <div class="mt-3 rounded-md bg-shell px-3 py-1">
              <div class="flex items-center justify-between py-1.5">
                <span class="text-base">显示桌面歌词</span>
                <button
                  class="relative h-[19px] w-[34px] flex-none rounded-lg transition-colors"
                  :class="desktopLyricsOpen ? 'bg-accent' : 'bg-line'"
                  :aria-pressed="desktopLyricsOpen"
                  title="独立置顶歌词窗，可锁定 / 鼠标穿透"
                  @click="toggleDesktopLyrics"
                >
                  <span
                    class="absolute left-0.5 top-0.5 h-[15px] w-[15px] rounded-full bg-panel transition-transform"
                    :class="desktopLyricsOpen ? 'translate-x-[15px]' : ''"
                  />
                </button>
              </div>
              <div class="flex items-center justify-between py-1.5">
                <span class="text-base" :class="desktopLyricsOpen ? '' : 'text-faint'">锁定（鼠标穿透）</span>
                <button
                  class="relative h-[19px] w-[34px] flex-none rounded-lg transition-colors disabled:cursor-not-allowed disabled:opacity-40"
                  :class="desktopLyricsLocked && desktopLyricsOpen ? 'bg-accent' : 'bg-line'"
                  :aria-pressed="desktopLyricsLocked && desktopLyricsOpen"
                  :disabled="!desktopLyricsOpen"
                  title="锁定后歌词窗忽略鼠标，适合边工作边看"
                  @click="setDesktopLyricsLocked(!desktopLyricsLocked)"
                >
                  <span
                    class="absolute left-0.5 top-0.5 h-[15px] w-[15px] rounded-full bg-panel transition-transform"
                    :class="desktopLyricsLocked && desktopLyricsOpen ? 'translate-x-[15px]' : ''"
                  />
                </button>
              </div>
              <p class="pb-1.5 pt-0.5 text-xs leading-[1.7] text-faint">
                锁定后歌词窗忽略鼠标；解锁可在本页或托盘菜单操作。
              </p>
            </div>
          </div>

          <div class="min-w-0 rounded-md bg-shell px-3 py-1">
            <div class="flex items-center justify-between py-1.5">
              <span class="text-base">展示方向</span>
              <div class="flex gap-0.5 rounded-md bg-surface p-[3px]">
                <button
                  class="rounded-sm px-3 py-[3px] text-sm"
                  :class="
                    lyricsSettings.orientation === 'horizontal'
                      ? 'bg-panel text-ink shadow-[0_1px_3px_rgba(0,0,0,.09)]'
                      : 'text-faint'
                  "
                  @click="setLyricsOrientation('horizontal')"
                >
                  横向
                </button>
                <button
                  class="rounded-sm px-3 py-[3px] text-sm"
                  :class="
                    lyricsSettings.orientation === 'vertical'
                      ? 'bg-panel text-ink shadow-[0_1px_3px_rgba(0,0,0,.09)]'
                      : 'text-faint'
                  "
                  @click="setLyricsOrientation('vertical')"
                >
                  竖向
                </button>
              </div>
            </div>

            <div class="flex items-center justify-between py-1.5">
              <span class="text-base">展示模式</span>
              <div class="flex gap-0.5 rounded-md bg-surface p-[3px]">
                <button
                  class="rounded-sm px-3 py-[3px] text-sm"
                  :class="
                    lyricsSettings.mode === 'single'
                      ? 'bg-panel text-ink shadow-[0_1px_3px_rgba(0,0,0,.09)]'
                      : 'text-faint'
                  "
                  @click="setLyricsMode('single')"
                >
                  {{ lyricsSettings.orientation === 'vertical' ? '一竖' : '单行' }}
                </button>
                <button
                  class="rounded-sm px-3 py-[3px] text-sm"
                  :class="
                    lyricsSettings.mode === 'double'
                      ? 'bg-panel text-ink shadow-[0_1px_3px_rgba(0,0,0,.09)]'
                      : 'text-faint'
                  "
                  @click="setLyricsMode('double')"
                >
                  {{ lyricsSettings.orientation === 'vertical' ? '两竖' : '双行' }}
                </button>
              </div>
            </div>

            <div class="flex items-center justify-between py-1.5">
              <span class="text-base">字体</span>
              <span class="relative flex items-center">
                <select
                  class="appearance-none rounded-sm bg-surface py-1 pl-2.5 pr-7 text-sm text-muted outline-none transition-colors hover:text-ink"
                  :value="lyricsSettings.fontFamily"
                  aria-label="歌词字体"
                  @change="setLyricsFontFamily"
                >
                  <option v-for="font in LYRIC_FONT_OPTIONS" :key="font.value" :value="font.value">
                    {{ font.label }}
                  </option>
                </select>
                <Icon name="down" :size="12" class="pointer-events-none absolute right-2 text-faint" />
              </span>
            </div>

            <div class="py-1.5">
              <div class="flex items-center justify-between">
                <span class="text-base">字号</span>
                <span class="text-xs tabular-nums text-faint">{{ lyricsSettings.fontSize }}px</span>
              </div>
              <Range
                class="mt-1.5"
                :model-value="lyricsSettings.fontSize"
                :min="FONT_SIZE_MIN"
                :max="FONT_SIZE_MAX"
                aria-label="歌词字号"
                @update:model-value="setLyricsFontSize"
              />
            </div>

            <div class="flex items-center justify-between py-1.5">
              <span class="text-base">字体颜色</span>
              <span class="flex items-center gap-2">
                <input
                  class="color-swatch"
                  type="color"
                  :value="lyricsSettings.textColor"
                  aria-label="字体颜色"
                  @input="setLyricsTextColor"
                />
                <span class="w-[58px] text-right text-xs tabular-nums text-faint">
                  {{ lyricsSettings.textColor.toUpperCase() }}
                </span>
              </span>
            </div>

            <div class="flex items-center justify-between py-1.5">
              <span class="text-base">背景颜色</span>
              <span class="flex items-center gap-2">
                <input
                  class="color-swatch"
                  type="color"
                  :value="lyricsSettings.backgroundColor"
                  aria-label="背景颜色"
                  @input="setLyricsBackgroundColor"
                />
                <span class="w-[58px] text-right text-xs tabular-nums text-faint">
                  {{ lyricsSettings.backgroundColor.toUpperCase() }}
                </span>
              </span>
            </div>

            <div class="py-1.5">
              <div class="flex items-center justify-between">
                <span class="text-base">背景透明度</span>
                <span class="text-xs tabular-nums text-faint">{{ backgroundTransparencyPercent }}%</span>
              </div>
              <Range
                class="mt-1.5"
                :model-value="backgroundTransparencyPercent"
                aria-label="歌词背景透明度"
                @update:model-value="setLyricsBackgroundOpacity"
              />
            </div>

            <div class="flex items-center justify-between py-1.5">
              <span class="text-base">显示翻译</span>
              <button
                class="relative h-[19px] w-[34px] flex-none rounded-lg transition-colors"
                :class="lyricsSettings.showTranslation ? 'bg-accent' : 'bg-line'"
                :aria-pressed="lyricsSettings.showTranslation"
                @click="updateLyricsSettings({ showTranslation: !lyricsSettings.showTranslation })"
              >
                <span
                  class="absolute left-0.5 top-0.5 h-[15px] w-[15px] rounded-full bg-panel transition-transform"
                  :class="lyricsSettings.showTranslation ? 'translate-x-[15px]' : ''"
                />
              </button>
            </div>
          </div>
        </div>
      </div>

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

            <!-- 侧栏开关只在窗口内监听，不注册系统级快捷键，所以这行只展示、没有「全局」开关。 -->
            <div
              class="mt-1 flex items-center justify-between border-t border-solid border-[color-mix(in_srgb,var(--text)_8%,transparent)] pb-2 pt-2.5"
            >
              <span class="text-base">展开 / 收起侧栏</span>
              <span class="flex items-center gap-2.5">
                <span
                  class="min-w-[110px] flex-none rounded-sm border border-solid border-b-2 border-line bg-panel px-3 py-[3px] text-center text-sm text-faint"
                  :title="`${formatCombo(SIDEBAR_TOGGLE_COMBO)} · 只在听屿窗口聚焦时生效`"
                >
                  {{ formatCombo(SIDEBAR_TOGGLE_COMBO) }}
                </span>
                <span class="text-xs text-faint">仅窗口内</span>
              </span>
            </div>

            <p class="mt-2 text-xs leading-[1.7] text-faint">
              Esc 取消录制，Delete 清除键位；「全局」打开后窗口未聚焦也生效。音量每次调整 5%，侧栏开关不参与全局注册。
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
            <h3 class="mb-1.5 text-sm font-medium text-muted">音频诊断</h3>
            <div class="flex items-center justify-between py-2">
              <span class="text-base">刚才卡顿了</span>
              <button class="rounded-sm bg-panel px-[13px] py-1 text-sm text-muted hover:text-ink" @click="markAudioStutter">
                标记卡顿
              </button>
            </div>
            <div class="flex items-center justify-between py-2">
              <span class="text-base">音频诊断日志</span>
              <button class="rounded-sm bg-panel px-[13px] py-1 text-sm text-muted hover:text-ink" @click="openAudioLogFolder">
                打开日志目录
              </button>
            </div>
            <p class="mt-2 text-xs leading-[1.7] text-faint">
              听到卡顿时点「标记卡顿」，再把日志目录里的 audio.log / audio.old.log 发给开发者。日志只记录播放时间线与缓冲状态，不含登录凭据或音频地址。
            </p>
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

/* 桌面歌词设置：宽卡片内部两栏（预览 / 控件），窄窗口自动落成一栏。 */
@container (min-width: 720px) {
  .lyrics-layout {
    grid-template-columns: minmax(0, 0.95fr) minmax(0, 1.05fr);
  }
}

.lyrics-preview-stage {
  position: relative;
  display: flex;
  min-height: 172px;
  align-items: center;
  justify-content: center;
  overflow: hidden;
  border-radius: 10px;
  padding: 14px;
  background:
    radial-gradient(100% 120% at 14% 0%, rgba(255, 255, 255, 0.12), transparent 55%),
    linear-gradient(135deg, #26262f, #3a302c 55%, #18181d);
}

.lyrics-preview {
  display: flex;
  width: 100%;
  min-height: 132px;
  flex-direction: column;
  align-items: center;
  justify-content: center;
  gap: 3px;
  overflow: hidden;
  border-radius: 0;
  padding: 16px 18px;
  text-align: center;
  transition:
    background-color 0.2s ease,
    box-shadow 0.2s ease,
    color 0.2s ease;
}

.preview-current-block {
  display: flex;
  max-width: 100%;
  flex-direction: column;
  align-items: center;
  gap: 2px;
}

.preview-current {
  max-width: 100%;
  overflow: hidden;
  font-size: var(--lyrics-font-size, 22px);
  font-weight: 400;
  line-height: 1.3;
  letter-spacing: 0.01em;
  white-space: nowrap;
  text-overflow: ellipsis;
}

/* 双行和歌词窗一致：左上当前句、右下下一句，两句同字号、同字重。 */
.lyrics-preview.is-double {
  gap: 6px;
}

.lyrics-preview.is-double .preview-next-block {
  align-self: flex-start;
  max-width: 82%;
  text-align: left;
}

.lyrics-preview.is-double .preview-current-block {
  align-self: flex-end;
  width: 100%;
  max-width: 92%;
  align-items: flex-end;
  text-align: right;
}

/* 竖向展示：预览本身收成一条窄高窗，文字竖排。
 * 一竖居中；两竖和横向双行一样，左上 / 右下两个固定位置。 */
.lyrics-preview.is-vertical {
  width: 132px;
  height: 140px;
  min-height: 140px;
  padding: 12px 10px;
}

.preview-vslots {
  position: relative;
  width: 100%;
  height: 100%;
}

.preview-vslot {
  position: absolute;
  display: flex;
  gap: 2px;
}

.preview-vslot.is-top {
  top: 0;
  left: 0;
  align-items: flex-start;
}

.preview-vslot.is-bottom {
  right: 0;
  bottom: 0;
  flex-direction: row-reverse;
  align-items: flex-end;
}

.preview-vtext {
  display: flex;
  height: 100%;
  flex-direction: row-reverse;
  align-items: center;
  justify-content: center;
  gap: 3px;
}

.preview-vcol {
  writing-mode: vertical-rl;
  max-height: 100%;
  overflow: hidden;
  font-size: min(var(--lyrics-font-size, 22px), 18px);
  font-weight: 400;
  line-height: 1.3;
  letter-spacing: 0.06em;
  color: rgba(var(--lyrics-text-rgb, 255, 255, 255), 0.45);
  white-space: nowrap;
}

.preview-vcol.is-current {
  color: rgb(var(--lyrics-text-rgb, 255, 255, 255));
}

.preview-vcol.is-translation {
  font-size: min(calc(var(--lyrics-font-size, 22px) * 0.5), 12px);
  color: rgb(var(--lyrics-text-rgb, 255, 255, 255));
}

/* 两竖模式的下一句译文：跟正文一样压暗。 */
.preview-vcol.is-translation-next {
  font-size: min(calc(var(--lyrics-font-size, 22px) * 0.5), 12px);
  color: rgba(var(--lyrics-text-rgb, 255, 255, 255), 0.32);
}

.preview-vcol.is-next {
  color: rgba(var(--lyrics-text-rgb, 255, 255, 255), 0.32);
}

.preview-translation {
  max-width: 100%;
  overflow: hidden;
  font-size: max(10px, calc(var(--lyrics-font-size, 22px) * 0.56));
  line-height: 1.4;
  color: rgba(var(--lyrics-text-rgb, 255, 255, 255), 0.62);
  white-space: nowrap;
  text-overflow: ellipsis;
}

.preview-next {
  max-width: 100%;
  overflow: hidden;
  font-size: var(--lyrics-font-size, 22px);
  font-weight: 400;
  line-height: 1.3;
  color: rgba(var(--lyrics-text-rgb, 255, 255, 255), 0.55);
  white-space: nowrap;
  text-overflow: ellipsis;
}

/* 下一句的译文跟在它下面，比正文更淡，保持「下一句」退后的层级。 */
.preview-next-translation {
  margin-top: 2px;
  max-width: 100%;
  overflow: hidden;
  font-size: max(10px, calc(var(--lyrics-font-size, 22px) * 0.56));
  line-height: 1.4;
  color: rgba(var(--lyrics-text-rgb, 255, 255, 255), 0.34);
  white-space: nowrap;
  text-overflow: ellipsis;
}

.preview-tag {
  position: absolute;
  top: 8px;
  left: 10px;
  padding: 2px 7px;
  border-radius: 999px;
  background: rgba(0, 0, 0, 0.32);
  color: rgba(255, 255, 255, 0.5);
  font-size: 10px;
  pointer-events: none;
}

/* 原生 color input 收成一个干净色块；点击仍会打开系统取色器。 */
.color-swatch {
  width: 22px;
  height: 22px;
  flex: none;
  padding: 0;
  border: none;
  border-radius: 6px;
  background: transparent;
  cursor: pointer;
  appearance: none;
}

.color-swatch::-webkit-color-swatch-wrapper {
  padding: 0;
}

.color-swatch::-webkit-color-swatch {
  border: 1px solid var(--line-strong);
  border-radius: 6px;
}
</style>
