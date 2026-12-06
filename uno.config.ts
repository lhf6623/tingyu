import { defineConfig, presetWind3 } from "unocss";

/**
 * 样式的统一入口（渐进迁移中，旧 scoped CSS 尚未迁完）。
 *
 * 约定：
 * - 颜色 / 圆角 / 字号只映射 styles.css 里已有的 CSS 变量，主题切换仍由
 *   html[data-theme] / html[data-accent] 完成；工具类里不写 dark: 变体。
 * - 间距沿用 UnoCSS 默认的 4px 单位（1 = 4px），现有取值收敛到 2px 栅格；
 *   发丝线、四宫格缝隙这类才用 1px（gap-px）。
 * - 只在某个组合真的跨组件复用时才进 shortcuts；避免提前抽象。
 */
export default defineConfig({
  presets: [presetWind3()],
  theme: {
    colors: {
      // 底层窗色。叫 shell 而不是 base：base 已经是字号档位，
      // 同名会让 text-base 被解析成颜色，把正文染成窗底色。
      shell: "var(--base)",
      // 第二层内容面板（对应旧变量 --bg，避免和 bg 工具类混淆）
      panel: "var(--bg)",
      surface: "var(--surface)",
      ink: "var(--text)",
      muted: "var(--muted)",
      faint: "var(--faint)",
      accent: "var(--accent)",
      danger: "var(--danger)",
      line: "var(--line-strong)",
      // 封面 / 强调色底 / 深色浮层上的前景与压暗层
      "on-media": "var(--on-media)",
      scrim: "var(--scrim)",
      "scrim-strong": "var(--scrim-strong)",
      veil: "var(--veil)",
      "row-active": "var(--row-active)",
      "scroll-thumb": "var(--scroll-thumb)",
      "scroll-thumb-hover": "var(--scroll-thumb-hover)",
    },
    borderRadius: {
      xs: "var(--r-xs)",
      sm: "var(--r-sm)",
      md: "var(--r-md)",
      lg: "var(--r-lg)",
      xl: "var(--r-xl)",
      pill: "var(--r-pill)",
    },
    // 字号带 inherit 行高：旧 CSS 靠 body 的 1.5 继承，这里保持一致；
    // 需要别的行高时在元素上用 leading-* 显式写。
    fontSize: {
      "2xs": ["var(--fs-2xs)", "inherit"],
      xs: ["var(--fs-xs)", "inherit"],
      sm: ["var(--fs-sm)", "inherit"],
      base: ["var(--fs-base)", "inherit"],
      lg: ["var(--fs-lg)", "inherit"],
      xl: ["var(--fs-xl)", "inherit"],
      "2xl": ["var(--fs-2xl)", "inherit"],
      "3xl": ["var(--fs-3xl)", "inherit"],
      hero: ["var(--fs-hero)", "inherit"],
    },
    boxShadow: {
      stage: "var(--stage-shadow)",
      pop: "var(--pop-shadow)",
    },
  },
  shortcuts: {
    // 全站公共类：类名与旧 styles.css 一致，迁完即删旧声明。
    ellipsis: "overflow-hidden text-ellipsis whitespace-nowrap",
    page: "h-full overflow-y-auto px-6 pt-5",
    "sa-page": "h-full",
    "sa-grow": "flex-1 min-h-0",
    "btn-primary":
      "inline-flex items-center gap-1.5 flex-none text-sm text-panel bg-ink rounded-md px-3.5 py-1.5 transition-opacity enabled:hover:opacity-85 disabled:opacity-40 disabled:cursor-not-allowed",
    "btn-ghost":
      "inline-flex items-center gap-1 flex-none text-sm text-muted bg-surface rounded-sm px-3 py-1.5 transition-colors enabled:hover:text-ink disabled:opacity-40 disabled:cursor-not-allowed",

    // 列表 / 队列行里的公共构件（TrackList、QueuePane、ListFooter）。
    // group / group-cover 这种标记类必须留在模板上，shortcut 里不会写进 DOM。
    "track-row": "flex w-full items-center gap-3 rounded-md",
    "track-cover-btn": "relative flex-none overflow-hidden rounded-sm p-0",
    "track-cover":
      "block h-full w-full rounded-sm object-cover transition-transform duration-150 group-hover/cover:scale-[1.09]",
    "track-cover-placeholder":
      "flex h-full w-full items-center justify-center rounded-sm bg-surface text-faint transition-transform duration-150 group-hover/cover:scale-[1.09]",
    "track-meta": "flex min-w-0 flex-1 flex-col",
    "track-del":
      "flex h-[18px] w-[18px] flex-none items-center justify-center rounded-sm text-faint opacity-0 group-hover:opacity-100 hover:bg-panel hover:text-danger",
    "eq-bar":
      "block w-0.5 origin-bottom rounded-[1px] animate-[eq-bounce_0.9s_ease-in-out_infinite_alternate]",

    // 播放栏 / 迷你条的控制按钮：亮色和深色两套，只共享尺寸/交互，不共享配色。
    "player-icon-btn":
      "flex h-7 w-7 flex-none items-center justify-center rounded-sm enabled:hover:bg-surface enabled:hover:text-ink disabled:opacity-30",
    "mini-icon-btn":
      "flex h-7 w-7 flex-none items-center justify-center rounded-md transition-colors enabled:hover:bg-[rgba(255,255,255,.12)] enabled:hover:text-on-media disabled:opacity-30",
    "mini-icon-btn-narrow":
      "flex h-6 w-6 flex-none items-center justify-center rounded-sm text-[rgba(255,255,255,.5)] transition-colors hover:bg-[rgba(255,255,255,.12)] hover:text-on-media",
  },
});
