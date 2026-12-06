<script setup lang="ts">
import { computed } from "vue";

/**
 * 全站统一的滑块（range）。
 *
 * 不用原生 range 的外观：WKWebView 不会把 input 的背景铺成轨道，
 * Chrome 会，两个浏览器画出来不一样。这里把原生 input 留作交互层——
 * 拖动、点轨道定位、键盘、无障碍全是浏览器自带的——轨道、已填充段和 thumb
 * 都是自己的 div，跨浏览器一致。
 *
 * 两档尺寸：sm 用于播放栏 / 歌词页的音量，md 用于设置页。
 */
const props = withDefaults(
  defineProps<{
    modelValue: number;
    min?: number;
    max?: number;
    step?: number;
    disabled?: boolean;
    ariaLabel?: string;
    size?: "sm" | "md";
    /** 宽度；默认撑满父级，窄槽（音量）直接给像素值 */
    width?: string;
  }>(),
  { min: 0, max: 100, step: 1, disabled: false, size: "md", width: "100%" },
);

const emit = defineEmits<{ "update:modelValue": [value: number] }>();

/** 0–1，thumb 和已填充段都按它定位；超出区间时夹住，不画到轨道外面。 */
const ratio = computed(() => {
  const span = props.max - props.min;
  if (!Number.isFinite(span) || span <= 0) return 0;
  return Math.min(Math.max((props.modelValue - props.min) / span, 0), 1);
});

function onInput(event: Event) {
  const value = Number((event.target as HTMLInputElement).value);
  if (Number.isFinite(value)) emit("update:modelValue", value);
}
</script>

<template>
  <span
    class="range"
    :class="[`range-${size}`, { 'is-disabled': disabled }]"
    :style="{ width, '--range-ratio': String(ratio) }"
  >
    <input
      class="range-input"
      type="range"
      :min="min"
      :max="max"
      :step="step"
      :value="modelValue"
      :disabled="disabled"
      :aria-label="ariaLabel"
      @input="onInput"
    />
    <span class="range-track" aria-hidden="true">
      <span class="range-fill" />
    </span>
    <span class="range-thumb" aria-hidden="true" />
  </span>
</template>

<style scoped>
.range {
  position: relative;
  display: block;
  flex: none;
}

.range-sm {
  height: 16px;
  --range-thumb: 9px;
  --range-track: 3px;
}

.range-md {
  height: 20px;
  --range-thumb: 11px;
  --range-track: 11px;
}

/* 原生 input 只负责交互：透明、铺满、盖在最上面。 */
.range-input {
  position: absolute;
  inset: 0;
  z-index: 1;
  width: 100%;
  height: 100%;
  margin: 0;
  cursor: pointer;
  opacity: 0;
}

/* 轨道两端各让出半个 thumb，滑块走到头也不会溢出容器。 */
.range-track {
  position: absolute;
  top: 50%;
  right: calc(var(--range-thumb) / 2);
  left: calc(var(--range-thumb) / 2);
  height: var(--range-track);
  overflow: hidden;
  border-radius: 999px;
  background: var(--line-strong);
  transform: translateY(-50%);
}

.range-fill {
  display: block;
  width: calc(var(--range-ratio) * 100%);
  height: 100%;
  background: var(--accent);
}

.range-thumb {
  position: absolute;
  top: 50%;
  left: calc(var(--range-thumb) / 2 + (100% - var(--range-thumb)) * var(--range-ratio));
  width: var(--range-thumb);
  height: var(--range-thumb);
  border-radius: 50%;
  background: var(--text);
  transform: translate(-50%, -50%);
}

/* 键盘焦点画在 thumb 上：input 本身是透明的，原生 outline 看不见。 */
.range-input:focus-visible ~ .range-thumb {
  outline: 2px solid var(--accent);
  outline-offset: 2px;
}

.range.is-disabled {
  opacity: 0.4;
}

.range.is-disabled .range-input {
  cursor: default;
}
</style>
