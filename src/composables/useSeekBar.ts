import { ref } from "vue";
import { usePlayer } from "../stores/usePlayer";

/**
 * 进度条拖动：按下即定位、拖动实时 seek、抬起停在最终位置。
 *
 * 播放栏、迷你条、歌词页三处的进度条尺寸和配色不同，交互是同一套；
 * `dragging` 交给模板在拖动时让手柄常显。
 *
 * @param options.enabled 没有当前曲时不允许起拖；播放栏自己兜住 seek 空曲的情况，不传。
 */
export function useSeekBar(options: { enabled?: () => boolean } = {}) {
  const player = usePlayer();
  const bar = ref<HTMLDivElement | null>(null);
  const dragging = ref(false);

  function ratioFromEvent(event: PointerEvent): number {
    const element = bar.value;
    if (!element) return 0;
    const rect = element.getBoundingClientRect();
    return Math.min(Math.max((event.clientX - rect.left) / rect.width, 0), 1);
  }

  function onPointerDown(event: PointerEvent) {
    // 右键 / 中键不参与拖动。以前三处各自漏判，这里统一挡掉。
    if (event.button !== 0) return;
    if (options.enabled && !options.enabled()) return;
    dragging.value = true;
    (event.target as HTMLElement).setPointerCapture?.(event.pointerId);
    player.seek(ratioFromEvent(event));
  }

  function onPointerMove(event: PointerEvent) {
    if (!dragging.value) return;
    player.seek(ratioFromEvent(event));
  }

  function onPointerUp(event: PointerEvent) {
    if (!dragging.value) return;
    dragging.value = false;
    player.seek(ratioFromEvent(event));
  }

  return { bar, dragging, onPointerDown, onPointerMove, onPointerUp };
}
