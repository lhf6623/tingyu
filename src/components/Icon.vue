<script setup lang="ts">
import { computed } from "vue";

/**
 * 手写图标集（24 网格 / 2.0 描边 / 圆头圆角）。
 *
 * 统一规格：描边 2、端点与拐角全部 round，矩形用 2–2.5 的圆角。
 * 实心图形（播放、暂停、上下首）同时给同色描边，靠 linejoin:round 把尖角磨圆，
 * 视觉重量才和描边图标一致。
 */
const props = withDefaults(defineProps<{ name: string; size?: number }>(), { size: 18 });

const ROUND =
  'stroke="currentColor" stroke-width="2" stroke-linejoin="round" stroke-linecap="round"';

const PATHS: Record<string, string> = {
  play: `<path d="M9.6 6.8v10.4L18.2 12z" fill="currentColor" ${ROUND}/>`,
  pause:
    `<rect x="7.7" y="6.2" width="2.8" height="11.6" rx="1.4" fill="currentColor" ${ROUND}/>` +
    `<rect x="13.5" y="6.2" width="2.8" height="11.6" rx="1.4" fill="currentColor" ${ROUND}/>`,
  prev:
    `<path d="M18 6.9v10.2L10.6 12z" fill="currentColor" ${ROUND}/>` +
    `<rect x="5.4" y="6.2" width="2.2" height="11.6" rx="1.1" fill="currentColor" ${ROUND}/>`,
  next:
    `<path d="M6 6.9v10.2L13.4 12z" fill="currentColor" ${ROUND}/>` +
    `<rect x="16.4" y="6.2" width="2.2" height="11.6" rx="1.1" fill="currentColor" ${ROUND}/>`,
  heart:
    '<path d="M12 19.4l-1-1C6.6 14.8 4.3 12.6 4.3 10A3.9 3.9 0 0 1 8.2 6.1c1.5 0 2.9.8 3.8 2 1-1.2 2.4-2 3.9-2A3.9 3.9 0 0 1 19.7 10c0 2.6-2.3 4.8-6.7 8.4z"/>',
  "heart-filled":
    '<path d="M12 19.4l-1-1C6.6 14.8 4.3 12.6 4.3 10A3.9 3.9 0 0 1 8.2 6.1c1.5 0 2.9.8 3.8 2 1-1.2 2.4-2 3.9-2A3.9 3.9 0 0 1 19.7 10c0 2.6-2.3 4.8-6.7 8.4z" fill="currentColor"/>',
  search: '<circle cx="10.9" cy="10.9" r="6.1"/><path d="M15.4 15.4L19.8 19.8"/>',
  list: '<path d="M4.2 7h15.6M4.2 12h15.6M4.2 17h10"/>',
  "list-plus":
    '<path d="M4.2 7h13M4.2 12h13M4.2 17h8"/><path d="M18.6 12.6v6M15.6 15.6h6"/>',
  /* 侧栏收起 / 展开：左侧面板 + 指向栏内的箭头，比裸箭头更明确「点的是侧栏」。 */
  "sidebar-collapse":
    '<rect x="3.2" y="4.8" width="17.6" height="14.4" rx="2.4"/><path d="M9.6 4.8v14.4"/><path d="M17 9.2l-3.4 2.8 3.4 2.8"/>',
  "sidebar-expand":
    '<rect x="3.2" y="4.8" width="17.6" height="14.4" rx="2.4"/><path d="M9.6 4.8v14.4"/><path d="M13.6 9.2l3.4 2.8-3.4 2.8"/>',
  note: '<circle cx="7.2" cy="17.6" r="2.7"/><path d="M9.9 17.6V6.8L18.8 5v10"/><circle cx="16.1" cy="15" r="2.7"/>',
  back: '<path d="M14.4 5.8L8.2 12l6.2 6.2"/>',
  forward: '<path d="M9.6 5.8L15.8 12l-6.2 6.2"/>',
  /* 收起整页浮层用：和 back 同一套笔画，方向朝下，读作「向下收起」。 */
  down: '<path d="M5.8 9.4L12 15.6l6.2-6.2"/>',
  /* 循环用「两条对向箭头」而不是单环箭头：单环箭头在任何尺寸下都读成刷新。
   * 上下两条线各带一个箭头，方向相反，才是「列表循环」的语义。 */
  repeat:
    '<path d="M6.2 11.2V8.6a2.4 2.4 0 0 1 2.4-2.4h8.6"/>' +
    '<path d="M14.6 3.4l2.8 2.8-2.8 2.8"/>' +
    '<path d="M17.8 12.8v2.6a2.4 2.4 0 0 1-2.4 2.4H6.8"/>' +
    '<path d="M9.4 20.6l-2.8-2.8 2.8-2.8"/>',
  "repeat-one":
    '<path d="M6.2 11.2V8.6a2.4 2.4 0 0 1 2.4-2.4h8.6"/>' +
    '<path d="M14.6 3.4l2.8 2.8-2.8 2.8"/>' +
    '<path d="M17.8 12.8v2.6a2.4 2.4 0 0 1-2.4 2.4H6.8"/>' +
    '<path d="M9.4 20.6l-2.8-2.8 2.8-2.8"/>' +
    '<path d="M10.8 10.4l1.5-1v5"/>',
  shuffle:
    '<path d="M4.2 6.8h3.2l8.4 10.4h3.6"/><path d="M4.2 17.2h3.2l2.6-3.2"/><path d="M16.2 3.8l2.8 3-2.8 3"/><path d="M16.2 14.2l2.8 3-2.8 3"/>',
  order:
    '<path d="M4.2 7h9.6M4.2 12h9.6M4.2 17h6"/><path d="M18 5.4v13.2"/><path d="M15.2 15.8L18 18.6l2.8-2.8"/>',
  volume:
    '<path d="M4.9 9.6h3l4.4-3.6v12l-4.4-3.6H4.9z"/><path d="M15.6 9.8a3.3 3.3 0 0 1 0 4.4"/><path d="M18 7.6a6.4 6.4 0 0 1 0 8.8"/>',
  mute: '<path d="M4.9 9.6h3l4.4-3.6v12l-4.4-3.6H4.9z"/><path d="M15.4 10.2l4.2 4.2M19.6 10.2l-4.2 4.2"/>',
  close: '<path d="M6.6 6.6l10.8 10.8M17.4 6.6L6.6 17.4"/>',
  /* 钥匙串授权：圆环钥匙柄 + 斜杆，比锁更贴近「从系统钥匙串取会话」。 */
  key:
    '<circle cx="8.3" cy="15.7" r="3.3"/><path d="M10.7 13.3L19 5"/><path d="M16.2 7.8l2.1 2.1"/><path d="M13.9 10.1l2.1 2.1"/>',
  /* 窗口按钮在 18px 下用：图形撑到画布 2/3（原来只占一半，视觉上总是偏小），
   * 双层间距保持 3+ 网格，避免描边挤成一团。 */
  "win-min": '<path d="M4.8 12h14.4"/>',
  "win-max": '<rect x="4" y="4" width="16" height="16" rx="2.4"/>',
  "win-restore":
    '<path d="M4.8 16.2V7.2a2.4 2.4 0 0 1 2.4-2.4h9"/><rect x="8.6" y="8.6" width="10.8" height="10.8" rx="2.2"/>',
  /* 迷你窗口：外层窗口 + 右下角小窗（画中画），比收缩箭头更直接地说明「小窗播放」。
   * 胶囊里的「回到主窗口」继续用对角放大箭头。 */
  pip: '<rect x="3.2" y="5.2" width="17.6" height="13.6" rx="2.4"/><rect x="12.6" y="12.6" width="6.4" height="4.4" rx="1.2" fill="currentColor"/>',
  /* 歌词：三段线和「列表」分不出来，改成带两行文字的气泡。 */
  lyrics:
    '<path d="M4.6 7.6A2.4 2.4 0 0 1 7 5.2h10a2.4 2.4 0 0 1 2.4 2.4v6.2a2.4 2.4 0 0 1-2.4 2.4h-5.8l-3.4 2.8v-2.8H7a2.4 2.4 0 0 1-2.4-2.4z"/><path d="M8.6 9.4h6.8M8.6 12.4h4.4"/>',
  /* 桌面歌词：一块屏幕 + 两行字 + 底座。比复用「歌词气泡」更能和主界面的歌词页区分。 */
  "desktop-lyrics":
    '<rect x="3.2" y="4.8" width="17.6" height="12.4" rx="2.4"/><path d="M7.4 9.4h9.2M7.4 12.6h5.6"/><path d="M12 17.2v2.6M9 20.2h6"/>',
  /* 桌面歌词锁定：闭合挂锁；锁定后窗口忽略鼠标，只留一个状态提示。 */
  lock: '<rect x="5.4" y="10.6" width="13.2" height="9" rx="2.2"/><path d="M8.5 10.6V8.2a3.5 3.5 0 0 1 7 0v2.4"/>',
  unlock:
    '<rect x="5.4" y="10.6" width="13.2" height="9" rx="2.2"/><path d="M8.5 10.6V8.2a3.5 3.5 0 0 1 6.6-1.6"/>',
  folder:
    '<path d="M4.2 7.8A1.8 1.8 0 0 1 6 6h3.2l2 2.3h7A1.8 1.8 0 0 1 20 10.1v7.3a1.8 1.8 0 0 1-1.8 1.8H6a1.8 1.8 0 0 1-1.8-1.8z"/>',
  clock: '<circle cx="12" cy="12" r="8"/><path d="M12 7.6V12l3 1.8"/>',
  /* 歌手占位头像：头 + 肩弧，13px 下只留这两笔，再多就糊。 */
  person: '<circle cx="12" cy="9" r="3.5"/><path d="M5.6 19.4c0-3.2 2.9-5.4 6.4-5.4s6.4 2.2 6.4 5.4"/>',
  /* 设置用「滑块」而不是齿轮：齿轮在小尺寸下齿牙会粘连，滑块全是圆头。 */
  gear:
    '<path d="M3.8 8.4h5.6M14.4 8.4h5.8"/><circle cx="11.9" cy="8.4" r="2.3" fill="currentColor" stroke="none"/>' +
    '<path d="M3.8 15.6h8.2M17.6 15.6h2.6"/><circle cx="14.9" cy="15.6" r="2.3" fill="currentColor" stroke="none"/>',
  /* 发现用罗盘：描边菱形针 + 中心点，实心针会读成「禁止」。 */
  /* 发现用四角星：罗盘在小尺寸下会和「禁止」混淆，星形没有歧义。 */
  spark:
    '<path d="M12 4.4l1.9 5.7 5.7 1.9-5.7 1.9L12 19.6l-1.9-5.7L4.4 12l5.7-1.9z"/>',
  /* 刷新：单箭头圆弧，缺口留在右上，13px 下仍读得出方向。 */
  refresh:
    '<path d="M19.6 12a7.6 7.6 0 1 1-2.2-5.4"/><path d="M19.7 4.8v4.3h-4.3"/>',
};

const body = computed(() => PATHS[props.name] ?? "");
</script>

<template>
  <svg
    :width="size"
    :height="size"
    viewBox="0 0 24 24"
    fill="none"
    stroke="currentColor"
    stroke-width="2"
    stroke-linecap="round"
    stroke-linejoin="round"
    aria-hidden="true"
    v-html="body"
  />
</template>
