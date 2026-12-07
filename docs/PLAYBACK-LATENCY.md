# 播放控制延迟 / 动作累积：根因分析与修复方案

> **状态：已按本方案实施，并通过真机验证（2026-12-06）。** 实际改动与实测数据见第 8 节。
> 记录时间：2026-11-30 晚。初稿基于静态分析；第 3 节的主因已被 `sample` 实测确认，
> 第 4 节的 A/B 改由「直接把网络 I/O 移出主线程」替代。
> 原分支 `refactor/rust-player` 已合入 main。

## 1. 现象

主播放链路切到 Rust（`8972288`）后，前端点「播放 / 上一首 / 下一首」有明显延迟；
操作不会立即执行，而是排队累积、逐个慢慢执行；多点几次之后完全失去控制。

## 2. 已确认的代码事实（非推测）

| 位置 | 事实 |
|---|---|
| `src-tauri/src/media.rs:289-303` | `artwork_from_url` 用 `NSImage initWithContentsOfURL:` **同步下载**封面；`:288` 的注释已写明「同步下载且跑在主线程」，调用无超时 |
| `src-tauri/src/media.rs:103-105` | 封面缓存 `ARTWORK_CACHE` 按 URL、主线程 `thread_local`。每切一首歌 = 新 URL = 缓存 miss = 再阻塞一次 |
| `src-tauri/src/media.rs:114-140` | `set_track / set_position / clear_info` 全部通过 `app.run_on_main_thread` 把 `set_info` 投递到主线程 |
| `src-tauri/src/player.rs:464-520` | 7 个控制命令 `player_pause / resume / seek / stop / set_volume / idle / queue_meta` 都是**同步 `pub fn`**；Tauri v2 同步 command 默认在主线程执行 |
| `src-tauri/src/player.rs:265`、`:367-369` | `player-ready` 与每 250ms 一次的 `emit_tick` 也要经主线程向 WebView 派发 |
| `src-tauri/src/player.rs:52-54` | `claim()` 是 `CURRENT_SEQ.store(seq)`，**不是单调的** `fetch_max` |
| `src-tauri/src/player.rs:487-492`、`:501-511` | `player_stop` / `player_idle` 是同步命令且无条件 `claim`；排队晚到时会把 `CURRENT_SEQ` 退回旧值 |
| `src/composables/usePlayer.ts:257-294` | `loadAndPlay` 每次点击都新建 `api.playback` + `api.playerLoad`；`:277` 的 seq 检查能丢掉过期**结果**，但丢不掉已发出的 `api.playback` 请求 |
| `src/composables/usePlayer.ts:266`、`:448-456` | 在途期间 `hasSource=false`，`toggle()` 会退化成**又一次** `loadAndPlay`（正反馈） |
| `src/components/PlayerBar.vue:138-144` | 三个按钮只在 `!current` 时禁用，`buffering` 期间可无限连点 |

> 表中的行号与 `src/composables/usePlayer.ts` 路径是 2026-11-30 分析当时的状态；12-06 已拆分到 `src/stores/player/`（见第 8 节），行号只对当日代码有效。

## 3. 推断的主因（待验证）

**macOS 主线程被封面同步下载占住 → 所有同步 command 与事件派发排进同一条串行队列。**

`8972288` 之前是 WKWebView 的 `<audio>` 出声，`nowPlayingInfo` 不进控制中心，`media.rs` 的封面路径不在主链路里；音源搬到 Rust 后，每次换歌都由音频线程触发 `media::set_track` → `run_on_main_thread(set_info)` → 主线程同步网络请求。队首不结束，后面的 `pause / resume / tick / ready` 只能排队，于是点击「延迟」且动作「累计」。用户继续点，队列继续增长，形成雪崩。

**「彻底控制不住」的可能第二因**：`claim` 用 `store` 而非 `fetch_max`，`player_idle`（同步、启动排队）或 `player_stop` 晚到时会把 `CURRENT_SEQ` 退回旧值，前端 `loadSeq` 与 Rust 永久错位 → `pause/resume/seek` 被 `is_current()` 全部丢弃、`tick` 被前端 `payload.seq !== loadSeq` 全部丢弃，双向失联。

## 4. 先证伪再改（避免又一轮错误推测）

1. 看终端两条日志的时间差：`[media] 封面开始加载：…`（`media.rs:293`）→ `[media] 封面加载成功`（`:312`）。若每次切歌都卡数秒且期间点击全部排队，第 3 节成立。
2. 最小 A/B：临时注释 `media.rs:266-271` 的 artwork 写入后跑一次。延迟立刻消失 → 坐实主线程阻塞是主因。
3. 若第 2 步无效，改抓主线程堆栈（`sample <pid>` / Instruments），确认队首任务是什么，再往下查。

## 5. 修复方案（分层，按优先级）

| 层 | 文件 | 改动 |
|---|---|---|
| **P0 止血** | `media.rs` | 主线程零网络 I/O。封面 bytes 由后台线程按 URL 预取进缓存（`reqwest` + `tauri::async_runtime::spawn`，带超时，按 URL / inflight 去重），`set_info` 只用内存 bytes 做 `NSData::with_bytes` → `NSImage initWithData:`，纯本地解码；未命中就本次先不写 artwork 并清掉旧封面，绝不等待。下载完成后回到主线程补写一次 `set_info`（需校验 `LAST.cover_url` 仍是同一首） |
| **P1 解排队** | `player.rs` | 7 个同步 command 改 `async fn`（Tauri 走 tokio，不再占主线程）；暂停时停发周期 `tick`（状态切换时各分支已 `emit_tick` 一次） |
| **P2 防雪崩** | `usePlayer.ts`（现 `stores/player/`） | `buffering` 期间 `toggle()` 不再退化成 `loadAndPlay`，改为记录「待暂停」意图，在 `player-ready` 里补发一次 `playerPause`；连点合并（leading + trailing 合并，**不要**用纯 debounce，否则单击切歌会多出固定延迟）。`PlayerBar.vue` 可不加 `disabled`，合并放在 store 层 |
| **P3 修序号** | `player.rs` | `claim` 改 `CURRENT_SEQ.fetch_max(seq, Ordering::SeqCst)`，`idle / stop` 不再回退序号 |

`src/api.ts` 不用动。P0 涉及 objc2 与跨线程对象所有权，改动最大、风险最高，建议单独一个 commit 并单独真机验证。

## 6. 验收清单（改完后）

- 控制中心 7 项（封面、歌名、歌手、专辑、上下一首、播放暂停、进度拖动）仍正常
- 连续快速点 5 次「下一首」：只切到最后一首，无排队补执行、无重复出声
- 切歌后立即点暂停：生效，不静默丢失
- 冷启动 → 立刻点播放：`CURRENT_SEQ` 不回退，UI 与音源一致
- 终端不再出现「封面开始加载 → 加载成功」跨秒级的间隔
- `cargo check` / `cargo test` / `vue-tsc` / `pnpm build` 全绿

## 7. 明日实施顺序

1. 跑第 4 节的 A/B，确认主因（**不要跳过**）
2. P0 单独提交 → 真机实测控制中心封面是否仍显示
3. P1 + P3 一起提交 → 连点 / 冷启动验收
4. P2 视 P0/P1 效果再决定是否需要（很可能修完前两层后已无雪崩）

## 8. 实施与验证（2026-12-06）

实施时把第 4 节的有损 A/B 换成了等价且更接近最终形态的做法：**直接把封面网络 I/O 移出主线程**，
改完用 `sample` 观察主线程是否还在网络里，而不是先注释代码再恢复。

### 改了什么

| 层 | 文件 | 改动 |
|---|---|---|
| P0 | `media.rs` | `artwork_from_url` 只查主线程缓存；未命中就 `tauri::async_runtime::spawn` 后台用 `reqwest`（5s 超时、按 URL 去重、白名单校验）拉字节，回到主线程 `NSData` → `NSImage initWithData:` 解码。主线程不再有任何网络调用；未命中时先显式删掉 artwork 键，避免继续显示上一首封面。下载完成后校验 `LAST.cover_url` 仍是同一首再补写一次 |
| P1 | `player.rs` | `player_pause / resume / seek / stop / set_volume / idle / queue_meta` 全部改 `async fn`；暂停时停发 250ms 周期 tick（状态切换处仍各发一次） |
| P3 | `player.rs` | `claim` 改 `CURRENT_SEQ.fetch_max`，晚到的 `stop / idle` 不再把序号退回旧值 |
| 新增 | `player.rs` + `api.ts` | `player_interrupt`：点歌瞬间让旧曲暂停并锚住 Now Playing 进度，解码器就绪前的几百毫秒不再「界面已换歌、耳朵还是上一首」；不 drop Sink，`Load` 到达时再整体替换 |
| P2 | `stores/player/playback.ts` | 取流串行化：在途时新的点击只更新 `pendingIndex`，只加载最终那一首；点击时立刻推进 `cursor`，连点 5 次仍然前进 5 首；`buffering` 期间 `toggle()` 直接返回，不再退化成又一次 load；进度条 seek 限流到 100ms 一次、尾部补发 |
| UI | `styles.css` + 所有播放入口 | 取流期间播放键显示三根跳动的音条（`.play-loading`）：播放栏、歌词页、列表行、队列行、歌单 / 歌手卡片、侧栏歌单封面、「播放全部」按钮全部接入。它们**共用同一份状态**：`state.buffering`（全局是否在取流）+ `isLoadingTrack(id)` / `isLoadingSource(source)` 判断「是不是我」。title 统一改为「正在加载…」，这一态既不是播放也不是暂停，点击不会触发新的加载 |

### 结构（2026-12-06 拆分）

对外 `usePlayer()` 的返回面完全不变，内部按职责拆到 `src/stores/player/`：

- `state.ts`：state / current / progress / 持久化 / 取流态查询
- `playback.ts`：seq、串行取流、toggle / seek / stop、与 Rust 的控制通道
- `queue.ts`：队列增删与上/下一首、播放模式、音量/音质、队列面板等偏好
- `lyrics.ts` / `listening.ts`：歌词、收听累计与上报

其余全局单例（auth / toast / theme / library / playlists / discover / search / shortcuts / cache）统一进
`src/stores/`；`src/composables/` 只留纯逻辑与接线（快捷键、窗口、滚动、首屏去重、封面取色、历史导航）。

### 实测数据（macOS，debug 构建，真机）

- **主线程**：连续点 5 次「下一首」期间 `sample` 12s，主线程 2002 个样本里 1985 个在
  `mach_msg`（空闲），**0 个**在 `initWithContentsOfURL` / CFNetwork / socket；
  唯一一次 `NSImage` 是 `initWithData:` 本地解码，耗时 1 个采样点（间隔 4ms）。
- **封面链路仍工作**：同一次采样里能抓到 `prefetch_artwork` → hyper/rustls 后台下载 →
  主线程 `artwork_from_bytes` → `set_info` 的完整调用链。
- **连点**：`cursor 17 → 22`（5 次点击前进 5 首），最终稳定在最后一首并在 3 秒内出声；
  中间那些歌没有被逐个「补播」。
- **起播**：暂停 → 播放，260ms 时截图能看到播放键转圈，约 0.9s 后 `player-ready`，进度从 0:00 开始走。
- **加载态**：播放栏、歌词页、今日推荐 hero、列表行、「播放全部」、侧栏歌单封面在取流时都显示音条；
  同一时刻只有命中「当前曲目 / 当前来源」的那个按钮亮，其余保持原样。
- **序号起点改用时间戳**：Rust 的 `CURRENT_SEQ` 用 `fetch_max` 只增不减，而前端可能被
  「重新加载界面」或 HMR 整页重启。若新实例的 `loadSeq` 从 0 开始，前几次 load 的序号会小于
  Rust 记住的值、被 `is_current` 全部丢掉，界面永远停在「正在加载」。现在 `loadSeq = Date.now()`，
  保证新实例一定大于旧实例（已在一次 HMR 卡死后验证并修复）。
- 静态检查：`cargo test` 38 项（实施时 29 项，之后随新模块补测）、`vue-tsc --noEmit`、`pnpm build`、`cargo check` 全绿。

### 仍需人工看一眼

- 控制中心封面在 **切歌后约 0.3s** 才出现（先清空再补写），确认这个空窗是否可以接受；
  若出现旧封面残留或压根不显示，回到 `media.rs` 的 `prefetch_artwork` / `still_current` 检查。
- 第 6 节验收清单的其余项（上一首/下一首按钮、进度拖动、冷启动恢复）。
