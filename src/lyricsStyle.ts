import type { DesktopLyricsSettings, LyricFontFamily } from "./api";

/**
 * 桌面歌词的纯样式工具：设置页预览、歌词窗、以后可能的其他预览都走这一份。
 *
 * 字体族用系统自带字体栈，不引入任何字体文件；颜色只接受 #rrggbb，
 * 与服务端/Rust 侧校验保持同一套规则。
 */
export const DEFAULT_DESKTOP_LYRICS_SETTINGS: DesktopLyricsSettings = {
  orientation: "horizontal",
  mode: "double",
  fontFamily: "system",
  fontSize: 22,
  // 默认蓝字 + 蓝色背景；背景默认全透明，只留字。
  textColor: "#5aa9ff",
  backgroundColor: "#102a56",
  backgroundOpacity: 0,
  showTranslation: false,
};

export const LYRIC_FONT_OPTIONS: ReadonlyArray<{
  value: LyricFontFamily;
  label: string;
  stack: string;
}> = [
  {
    value: "system",
    label: "系统默认",
    stack:
      '-apple-system, BlinkMacSystemFont, "PingFang SC", "Hiragino Sans GB", "Microsoft YaHei", sans-serif',
  },
  {
    value: "serif",
    label: "宋体",
    stack: '"Songti SC", "STSong", "SimSun", "Noto Serif CJK SC", serif',
  },
  {
    value: "kai",
    label: "楷体",
    stack: '"Kaiti SC", "STKaiti", "KaiTi", "Noto Serif CJK SC", serif',
  },
  {
    value: "rounded",
    label: "圆体",
    stack: '"Yuanti SC", "YouYuan", "PingFang SC", "Microsoft YaHei", sans-serif',
  },
  {
    value: "mono",
    label: "等宽",
    stack: '"SF Mono", "Menlo", "Consolas", "PingFang SC", monospace',
  },
];

const FALLBACK_TEXT: [number, number, number] = [255, 255, 255];
const FALLBACK_BACKGROUND: [number, number, number] = [18, 18, 23];

function parseHex(value: string): [number, number, number] | null {
  const match = /^#([0-9a-f]{6})$/i.exec(value.trim());
  if (!match) return null;
  const parsed = Number.parseInt(match[1], 16);
  return [(parsed >> 16) & 0xff, (parsed >> 8) & 0xff, parsed & 0xff];
}

function clampAlpha(value: number): number {
  if (!Number.isFinite(value)) return 0;
  return Math.min(Math.max(value, 0), 1);
}

export function lyricFontStack(value: string): string {
  return LYRIC_FONT_OPTIONS.find((option) => option.value === value)?.stack ?? LYRIC_FONT_OPTIONS[0].stack;
}

/** 返回 CSS rgb()/rgba() 里可以直接拼接的 "r, g, b"。 */
export function hexToRgb(
  value: string,
  fallback: [number, number, number] = FALLBACK_TEXT,
): string {
  return (parseHex(value) ?? fallback).join(", ");
}

export function rgbaFromHex(
  value: string,
  alpha: number,
  fallback: [number, number, number] = FALLBACK_BACKGROUND,
): string {
  const [r, g, b] = parseHex(value) ?? fallback;
  return "rgba(" + r + ", " + g + ", " + b + ", " + clampAlpha(alpha) + ")";
}

export function lyricBackground(
  settings: Pick<DesktopLyricsSettings, "backgroundColor" | "backgroundOpacity">,
): string {
  return rgbaFromHex(settings.backgroundColor, settings.backgroundOpacity, FALLBACK_BACKGROUND);
}

/**
 * 歌词面板的「皮肤变量」：字体、字号、文字色、底色。
 *
 * 歌词窗和设置页预览共用这一份计算；底纹、描边、文字阴影由 styles.css 的
 * .lyrics-surface 消费这些变量。改配色规则只需要动这一处。
 */
export function lyricsSurfaceVars(
  settings: Pick<
    DesktopLyricsSettings,
    "fontFamily" | "fontSize" | "textColor" | "backgroundColor" | "backgroundOpacity"
  >,
): Record<string, string> {
  return {
    "--lyrics-font-family": lyricFontStack(settings.fontFamily),
    "--lyrics-font-size": `${settings.fontSize}px`,
    "--lyrics-text-rgb": hexToRgb(settings.textColor),
    "--lyrics-surface": lyricBackground(settings),
  };
}
