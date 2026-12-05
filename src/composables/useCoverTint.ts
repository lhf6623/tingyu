import { computed, ref, watch, type Ref } from "vue";
import { api } from "../api";

/**
 * 封面主色调 → 整页颜色房间。
 *
 * 取色在 Rust（src-tauri/src/cover.rs）。这里只做一件事：把主色压到能承载白字的深度。
 * 歌词页现在是「一整块颜色」而不是分栏色板，所以不再需要强调色/当前句颜色，
 * 整页统一成「封面主色 + 白色文字/白色控件」，颜色只出现在背景里。
 *
 * 亮黄、荧光绿直接铺满整页会让白字和白色按钮消失，因此以白字 5:1 对比度为下限，
 * 不够深就逐步压暗；纯灰阶封面则得到一块深灰。
 */
const cache = new Map<string, string | null>();

type Hsl = { h: number; s: number; l: number };

function clamp(value: number, min: number, max: number): number {
  return Math.min(Math.max(value, min), max);
}

export function hexToHsl(hex: string): Hsl | null {
  const match = /^#?([0-9a-f]{6})$/i.exec(hex.trim());
  if (!match) return null;
  const value = Number.parseInt(match[1], 16);
  const r = ((value >> 16) & 0xff) / 255;
  const g = ((value >> 8) & 0xff) / 255;
  const b = (value & 0xff) / 255;
  const max = Math.max(r, g, b);
  const min = Math.min(r, g, b);
  const l = (max + min) / 2;
  const delta = max - min;
  if (delta === 0) return { h: 0, s: 0, l };
  const denominator = 1 - Math.abs(2 * l - 1);
  const s = denominator === 0 ? 0 : delta / denominator;
  let h: number;
  if (max === r) h = ((g - b) / delta) % 6;
  else if (max === g) h = (b - r) / delta + 2;
  else h = (r - g) / delta + 4;
  h *= 60;
  if (h < 0) h += 360;
  return { h, s, l };
}

export function hslToHex({ h, s, l }: Hsl): string {
  const c = (1 - Math.abs(2 * l - 1)) * s;
  const x = c * (1 - Math.abs(((h / 60) % 2) - 1));
  const m = l - c / 2;
  let r = 0;
  let g = 0;
  let b = 0;
  if (h < 60) [r, g, b] = [c, x, 0];
  else if (h < 120) [r, g, b] = [x, c, 0];
  else if (h < 180) [r, g, b] = [0, c, x];
  else if (h < 240) [r, g, b] = [0, x, c];
  else if (h < 300) [r, g, b] = [x, 0, c];
  else [r, g, b] = [c, 0, x];
  const channel = (value: number) =>
    Math.round(clamp(value + m, 0, 1) * 255)
      .toString(16)
      .padStart(2, "0");
  return `#${channel(r)}${channel(g)}${channel(b)}`;
}

function relativeLuminance(hex: string): number {
  const value = Number.parseInt(hex.replace("#", ""), 16);
  const channels = [(value >> 16) & 0xff, (value >> 8) & 0xff, value & 0xff].map((raw) => {
    const channel = raw / 255;
    return channel <= 0.03928 ? channel / 12.92 : ((channel + 0.055) / 1.055) ** 2.4;
  });
  return channels[0] * 0.2126 + channels[1] * 0.7152 + channels[2] * 0.0722;
}

function contrastRatio(a: string, b: string): number {
  const first = relativeLuminance(a);
  const second = relativeLuminance(b);
  const high = Math.max(first, second);
  const low = Math.min(first, second);
  return (high + 0.05) / (low + 0.05);
}

/** 把颜色往深里挪，直到铺满整页时白字仍有 5:1 对比度。 */
function darkerUntilReadable(hex: string): string {
  const base = hexToHsl(hex);
  if (!base) return hex;
  let lightness = base.l;
  for (let step = 0; step <= 100; step += 1) {
    const candidate = hslToHex({ h: base.h, s: base.s, l: lightness });
    if (contrastRatio(candidate, "#ffffff") >= 5) return candidate;
    lightness -= 0.01;
    if (lightness < 0) break;
  }
  return hex;
}

/** 把一个封面主色推导成整页背景色。灰阶不会硬染色，只会得到一块深灰。 */
export function buildRoomColor(hex: string): string | null {
  const base = hexToHsl(hex);
  if (!base) return null;
  const chromatic = base.s >= 0.08;
  // 整页铺满时饱和度要收一点，否则大面积高饱和会晃眼；保留色相识别。
  const saturation = chromatic ? Math.min(Math.max(base.s, 0.34), 0.72) : base.s;
  const raw = hslToHex({ h: base.h, s: saturation, l: clamp(base.l, 0.25, 0.36) });
  return darkerUntilReadable(raw);
}

/**
 * 当前歌曲封面主色调。只有歌词层打开时才去取，没打开过的歌不会白白多一次下载。
 * 失败就退回 CSS 里的中性深底，不弹错。
 */
export function useCoverTint(url: Ref<string | undefined>, active: Ref<boolean>) {
  const color = ref<string | null>(null);
  let seq = 0;

  async function sync() {
    const cover = url.value;
    if (!active.value || !cover) return;
    const cached = cache.get(cover);
    if (cached !== undefined) {
      color.value = cached;
      return;
    }
    color.value = null;
    const request = ++seq;
    try {
      const result = await api.coverColor(cover);
      const hex = result?.hex ?? null;
      cache.set(cover, hex);
      if (request === seq) color.value = hex;
    } catch {
      cache.set(cover, null);
      if (request === seq) color.value = null;
    }
  }

  watch([url, active], () => void sync(), { immediate: true });

  const stage = computed(() => (color.value ? buildRoomColor(color.value) : null));

  return { color, stage };
}
