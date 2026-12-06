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
    <section class="page">
      <header class="head"><h2>设置</h2></header>

      <div class="cols">
        <div class="col">
          <div class="group">
            <h3>外观</h3>
            <div class="row">
              <span class="label">主题</span>
              <div class="segmented">
                <button
                  v-for="item in THEME_MODES"
                  :key="item.value"
                  :class="{ on: themeMode === item.value }"
                  @click="setMode(item.value)"
                >
                  {{ item.label }}
                </button>
              </div>
            </div>
            <div class="row">
              <span class="label">强调色</span>
              <div class="swatches">
                <button
                  v-for="item in ACCENTS"
                  :key="item.value"
                  class="swatch"
                  :class="{ on: themeAccent === item.value }"
                  :style="{ background: item.swatch }"
                  :title="item.label"
                  :aria-label="item.label"
                  :aria-pressed="themeAccent === item.value"
                  @click="setAccent(item.value)"
                />
              </div>
            </div>
            <p class="note">「跟随系统」随系统深浅模式自动切换。</p>
          </div>

          <div class="group">
            <h3>播放</h3>
            <div class="row">
              <span class="label">音质</span>
              <div class="segmented">
                <button :class="{ on: state.quality === 'standard' }" @click="player.setQuality('standard')">
                  标准
                </button>
                <button :class="{ on: state.quality === 'lossless' }" @click="player.setQuality('lossless')">
                  无损
                </button>
              </div>
            </div>
            <div class="row">
              <span class="label">播放模式</span>
              <button class="value" @click="player.cycleMode()">{{ modeText }} ›</button>
            </div>
            <p class="note">无损需账号权限，实际音质以服务端为准。</p>
          </div>

          <div class="group">
            <h3>窗口</h3>
            <div class="row">
              <span class="label">关闭窗口时最小化到托盘</span>
              <button
                class="switch"
                :class="{ on: state.closeToTray }"
                :aria-pressed="state.closeToTray"
                @click="player.setCloseToTray(!state.closeToTray)"
              >
                <span class="knob" />
              </button>
            </div>
            <p class="note">关闭后应用在托盘继续运行，右键托盘图标可退出。</p>
          </div>

          <div class="group">
            <h3>快捷键</h3>
            <div v-for="action in SHORTCUT_ORDER" :key="action" class="row">
              <span class="label">{{ SHORTCUT_LABELS[action] }}</span>
              <span class="keys">
                <button
                  class="keycap"
                  :class="{ recording: recording === action }"
                  @click="startRecording(action)"
                >
                  {{ keyText(action) }}
                </button>
                <span class="global-toggle" title="系统级快捷键，窗口未聚焦时也生效">
                  <span class="mini-label">全局</span>
                  <button
                    class="switch"
                    :class="{ on: globalOn[action] }"
                    :aria-pressed="globalOn[action]"
                    @click="setGlobal(action, !globalOn[action])"
                  >
                    <span class="knob" />
                  </button>
                </span>
              </span>
            </div>
            <p v-if="shortcutError" class="bad-note">{{ shortcutError }}</p>
            <div class="row">
              <span class="label">恢复默认键位</span>
              <button class="action" @click="resetAll">重置</button>
            </div>
            <p class="note">Esc 取消录制，Delete 清除键位；「全局」打开后窗口未聚焦也生效。</p>
          </div>
            </div>

            <div class="col">
          <div class="group">
            <h3>缓存</h3>
            <div class="row">
              <span class="label">重新加载界面</span>
              <button class="action" @click="reloadUI">重新加载</button>
            </div>
            <div class="row">
              <span class="label">打开控制台</span>
              <button class="action" @click="openDevtools">打开</button>
            </div>
            <div class="row">
              <span class="label">刷新收藏与歌单</span>
              <button class="action" @click="refreshData">刷新</button>
            </div>
            <div class="row">
              <span class="label">歌词缓存</span>
              <span class="value static">{{ cacheText }}</span>
            </div>
            <div class="row">
              <span class="label">清除歌词缓存</span>
              <button class="danger" @click="clearCache">清除</button>
            </div>
            <p class="note">重新加载会刷新整个页面；歌词文本按 90 天缓存。</p>
          </div>

          <div class="group">
            <h3>账号</h3>
            <div class="row">
              <span class="label">当前账号</span>
              <span class="value static">{{ accountLabel ?? "未登录" }}</span>
            </div>
            <div class="row">
              <span class="label">音乐会话到期</span>
              <span class="value static">{{ expireText }}</span>
            </div>
            <div class="row">
              <span class="label">退出登录</span>
              <button class="danger" @click="logout()">退出</button>
            </div>
            <p class="note">会话失效后需重新扫码登录。</p>
          </div>

          <div class="group">
            <h3>关于</h3>
            <div class="row">
              <span class="label">版本</span>
              <span class="value static">{{ version }}</span>
            </div>
            <p class="note">
              听屿 Tingyu · 非官方第三方桌面客户端，与任何音乐服务提供方无隶属或合作关系，仅供个人学习自用。
            </p>
          </div>
        </div>
      </div>
    </section>
  </ScrollArea>
</template>

<style scoped>
.page {
  padding-bottom: 24px;
}

/* 两列铺满内容区。用 container query 按内容区自身宽度判断，比 viewport 媒体查询
 * 准——视口宽度还要先扣掉侧栏 202px，用媒体查询会把默认 1100 宽的窗口误判成单列。 */
.page {
  container-type: inline-size;
}

.cols {
  display: grid;
  grid-template-columns: repeat(2, minmax(0, 1fr));
  gap: 0 14px;
  align-items: start;
}

/* 内容区窄到放不下两列（每列至少 340px）时退回单列 */
@container (max-width: 694px) {
  .cols {
    grid-template-columns: minmax(0, 1fr);
  }
}

.col {
  min-width: 0;
}

.head {
  margin-bottom: 18px;
}

.head h2 {
  font-size: var(--fs-lg);
  font-weight: 500;
}

/* 每个分组是白色面板里一块浅灰圆角卡，行之间靠留白分开，全站不再有横线 */
.group {
  margin-bottom: 14px;
  padding: 14px 18px 16px;
  background: var(--surface);
  border-radius: var(--r-lg);
}

.group h3 {
  font-size: var(--fs-sm);
  font-weight: 500;
  color: var(--muted);
  margin-bottom: 6px;
}

.row {
  display: flex;
  align-items: center;
  justify-content: space-between;
  padding: 9px 0;
}

.label {
  font-size: var(--fs-base);
}

.value {
  font-size: var(--fs-sm);
  color: var(--muted);
}

.value:hover:not(.static) {
  color: var(--text);
}

.value.static {
  color: var(--faint);
}

.segmented {
  display: flex;
  gap: 2px;
  padding: 3px;
  background: var(--base);
  border-radius: var(--r-md);
}

.segmented button {
  font-size: var(--fs-sm);
  color: var(--faint);
  padding: 3px 12px;
  border-radius: var(--r-sm);
}

.segmented button.on {
  color: var(--text);
  background: var(--bg);
  box-shadow: 0 1px 3px rgba(0, 0, 0, 0.09);
}

.swatches {
  display: flex;
  align-items: center;
  gap: 12px;
  padding-right: 4px;
}

.swatch {
  position: relative;
  width: 17px;
  height: 17px;
  flex: none;
  border-radius: 50%;
  transition: transform 0.14s ease;
}

.swatch:hover {
  transform: scale(1.12);
}

/* 选中环用伪元素 border 画圆：整数像素、跟随圆角，不会像非整数 box-shadow
 * 那样在缩放屏上被像素对齐成一厚一薄。inset 负值留出底色间隙。 */
.swatch.on::after {
  content: "";
  position: absolute;
  inset: -4px;
  border-radius: 50%;
  border: 2px solid var(--muted);
}

.action,
.danger {
  font-size: var(--fs-sm);
  color: var(--muted);
  background: var(--bg);
  border-radius: var(--r-sm);
  padding: 4px 13px;
}

/* 键位帽：仿按键的浅底描边小方块，录制中用强调色提示在等输入。
 * 右侧「全局」开关复用窗口组的 switch 样式。 */
.keycap {
  font-size: var(--fs-sm);
  color: var(--muted);
  background: var(--bg);
  border: 1px solid var(--line-strong);
  border-bottom-width: 2px;
  border-radius: var(--r-sm);
  padding: 3px 12px;
  min-width: 110px;
  text-align: center;
  flex: none;
}

.keycap:hover {
  color: var(--text);
}

.keycap.recording {
  color: var(--accent);
  border-color: var(--accent);
}

.keys {
  display: flex;
  align-items: center;
  gap: 10px;
}

.global-toggle {
  display: flex;
  align-items: center;
  gap: 6px;
}

.mini-label {
  font-size: var(--fs-xs);
  color: var(--faint);
}

.bad-note {
  margin-top: 6px;
  font-size: var(--fs-xs);
  color: var(--danger);
}

.action:hover {
  color: var(--text);
}

.danger {
  color: var(--danger);
}

.switch {
  position: relative;
  width: 34px;
  height: 19px;
  border-radius: var(--r-lg);
  background: var(--line-strong);
  transition: background 0.15s ease;
  flex: none;
}

.switch.on {
  background: var(--accent);
}

.knob {
  position: absolute;
  top: 2px;
  left: 2px;
  width: 15px;
  height: 15px;
  border-radius: 50%;
  background: var(--bg);
  transition: transform 0.15s ease;
}

.switch.on .knob {
  transform: translateX(15px);
}

.note {
  margin-top: 8px;
  font-size: var(--fs-xs);
  line-height: 1.7;
  color: var(--faint);
}
</style>
