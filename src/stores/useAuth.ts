import { computed, shallowRef } from "vue";
import type { Router } from "vue-router";
import { api, errorText, type AuthStatus } from "../api";
import { useCache } from "./useCache";
import { closeDesktopLyrics } from "./useDesktopLyrics";
import { useDiscover } from "./useDiscover";
import { resetHistoryFloor } from "../composables/useHistoryNav";
import { useLibrary } from "./useLibrary";
import { usePlayer } from "./usePlayer";
import { usePlaylists } from "./usePlaylists";
import { useToast } from "./useToast";

/**
 * 登录会话（模块级单例）。
 *
 * 启动顺序刻意拆成四段，避免系统钥匙串授权框盖住还没绘制的窗口：
 * checking → anonymous（没登录）/ locked（有会话，等用户点授权）/ authenticated。
 *
 * 判断分两层：
 * 1. 启动探测：Rust 在关闭系统交互的情况下读一次钥匙串。能读就直接登录；
 *    读不了但条目存在就返回 locked；没有条目就是 anonymous。
 * 2. 用户点「授权并登录」：前端调用 restore_session，这次才允许系统授权框出现。
 */

export type AuthPhase = "checking" | "anonymous" | "locked" | "authenticated";

const ANONYMOUS: AuthStatus = {
  authenticated: false,
  hasSession: false,
  needsAuthorization: false,
};

const auth = shallowRef<AuthStatus | null>(null);
const phase = shallowRef<AuthPhase>("checking");
const loggingIn = shallowRef(false);
const loginError = shallowRef("");
const restoring = shallowRef(false);
const restoreError = shallowRef("");

const checking = computed(() => phase.value === "checking");
const isAuthenticated = computed(() => phase.value === "authenticated");
const hasSavedSession = computed(() => auth.value?.hasSession === true);
const needsAuthorization = computed(() => auth.value?.needsAuthorization === true);
const accountLabel = computed(() => auth.value?.accountLabel);
const expireTime = computed(() => auth.value?.musicExpireTime);

const cache = useCache();
const discover = useDiscover();
const library = useLibrary();
const player = usePlayer();
const playlists = usePlaylists();
const toast = useToast();

/**
 * 路由实例由 installAuth 注入。
 * 会话变化后要换页，而路由表又引用了主界面外壳（外壳用到本模块），
 * 直接 import 会成环，所以这里留一个注入点。
 */
let router: Router | null = null;

/** 启动只确认一次：App 启动和首屏导航守卫拿到的是同一个 Promise。 */
let loading: Promise<void> | null = null;

/**
 * 让出一帧再读状态。启动页先挂上去，启动探测和后续的授权框
 * 都不会再出现在空白窗口上。
 */
function nextFrame(): Promise<void> {
  return new Promise((resolve) => {
    let done = false;
    const finish = () => {
      if (done) return;
      done = true;
      resolve();
    };
    requestAnimationFrame(finish);
    // 窗口被隐藏 / 最小化时 requestAnimationFrame 可能不跑，兜底 80ms。
    window.setTimeout(finish, 80);
  });
}

function ensureLoaded(): Promise<void> {
  loading ??= bootstrap();
  return loading;
}

async function bootstrap(): Promise<void> {
  try {
    await nextFrame();
    const status = await api.authStatus();
    auth.value = status;

    if (status.authenticated) {
      // 钥匙串已授权：启动探测直接拿到会话，直接登录。
      phase.value = "authenticated";
    } else if (status.needsAuthorization) {
      // 有会话，但静默探测被系统拦下：停在应用内授权页，等用户点击。
      phase.value = "locked";
    } else {
      phase.value = "anonymous";
    }
  } catch (error) {
    toast.error(`无法读取登录状态：${errorText(error)}`);
    auth.value = ANONYMOUS;
    phase.value = "anonymous";
  } finally {
    if (phase.value === "checking") phase.value = "anonymous";
    discover.setAuthed(isAuthenticated.value);
  }
}

/**
 * 显式读钥匙串：只在用户点「授权并登录」时调用，这次允许系统弹授权框。
 * 启动路径走 authStatus 的静默探测，不会到这里。
 */
async function restoreInternal(): Promise<boolean> {
  if (restoring.value) return isAuthenticated.value;
  restoring.value = true;
  restoreError.value = "";
  try {
    const status = await api.restoreSession();
    auth.value = status;
    if (status.authenticated) {
      phase.value = "authenticated";
      discover.setAuthed(true);
      cache.invalidate();
      discover.reset();
      return true;
    }
    phase.value = status.hasSession ? "locked" : "anonymous";
    return false;
  } catch (error) {
    // 用户取消系统授权时保留 locked：授权页可以重试，也可以改用扫码登录。
    restoreError.value = errorText(error);
    phase.value = "locked";
    return false;
  } finally {
    restoring.value = false;
    discover.setAuthed(isAuthenticated.value);
  }
}

function restore(): Promise<boolean> {
  return restoreInternal();
}

/**
 * 退掉会话：覆盖层、播放引擎、页面缓存、今日推荐一起清。
 * 停播放不能省——曲终换下一首会拿着失效会话去要播放地址，登录页上就弹「播放失败」；
 * stopPlayback 自增 seq，在途的旧事件错误也一并丢弃。
 */
function clearSession(): void {
  auth.value = ANONYMOUS;
  phase.value = "anonymous";
  restoreError.value = "";
  player.closeLyrics();
  void closeDesktopLyrics();
  player.stopPlayback();
  discover.setAuthed(false);
  // 侧栏歌单也先清掉；cache 失效触发的重拉会因会话已空而失败，store 侧已忽略这类错误。
  playlists.reset();
  // 收藏覆盖是按曲目 ID 记的；不清理会串到下一个登录的账号。
  library.reset();
  cache.invalidate();
  discover.reset();
}

/** 会话切换后换页：replace 不压历史；基线抬到当前位置，返回按钮不跨会话回退。 */
async function go(name: "login" | "unlock" | "discover"): Promise<void> {
  if (!router) return; // 没接路由（例如只单测会话状态）时只改状态，不换页。
  await router.replace({ name });
  resetHistoryFloor();
}

async function login(): Promise<boolean> {
  if (loggingIn.value) return false;
  loggingIn.value = true;
  loginError.value = "";
  try {
    auth.value = await api.login();
    phase.value = "authenticated";
    discover.setAuthed(true);
    cache.invalidate();
    discover.reset();
  } catch (error) {
    loginError.value = errorText(error);
    return false;
  } finally {
    loggingIn.value = false;
  }
  // 授权拿到了再换页：导航失败不该被当成一次登录失败。
  await go("discover");
  return true;
}

async function logout(): Promise<void> {
  try {
    await api.logout();
  } catch (error) {
    toast.error(errorText(error));
  }
  clearSession();
  await go("login");
}

/** 重新登录：先清掉旧会话再走一遍扫码，避免残留的音乐 Token 继续被使用。 */
async function relogin(): Promise<void> {
  try {
    await api.logout();
  } catch {
    // 清不掉也要继续，否则用户会被卡在旧的失效会话里。
  }
  clearSession();
  await go("login");
  await login();
}

/** 授权页上的「改用扫码登录」：放弃本机保存的会话，不删钥匙串条目。 */
async function forgetSavedSession(): Promise<void> {
  if (restoring.value) return;
  try {
    await api.forgetSession();
  } catch (error) {
    toast.error(errorText(error));
    return;
  }
  clearSession();
  await go("login");
}

/**
 * 把会话规则接到路由上（main.ts 在首次导航前调用一次）：
 * 没会话进不了主界面，已登录也不该停在登录页 / 授权页。
 * 首屏导航会等启动检查落定，免得拿着旧地址先请求一轮接口再被踢回来。
 */
export function installAuth(instance: Router): void {
  router = instance;
  instance.beforeEach(async (to) => {
    // 首屏导航在这里等启动检查（含钥匙串静默探测）；App 也 await 同一个 Promise。
    await ensureLoaded();
    const authed = isAuthenticated.value;

    if (authed) {
      if (to.name === "login" || to.name === "unlock") return { name: "discover" };
      return true;
    }

    if (phase.value === "locked") {
      // 有会话、等授权：登录页和主界面都先去授权页。
      return to.name === "unlock" ? true : { name: "unlock" };
    }

    // anonymous
    if (to.name === "unlock") return { name: "login" };
    if (to.meta.requiresAuth) return { name: "login" };
    return true;
  });
}

export function useAuth() {
  return {
    phase,
    checking,
    hasSavedSession,
    needsAuthorization,
    isAuthenticated,
    accountLabel,
    expireTime,
    loggingIn,
    loginError,
    restoring,
    restoreError,
    ensureLoaded,
    restore,
    forgetSavedSession,
    login,
    logout,
    relogin,
  };
}
