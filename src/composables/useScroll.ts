import { onActivated, onBeforeUnmount, onDeactivated, onMounted } from "vue";

/**
 * 当前激活页面的滚动容器句柄。
 *
 * 滚动条按路由 key 分给每个 ScrollPane 实例，所以「进新页从顶部开始 / 回退保留原位」
 * 由 KeepAlive 的 DOM 托管，不需要这里参与。这里只解决另一种情况：同一页内容刷新
 * （发现页「换一批」）时把当前显示的容器滚回顶部。用模块级单例是为了不让每个 view
 * 都去接收滚动容器的 ref 或 prop。
 */
let activePane: HTMLElement | null = null;

export function useScroll() {
  function bind(el: HTMLElement | null) {
    activePane = el;
  }

  function release(el: HTMLElement | null) {
    if (activePane === el) activePane = null;
  }

  /**
   * ScrollPane 专用：注册自己的 DOM。
   * KeepAlive 切回来时 DOM 没变，但句柄可能已被别的页抢走，所以 onActivated 要重新注册；
   * 同理 deactivated 时只释放自己，避免误清掉后来者的句柄。
   */
  function usePane(getEl: () => HTMLElement | null) {
    const attach = () => bind(getEl());
    const detach = () => release(getEl());
    onMounted(attach);
    onActivated(attach);
    onDeactivated(detach);
    onBeforeUnmount(detach);
  }

  /** 当前页面内容刷新后回顶。 */
  function toTop() {
    activePane?.scrollTo({ top: 0 });
  }

  return { toTop, usePane };
}
