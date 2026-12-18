# 听屿 Tingyu

极简桌面音乐播放器（非官方）。Tauri v2 + Vue 3，Windows / macOS。

> **免责声明**：本项目为非官方、实验性开源项目，与任何音乐服务提供方及其关联公司**无隶属、合作或代理关系**，未获官方授权、认可或技术支持。客户端仅播放使用者**本人账号已有权益**允许的音频流，不提供音频下载、离线保存、解密或转码功能，**不绕过任何付费、会员、地域或版权限制**。完整说明见 [docs/DISCLAIMER.md](docs/DISCLAIMER.md)。

名字取「一座只放你自己音乐的小岛」——不聚合、不推荐、不社交，只读你自己的账号和音乐库。

**本项目不发布带有 OAuth 应用标识的安装包，也不建议任何人发布。** 请从源码自行构建、自行使用，理由见[免责声明第 5 节](docs/DISCLAIMER.md#5-登录身份与接口)。

## 技术选型

| 层 | 选型 | 说明 |
|---|---|---|
| 外壳 | Tauri v2 | Windows WebView2 / macOS WKWebView |
| 后端 | Rust | 协议、凭据、HTTP、音频解码全部在主进程侧 |
| 播放 | `rodio` + `stream-download` | 边下边解，音频不落盘 |
| 前端 | Vue 3 + TS + Vite + UnoCSS | 无 UI 框架；UnoCSS 工具类为主，行为/伪元素保留少量 CSS |
| 路由 | vue-router 4 | hash 模式，页面参数写在 URL 上（`/playlist/:kind/:id`） |
| 凭据 | `keyring` crate | Windows 凭据管理器 / macOS Keychain |
| HTTP | `reqwest` + rustls | 不依赖系统 OpenSSL |

## 目录

```
src-tauri/src/
  main.rs        入口、插件注册、托盘、47 个命令注册
  auth.rs        PKCE、state 校验、Digest 头、回调判定
  api.rs         上游接口（账号 2 个、业务 14 个、资源下载 2 个）
  cover.rs       封面主色提取（Rust 取色 + URL 缓存）
  desktop_lyrics.rs 独立置顶歌词窗：按需创建、位置持久化、锁定 / 鼠标穿透、外观设置（6 个命令）
  parse.rs       响应归一化（contentExInfo 二次解析规则同参考实现）
  lyrics.rs      LRC 解析 + 歌词资源提取
  login.rs       内置登录窗口 + hms:// 回调拦截
  store.rs       keyring 会话 + 启动静默探测 + 会话提示文件
  state.rs       state.json + 歌词缓存
  commands.rs    业务命令 26 个（账号 / 收藏 / 列表 / 搜索 / 歌词 / 封面 / 状态）+ AppState
  player.rs      主播放引擎：rodio 出声 + 播放时钟事件（10 个命令）
  prefetch.rs    播放预解码缓冲：独立解码线程 + 8 秒 PCM 队列，高负载下保护声卡回调不欠载
  audio_log.rs   音频诊断日志：异步写盘、欠载 / 取块间隔事件、2MB 轮转，供偶发卡顿回溯
  media.rs       系统媒体控制：macOS Now Playing + 6 个 RemoteCommand；Windows 任务栏标题（当前曲）与播放 / 暂停叠加角标
  pointer.rs     未聚焦时的指针位置补丁：迷你条 / 歌词页的 hover（macOS / Windows 都需要）
src/
  main.ts        入口分流：主窗口挂路由 / 播放器，歌词窗只挂歌词视图
  router.ts      路由表：/login + /unlock + MainLayout 下的 9 个页面（详情页参数从 URL 取）
  App.vue        根：启动加载页 + 路由出口 + 全局提示
  layouts/       MainLayout：已登录外壳（侧栏 + 标题栏 + 路由出口 + 播放栏 + 歌词层）
  views/         页面：登录门 / 钥匙串授权门与各业务页
  components/    外壳零件与列表组件
  stores/        模块级单例（全局状态）：播放器 / 会话 / 收藏 / 歌单 / 推荐 / 搜索 / 主题 / 提示 / 快捷键
                 player/ 下再按 state / playback / queue / lyrics / listening 分开
  composables/   纯逻辑与接线：快捷键与托盘、窗口控制与失焦 hover、进度拖动、点外收起、
                 列表播放、封面取色、历史导航、首屏去重
  api.ts         invoke 封装与类型
  lyricsDoc.ts   歌词译文归一化（`^` 分隔 / 同时间戳合并 → `text` + `translation`）
  lyricsStyle.ts 桌面歌词字体 / 颜色 / 透明度换算（设置页预览与歌词窗共用）
  styles.css     设计变量（明暗两套）+ 全局基础样式与行为动画
```

`uno.config.ts`（仓库根）是样式入口：设计 token 映射 + 公共 shortcuts；`vite.config.ts` 同时挂 Vue 与 UnoCSS 插件。

## 样式约定

- 颜色、圆角、字号只在 `styles.css` 的 `:root` 里定义，`uno.config.ts` 映射这些 CSS 变量；暗色和 5 种强调色由 `html[data-theme]` / `html[data-accent]` 切换，组件里不写 `dark:`。
- 间距走 2px 栅格（UnoCSS 1 单位 = 4px）；1px 只留给发丝线和四宫格缝隙。
- 组件优先用工具类；跨组件重复的组合抽在 `uno.config.ts` 的 shortcuts（`page`、`btn-primary`、`track-row`、`eq-bar` 等）。
- 只有这几类留在 scoped CSS：伪元素（滚动条、range thumb）、keyframes、Vue `<Transition>` 类、`@container` 查询，以及依赖 CSS 变量过渡或 `.pointer-inside` 的状态切换。
- 颜色 token 叫 `shell` 而不是 `base`：`base` 已经是字号档位，同名会让 `text-base` 被解析成颜色。

## 运行

```sh
pnpm install
pnpm tauri dev            # 开发（vite + tauri，前端热更新）
pnpm tauri build          # 打包（release + 安装包）
pnpm tauri build --no-bundle   # 只出 exe，不打安装包（快）
pnpm typecheck            # vue-tsc
pnpm test                 # Rust 单测
pnpm icons                # 由 icons/app-icon.svg 重新生成应用 / 托盘图标
```

图标只有一个源文件 `src-tauri/icons/app-icon.svg`：`pnpm icons` 生成桌面端整套图标，并把 32px 那张复制成托盘用的 `tray.png`，任务栏和托盘永远同一张图。
播放 / 暂停的任务栏叠加角标另有 `src-tauri/icons/taskbar-play.svg` / `taskbar-pause.svg`，`pnpm icons` 会把它们各出成 32px 的 `taskbar-play.png` / `taskbar-pause.png`，供 Windows 任务栏角标（`SetOverlayIcon`）内嵌使用。
`app-icon.svg` 的 viewBox 紧贴图形边缘，不留透明边距（任务栏 / 托盘图标只有 16–32px，留白会显得小一号）。Windows 会缓存 exe 图标：换图标后要重新构建、替换正在运行的 exe 并重启应用；如果资源管理器还显示旧图，清掉 `%LOCALAPPDATA%\Microsoft\Windows\Explorer\iconcache_*.db` 再重启资源管理器。`build.rs` 已声明跟踪 `icons/icon.ico`，只改图标也能触发重新嵌入。

需要 Rust 工具链 + Windows 上装 WebView2 运行时。产物在 `src-tauri/target/release/`（裸 exe）与 `src-tauri/target/release/bundle/`（nsis / msi）。

## 打包

实测产物（Windows x64，LTO + strip）：

| 产物 | 路径 | 体积 |
|---|---|---|
| 裸 exe | `src-tauri/target/release/tingyu.exe` | 6.6 MiB |
| MSI | `src-tauri/target/release/bundle/msi/听屿_<版本>_x64_zh-CN.msi` | 3.1 MiB |
| NSIS | `src-tauri/target/release/bundle/nsis/听屿_<版本>_x64-setup.exe` | 2.4 MiB |

体积取自 2026-12-02 的 0.2.1 构建（0.1.0 时为 6.5 / 3.1 / 2.4 MiB，两次基本持平；0.2.2 之后没再打 Windows 安装包，重新打包后可能略有变化）。文件名里的版本号取自 `src-tauri/tauri.conf.json` 的 `version`，和 `package.json`、`Cargo.toml` 一起改。裸 exe 跟 crate 名走，所以叫 `tingyu.exe`；安装包用产品名「听屿」。

**中文产品名会让 MSI 打包失败**（`error LGHT0311: code page '1252'`）。WiX 默认用 `en-US.wxl`，代码页容纳不下中文。`tauri.conf.json` 里已经固定：

```json
"bundle": {
  "windows": {
    "wix": { "language": "zh-CN" },
    "nsis": { "languages": ["SimpChinese"], "displayLanguageSelector": false }
  }
}
```

改了产品名或加了新的非 ASCII 文案后，如果又报 LGHT0311，检查这段配置是否被覆盖。

产物**未签名**，Windows SmartScreen 会拦截，需自行核对哈希，不要为此关闭系统防护。

## 安全边界

1. 音乐 token / 账号 token 只在 Rust 侧，前端只拿到结构化结果和当次播放地址。
2. 登录页跑在独立 webview，无 IPC 权限；导航只放行该服务的账号域名，其余直接拦掉。
3. 音频、封面地址必须命中 CDN 白名单（`.dbankcdn.cn` / `.tingmall.com` / `.kuke.com`），CSP 也按同一份白名单收紧。
4. 不关闭 TLS 校验，不注册系统级 `hms://` 处理器。
5. 启动不直接读钥匙串：先显示界面，再用关闭系统交互的钥匙串探测判断「已授权 / 待授权 / 未登录」；只有用户点「授权并登录」后才允许系统授权框出现。

### 启动与会话恢复

1. 启动阶段只读播放器状态和 `session-hint.json`，不碰钥匙串，窗口与启动页先画出来。
2. 前端在首帧后调用 `auth_status`。Rust 在 macOS 上用 `SecKeychainSetUserInteractionAllowed(false)` 做静默探测：
   - 能读到会话 → 直接进主界面；
   - 条目存在但读不出 → 返回 `needsAuthorization`，路由停在 `/unlock`；
   - 没有条目 → 进 `/login`。
3. 授权页只负责展示与等待；用户点「授权并登录」后调用 `restore_session`，这次才允许系统钥匙串授权框出现。取消后可重试，也可「改用扫码登录」。
4. 扫码登录拿到的会话直接用于本次登录，不读钥匙串；保存时 macOS 用 `SecItemUpdate` 直接改数据，不先 find 旧条目，所以扫码后不会再弹「保存授权」。
5. 探测结果写入 `session-hint.json`（只有有无会话、账号尾号、到期日，不含 token），用户明确退出 / 放弃后不再探测。
6. 未登录（登录页 / 授权页）关闭窗口直接退出，不留在托盘；登录后才按设置页的「关闭到托盘」决定是否隐藏。

## 当前进度

状态按本仓库 `main`（2026-12-06）的代码与真机走查记录；另一台机器上未推送的改动不计入本表。

| 能力 | 状态 |
|---|---|
| 登录（PKCE + 回调拦截 + 音乐会话） | **真机验证通过**；会话有效至 2026-12-13 |
| 启动授权（先出界面 → 静默探测 → 用户点击才弹钥匙串框） | **已实现**；macOS 真机验证：新构建启动停在授权页，无系统框先弹；点击授权后正常进入主界面 |
| 收藏列表 + 分页 / 收藏增删 | **真机验证通过**（本次复验 50 → 100 分页） |
| 播放器：队列、上/下一首、进度拖动、音量、四种播放模式 | **真机验证通过**（暂停/恢复、点击与拖动 seek、音量面板、模式循环、播完自动下一首） |
| 搜索 / 歌单详情 / 专辑 / 歌手 / 最近播放 | **真机验证通过**（本次逐页走查；搜索含歌曲 / 歌手两组候选） |
| 歌词：独立整页、逐行居中、点句跳转、翻译行 | **真机验证通过**（点句跳转生效；翻译行由 LRC 同时间戳的第二行合并，本次曲目无翻译） |
| 播放队列：右侧面板查看 / 跳转 / 移除 / 清空，右键「下一首播放」「加入队列」 | **真机验证通过**（面板与跳转本次复验；移除 / 清空按钮在，未点） |
| 音质切换（标准 / 无损） | 链路完整，可切换并重载当前曲；实际音质以服务端返回为准（无损需账号权限） |
| 快捷键：播放/暂停、上一首、下一首、增大/减小音量（每次 5%）；可改键位、可勾选全局 | 代码与注册链路完整，全局开关默认开；未逐键实按 |
| 托盘图标 + 关闭到托盘 + 托盘控制上一首/播放暂停/下一首 | **真机验证通过**（托盘菜单分「显示主窗口 / 显示迷你窗口」两个入口，各自切到对应形态再显示；关闭拦截此前实测） |
| 自绘标题栏（最小化/最大化/关闭 + 顶部全局搜索） | **真机验证通过**（搜索候选分层；窗口按钮在） |
| 任务栏标题 + 播放状态角标（Windows） | **真机验证通过**：主窗口标题取当前曲「歌名 - 歌手」，缺歌手省去破折号，停播 / 清空队列恢复「听屿」；播放 / 暂停状态改用应用图标右下角的叠加角标（绿底三角 / 琥珀底双竖条），标题不再带状态文字。 |
| 媒体键：macOS 控制中心（标题 / 歌手 / 专辑 / 封面 / 进度 / 播放暂停 / 上下一首） | **已实现**（Rust 全量接管 Now Playing + 6 个命令，封面后台预取）；Windows SMTC / Linux MPRIS 未实现 |
| 迷你播放器 | **真机验证通过**（300×64 胶囊：封面主色 + 模糊封面底；循环模式、收藏、退出、关闭常驻，鼠标移入时歌名 / 艺人原地换成播放 / 上一首 / 下一首；进度贴底可点可拖；Esc 或按钮退出并还原窗口；播放栏与托盘都能进入） |
| 桌面歌词（独立置顶歌词窗，可锁定 / 鼠标穿透） | **已实现并真机走查**（透明无边框置顶窗，当前句 / 下一句 / 翻译跟随播放；横向（单行 / 双行）/ 竖向（一竖 / 两竖）、字体、字号、字色、背景色 / 透明度可设；锁定后鼠标穿透；关闭后位置与尺寸恢复；播放栏、设置页入口实测，歌词页与托盘入口同链路） |

## 持久化

| 数据 | 位置 | 说明 |
|---|---|---|
| 音乐会话（token / snsUserID） | Windows 凭据管理器 / macOS Keychain（`keyring`） | 不含账号 AT/RT；启动时静默探测，用户点授权才允许系统弹框 |
| 会话提示（有无会话 / 账号尾号 / 到期日） | `%APPDATA%\com.hf.music.desktop\session-hint.json` | 不含 token；决定启动进主界面 / 授权页 / 登录页 |
| 队列 + 播放来源 + 音量 + 播放模式 + 音质 + 队列面板开合 + 关闭到托盘开关 | `%APPDATA%\com.hf.music.desktop\state.json` | 400ms 防抖写入，先写临时文件再改名；恢复后**不自动播放** |
| 歌词文本 | `%LOCALAPPDATA%\com.hf.music.desktop\lyrics\*.json` | 90 天过期，按曲目哈希命名；设置页可查看占用并清除 |
| 窗口尺寸 / 位置 | 插件 `tauri-plugin-window-state` | 退出时落盘，启动时恢复 |
| 桌面歌词窗位置 / 尺寸 | `%APPDATA%\com.hf.music.desktop\desktop-lyrics.json` | 逻辑坐标；关闭或退出时写入。启动不自动弹出，首次打开横向在底部居中、竖向在右侧居中 |
| 桌面歌词外观 | `%APPDATA%\com.hf.music.desktop\desktop-lyrics-settings.json` | 展示方向 / 展示模式 / 字体族 / 字号 / 字体色 / 背景色 / 背景不透明度 / 翻译；设置页改动 160ms 防抖写入并广播给歌词窗 |
| 音频诊断日志 | `%LOCALAPPDATA%\com.hf.music.desktop\logs\audio.log`（旧一份为 `audio.old.log`） | 自动记录加载 / 暂停 / 恢复 / seek / 播完、缓冲欠载起止、取块间隔异常和每 10 秒的缓冲健康状态；每份 2MB 轮转。不含登录凭据、音频直链或歌词正文。设置 → 音频诊断可「标记卡顿」或打开日志目录 |

读取时统一做边界收敛：音量夹到 0–1、未知播放模式退回列表循环、越界 cursor 拉回、缺 id 或标题的曲目丢弃、队列截断到 500 首。这些行为由 `state.rs` 的 6 个单元测试覆盖（`pnpm test`）。

## 目录补充

```
src/
  components/    外壳：SideBar TitleBar PlayerBar QueuePane LyricsOverlay MiniPlayer
                 通用件：TrackList TrackCover FavoriteButton Range ListFooter CoverGrid DetailHeader Icon ToastHost
                 滚动：ScrollArea（原生条透明 + 自绘滑块，指针移进来才出现；触底发 load-more）
                 无边框窗口：WindowBar / WindowControls（登录页与主界面共用）
                 启动：BootScreen
  views/         Login / Unlock 与 9 个业务页：Discover Daily Favorites History Search
                 Settings Playlist Album Artist
                 DesktopLyricsWindow（独立歌词窗根组件，不走路由 / 登录外壳）
  stores/        模块级单例：usePlayer（对外门面，player/ 下拆 state / playback / queue /
                 lyrics / listening）useAuth（会话）useCache（页面失效）usePlaylists useDiscover
                 useSearch useLibrary useTheme useToast useShortcuts（键位表）
                 useMini（迷你窗口进出与启动还原）useDesktopLyrics（桌面歌词开关 / 锁定 / 样式）
  composables/   纯逻辑与接线：usePlaybackShortcuts（快捷键与托盘）useWindowControls（窗口控制 +
                 macOS 拖拽守卫）usePointerInside（失焦 hover 补丁接线）useSeekBar（进度条拖动）
                 useDismiss（点外面收起）useTauriEvent（事件订阅）useListPlayback（列表播放回调）
                 useCoverTint（封面主色）useHistoryNav（返回 / 前进）
                 useFirstPage / usePlaylistFirstPage（首屏请求去重）
  tauriWindow.ts 取当前窗口（浏览器预览下返回 null，调用方退化成无操作）
```

权限按窗口分开：`src-tauri/capabilities/default.json` 给主窗口（核心 IPC、窗口操作、全局快捷键），`desktop-lyrics.json` 只给歌词窗拖动 / 聚焦 / 关闭。

## 歌词来源

播放响应的歌单元数据在 `songInfo` 下，**歌词地址是 `songInfo.lyricAddress`**（实测 host 为 `lyric.tingmall.com`），顶层没有 `contentExInfo`。取歌词按以下顺序，任一命中即写缓存：

1. 播放响应（先标准音质，取不到再试无损）
2. 地址下载 → LRC 解析
3. 响应内嵌歌词（`contentExInfo.lyrics` / `songInfo.lyrics`，允许套一层 JSON）
4. 搜索兜底：用「歌名 + 艺人」搜一次，**只接受 contentID 完全一致**的那条，再从列表项里取歌词。不按歌名模糊匹配，避免贴错歌词。

双语歌词兼容两种写法：同一时间戳连续两行（第二行并成 `translation`），或同一行用 `^` 分隔原文与译文（进入前端时拆成 `text` + `translation`，已缓存的歌词同样生效）。桌面歌词的「显示翻译」只控制译文显示，关闭时保留原文。

## 桌面歌词

- 独立 `desktop-lyrics` 窗口：透明无边框、始终置顶、跨所有桌面空间可见；默认在主窗口所在屏幕底部居中（用 `work_area` 避开 Dock），之后记住拖动过的位置和尺寸。
- 窗口由 Rust 按需创建，关闭只是隐藏，不是销毁；当前曲目 / 播放状态来自 `player-track` / `player-tick`，重新显示时用 `player_snapshot` 追平，隐藏期间不请求歌词。
- 锁定后窗口忽略鼠标（点击穿透到下层应用）；关闭窗口时自动解除锁定，避免下次打开点不到。解锁入口在设置页、托盘菜单，或锁定前的歌词窗悬浮控制条。
- 设置页可改：展示方向（横向 / 竖向）、展示模式（横向下为单行 / 双行，竖向下为一竖 / 两竖）、字体（系统 / 宋体 / 楷体 / 圆体 / 等宽）、字号、字体颜色、背景颜色、背景透明度（100% = 全透明，0% = 实色）、显示翻译。宽卡片左侧是实时预览，改动自动保存。默认是横向双行、系统字体 22px、浅蓝字、深蓝背景、背景全透明、不显示翻译。
- 歌词只在窗口显示时按需加载，与整页歌词共用同一份 LRC 解析 / 磁盘缓存。双行模式有两个固定位置，两句同字号、同字重，文字只换字不挪位：当前句按奇偶落在左上 / 右下，当前句唱完后它所在的位置换成下下句，另一个位置保持不动（下一句本来就已经显示在那里）。切换不做动画。竖向模式会把窗口切成窄高条（默认 176×560，切换方向时用该方向的默认尺寸，可再手动拉伸）。一竖只留当前句一列、居中显示；两竖和横向双行共用同一套固定位置逻辑：左上角 / 右下角各放一句，当前句唱完后它所在角落直接换成下下句，另一个角落保持不动（下一句本来就已经显示在那里），文字不会从一个角挪到另一个角。超长句在竖排里自然折到左侧下一列。单行只留当前句。开启「显示翻译」时，当前句和下一句都带译文，下一句的译文更暗。
- 入口：播放栏右侧按钮、整页歌词右上角、设置页「桌面歌词」、托盘菜单「桌面歌词」。

## 已知约束

- `client_id=101444301` 是某音乐 App 官方客户端自身的 OAuth 身份，不属于本项目。它随时可能失效，且**把它随软件分发可能涉及服务条款违约与身份冒用**，故本项目不发布安装包。
- 音乐会话约 7 天到期。**不做 token 刷新**：过期就是过期，不静默续期、不拿旧会话硬撑；到期后按「重新扫码登录」处理。
- macOS 产物是 ad-hoc 签名，钥匙串按 cdhash 认应用。**每次重新构建后，第一次读取会话仍会要求一次钥匙串授权**（保存已经改成直接更新，不再触发）；选「始终允许」只对当前这次构建有效。要跨构建免授权，必须用稳定的开发者证书（或自签证书）签名。

## 许可

代码采用 **AGPL-3.0-only**，见 [LICENSE](LICENSE) 与 [NOTICE](NOTICE)。

许可证**仅覆盖本仓库代码**，不授予音乐内容、商标、服务接口的任何使用或再分发许可。

## 免责声明与使用边界

- **非官方**：与任何音乐服务提供方无隶属或合作关系，未获授权或背书；项目名与界面中出现的服务名称仅用于说明所兼容的服务，相关商标归各自权利人所有。
- **合法前提**：仅使用本人合法持有的账号，在适用法律、服务条款与实际权益允许的范围内、以个人学习研究为目的运行。
- **禁止用途**：绕过付费/会员/地域/版权与技术保护、下载解密转存受保护内容、抓取或滥用接口、代理他人凭据、搭建面向公众的音源解析或商业服务。
- **不构成授权**：「能登录」「能播放」「买了会员」都不等于获得使用第三方客户端、调用接口或分发软件的许可。
- **数据边界**：凭据只存操作系统凭据管理器；播放地址不落盘；无遥测与崩溃上报；歌词缓存仅含歌词文本与曲目标识。
- **风险自担**：项目按现状提供，不承诺持续可用；接口变更、账号风控、数据丢失等风险由使用者自行承担。

**以上不是法律意见，也不能免除法律责任。** 有意公开分发或商业化之前，请咨询律师并完成授权、商标与接口合规评估。[完整版](docs/DISCLAIMER.md)
