import { computed, shallowRef } from "vue";
import type { Router } from "vue-router";
import { api, errorText, type AuthStatus } from "../api";
import { useCache } from "./useCache";
import { useDiscover } from "./useDiscover";
import { resetHistoryFloor } from "../composables/useHistoryNav";
import { usePlayer } from "./usePlayer";
import { useToast } from "./useToast";

/**
 * 登录会话（模块级单例）。
 *
 * 「有没有会话」是能不能进主界面的唯一依据，判断只留在这一个地方：
 * 路由守卫问它，登录门问它，侧栏和设置页要的账号信息也直接从这里取，
 * 不再由 App.vue 一路往下传 props。
 */
const auth = shallowRef<AuthStatus | null>(null);
/** 首屏还没确认会话：启动加载页据此显示，路由守卫也先别放行。 */
const checking = shallowRef(true);
const loggingIn = shallowRef(false);
const loginError = shallowRef("");

const isAuthenticated = computed(() => auth.value?.authenticated === true);
const accountLabel = computed(() => auth.value?.accountLabel);
const expireTime = computed(() => auth.value?.musicExpireTime);

const cache = useCache();
const discover = useDiscover();
const player = usePlayer();
const toast = useToast();

/**
 * 路由实例由 installAuth 注入。
 * 会话变化后要换页，而路由表又引用了主界面外壳（外壳用到本模块），
 * 直接 import 会成环，所以这里留一个注入点。
 */
let router: Router | null = null;

/** authStatus 只打一次：App 启动和首屏导航守卫拿到的是同一个 Promise。 */
let loading: Promise<void> | null = null;

function ensureLoaded(): Promise<void> {
  loading ??= refresh();
  return loading;
}

async function refresh(): Promise<void> {
  try {
    auth.value = await api.authStatus();
  } catch (error) {
    toast.error(`无法读取登录状态：${errorText(error)}`);
  } finally {
    // 未登录时拦住今日推荐：唤醒监听装上后仍会触发 ensure()。
    discover.setAuthed(isAuthenticated.value);
    checking.value = false;
  }
}

/**
 * 退掉会话：覆盖层、播放引擎、页面缓存、今日推荐一起清。
 * 停播放不能省——曲终换下一首会拿着失效会话去要播放地址，登录页上就弹「播放失败」；
 * stopPlayback 自增 seq，在途的旧事件错误也一并丢弃。
 */
function clearSession(): void {
  auth.value = { authenticated: false };
  player.closeLyrics();
  player.stopPlayback();
  discover.setAuthed(false);
  cache.invalidate();
  discover.reset();
}

/** 会话切换后换页：replace 不压历史；基线抬到当前位置，返回按钮不跨会话回退。 */
async function go(name: "login" | "discover"): Promise<void> {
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

/**
 * 把会话规则接到路由上（main.ts 在首次导航前调用一次）：
 * 没会话进不了主界面，已登录也不该停在登录页。
 * 首屏导航会等 authStatus 落定，免得拿着旧地址先请求一轮接口再被踢回来。
 */
export function installAuth(instance: Router): void {
  router = instance;
  instance.beforeEach(async (to) => {
    // 首屏导航在这里等会话落定，App 也 await 同一个 Promise（登录门显示「检查中」）。
    await ensureLoaded();
    const authed = isAuthenticated.value;
    // 两边都显式放行自己，避免「登录页跳发现页、发现页跳登录页」的死循环。
    if (authed && to.name === "login") return { name: "discover" };
    if (!authed && to.meta.requiresAuth) return { name: "login" };
    return true;
  });
}

export function useAuth() {
  return {
    checking,
    isAuthenticated,
    accountLabel,
    expireTime,
    loggingIn,
    loginError,
    ensureLoaded,
    login,
    logout,
    relogin,
  };
}
