/**
 * 首屏请求的跨实例去重。
 *
 * 点一次详情页若挂起了多个实例，它们各自的 onMounted 会同时要首屏。
 * 这里按 key 共享同一个在途 Promise：上游只打一次，各实例拿到同一份结果。
 * 解析后保留一段短窗口，挡住同一批挂载里稍晚到的那个；失败不缓存，允许重试。
 */
type Entry = { promise: Promise<unknown>; settledAt: number | null };

const REUSE_MS = 800;
const cache = new Map<string, Entry>();

export function sharedFirstPage<T>(key: string, fetch: () => Promise<T>): Promise<T> {
  const now = Date.now();
  const hit = cache.get(key);
  if (hit) {
    if (hit.settledAt === null || now - hit.settledAt < REUSE_MS) return hit.promise as Promise<T>;
  }
  const promise = fetch();
  const entry: Entry = { promise, settledAt: null };
  cache.set(key, entry);
  promise.then(
    () => {
      entry.settledAt = Date.now();
    },
    () => {
      if (cache.get(key) === entry) cache.delete(key);
    },
  );
  return promise;
}
