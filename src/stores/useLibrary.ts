import { ref } from "vue";
import { api, type Track } from "../api";

/**
 * 收藏状态以服务端返回的 `isFavorite` 为初始值，这里记录本次会话内已确认的改动。
 *
 * 只有 true 是可信的：歌单 / 专辑 / 歌手 / 历史接口不返回 `isFavorite`，
 * `Track.favorite` 的 false 只是解析兜底，不能据此说「未收藏」。`favoriteOf`
 * 返回 undefined 表示「还不知道」，按钮会先向服务端核对再切换。
 */
const overrides = ref(new Map<string, boolean>());
/** 收藏变更版本号：收藏页据此判断本地列表是否已过期。 */
const version = ref(0);
/** 已经问过服务端的状态，避免同一首歌反复请求。 */
const checking = new Set<string>();
/** 账号代次：退出登录后丢弃在途核对结果，别把上一账号的状态写进新会话。 */
let epoch = 0;

function favoriteOf(track: Track): boolean | undefined {
  const override = overrides.value.get(track.id);
  if (override !== undefined) return override;
  // false 可能是接口没带 isFavorite 的兜底值，只有 true 能直接相信。
  return track.favorite === true ? true : undefined;
}

function setFavorite(trackId: string, favorite: boolean) {
  overrides.value = new Map(overrides.value).set(trackId, favorite);
  version.value += 1;
}

/** 写入一次服务端核对结果；不碰版本号，这不是用户改动。 */
function hydrateFavorite(trackId: string, favorite: boolean) {
  if (overrides.value.has(trackId)) return;
  overrides.value = new Map(overrides.value).set(trackId, favorite);
}

/**
 * 补齐当前曲的收藏状态。播放栏 / 迷你条在切歌时调用：
 * 歌单等接口不带 isFavorite，恢复现场后不能拿 false 冒充「未收藏」。
 */
function ensureFavorite(track: Track): void {
  if (favoriteOf(track) !== undefined || checking.has(track.id)) return;
  checking.add(track.id);
  const current = epoch;
  void api
    .favoriteExist(track.id)
    .then((favorite) => {
      if (current === epoch) hydrateFavorite(track.id, favorite);
    })
    // 查询失败不落缓存，下次切回这首歌还能重试。
    .catch(() => {
      if (current === epoch) checking.delete(track.id);
    });
}

/** 退出登录时清掉上一账号的收藏覆盖，避免串到下一个账号。 */
function reset() {
  epoch += 1;
  overrides.value = new Map();
  checking.clear();
}

export function useLibrary() {
  return { favoriteOf, setFavorite, ensureFavorite, reset, version };
}
