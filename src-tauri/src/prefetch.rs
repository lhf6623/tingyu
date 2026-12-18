//! 解码线程与声卡回调之间的预解码缓冲。
//!
//! rodio 0.23 的 `Player` 直接把 `Decoder` 挂到 `Mixer` 上：声卡每次要样本，回调里就现解一帧
//! FLAC/MP3，还可能卡在 `StreamDownload` 等网络数据。电脑一忙（CPU 被大任务占满、磁盘/网络排队），
//! 回调只要晚于声卡的小缓冲区就会欠载，听感就是声音卡顿、爆音。
//!
//! 这里把解码搬到独立的「生产者」线程，提前解出几秒 PCM 放进内存队列；声卡回调只从队列里取
//! `f32`，不再碰解码器、网络或磁盘。再配合 `Cargo.toml` 里 cpal 的 `realtime` feature 把回调线程
//! 提到 MMCSS 优先级，高负载时缓冲区也有足够的时间等回调恢复。

use std::collections::VecDeque;
use std::marker::PhantomData;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use rodio::source::SeekError;
use rodio::{ChannelCount, SampleRate, Source};

use crate::audio_log::{self, HotEvent};

/// 预解码缓冲能装下的音频时长（按解码器原始采样率/声道数计）。
const BUFFER_SECONDS: usize = 8;
/// 每次从解码器取出的交错采样数；48kHz 立体声约 85ms。
const CHUNK_SAMPLES: usize = 8192;
/// 开播前尽量先攒够的时长。
const PREFILL_DURATION: Duration = Duration::from_millis(500);
/// 等预解码数据的上限：网络太慢时不能无限拖住起播。
const PREFILL_TIMEOUT: Duration = Duration::from_millis(800);
/// 连续欠载这么久（只累计声卡真正消费掉的静音）仍没有新 PCM 时，结束当前 Source。
/// 让 rodio 的 `Player::empty()` 生效，控制线程才能发出播完事件并自动下一首。
/// 这个时间要明显长于 stream-download 的 5 秒重连尝试，别把短暂网络抖动当成播完。
const GIVE_UP_AFTER_UNDERRUN: Duration = Duration::from_secs(15);

/// 播放控制线程每隔一段时间来读一次的缓冲健康计数。热路径只做原子更新，不碰文件。
pub struct PcmMetrics {
    samples_per_second: usize,
    capacity: usize,
    buffered: AtomicUsize,
    produced_chunks: AtomicU64,
    consumed_chunks: AtomicU64,
    underrun_samples: AtomicU64,
    underrun_episodes: AtomicU64,
    /// 是否因连续欠载超过上限而主动结束了这一轮 Source（供控制线程区分日志）。
    gave_up: AtomicBool,
}

#[derive(Clone, Copy, Debug)]
pub struct PcmStatus {
    pub produced_chunks: u64,
    pub consumed_chunks: u64,
    pub underrun_samples: u64,
    pub underrun_episodes: u64,
}

impl PcmMetrics {
    fn new(samples_per_second: usize, capacity: usize) -> Arc<Self> {
        Arc::new(Self {
            samples_per_second,
            capacity,
            buffered: AtomicUsize::new(0),
            produced_chunks: AtomicU64::new(0),
            consumed_chunks: AtomicU64::new(0),
            underrun_samples: AtomicU64::new(0),
            underrun_episodes: AtomicU64::new(0),
            gave_up: AtomicBool::new(false),
        })
    }

    pub fn buffered_ms(&self) -> u64 {
        samples_to_ms(
            self.buffered.load(Ordering::Relaxed) as u64,
            self.samples_per_second,
        )
    }

    pub fn capacity_ms(&self) -> u64 {
        samples_to_ms(self.capacity as u64, self.samples_per_second)
    }

    pub fn snapshot(&self) -> PcmStatus {
        PcmStatus {
            produced_chunks: self.produced_chunks.load(Ordering::Relaxed),
            consumed_chunks: self.consumed_chunks.load(Ordering::Relaxed),
            underrun_samples: self.underrun_samples.load(Ordering::Relaxed),
            underrun_episodes: self.underrun_episodes.load(Ordering::Relaxed),
        }
    }

    pub fn gave_up(&self) -> bool {
        self.gave_up.load(Ordering::Relaxed)
    }
}

fn samples_to_ms(samples: u64, samples_per_second: usize) -> u64 {
    if samples_per_second == 0 {
        return 0;
    }
    (samples as f64 * 1000.0 / samples_per_second as f64).round() as u64
}

struct Chunk {
    samples: Vec<f32>,
}

struct State {
    /// 每次 seek 自增；生产者只有在自己这一代仍是最新时才允许写入队列。
    generation: u64,
    chunks: VecDeque<Chunk>,
    buffered: usize,
    capacity: usize,
    /// 最近一次 seek 的目标位置，由生产者取走并执行；多次 seek 只保留最后一次。
    pending_seek: Option<Duration>,
    /// 生产者已经解到结尾（或 seek 失败）。消费完缓冲后由消费者返回 None。
    ended: bool,
    cancelled: bool,
    error: Option<String>,
}

struct Shared {
    /// 所属加载序号（诊断日志用）。
    seq: u64,
    state: Mutex<State>,
    /// 生产者等空位、等下一次 seek / 取消；消费者等预填充。
    changed: Condvar,
    cancel_download: Option<Box<dyn Fn() + Send + Sync>>,
}

impl Shared {
    fn lock(&self) -> MutexGuard<'_, State> {
        self.state
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }
}

/// 包在解码器外面的预解码 `Source`：生产者线程负责解码，消费者（声卡回调）只读内存。
///
/// - `pause` 由 rodio 的 `Player` 在采样前拦下：暂停期间不会消费这里的队列，生产者填满后自己等。
/// - `try_seek` 不阻塞声卡回调：递增 generation、清空旧数据、把目标交给生产者；位置由 `Player` 按
///   `try_seek` 的约定立即锚到目标值。
/// - 队列暂时空了但还没播完时返回 `Some(0.0)` 而不是 `None`，避免一次欠载被误判成播完而自动切歌。
pub struct PcmPrefetch<S: Source + Send + 'static> {
    shared: Arc<Shared>,
    seq: u64,
    metrics: Arc<PcmMetrics>,
    current: Vec<f32>,
    cursor: usize,
    channels: ChannelCount,
    sample_rate: SampleRate,
    total_duration: Option<Duration>,
    prefill_target: usize,
    /// 本次连续补静音的采样数；0 表示当前没有欠载，用来把一次欠载压成「开始/结束」两条日志。
    stalled_samples: u64,
    /// 上一次从队列取块的时刻 / 长度，用来发现声卡回调取样本的间隔异常变长。
    last_chunk_at: Option<Instant>,
    last_chunk_len: usize,
    // 保留句柄让线程保持 detached：Drop 时只发取消信号，不 join，免得切歌卡住控制线程。
    _producer: JoinHandle<()>,
    _source: PhantomData<fn() -> S>,
}

impl<S> PcmPrefetch<S>
where
    S: Source + Send + 'static,
{
    /// `cancel_download` 用来在切歌 / 关窗时立即叫醒可能阻塞在网络读取上的解码线程。
    /// `seq` 只用于诊断日志里把缓冲事件与某一次加载对齐。
    pub fn new(source: S, cancel_download: Option<Box<dyn Fn() + Send + Sync>>, seq: u64) -> Self {
        let channels = source.channels();
        let sample_rate = source.sample_rate();
        let total_duration = source.total_duration();
        let samples_per_second = sample_rate.get() as usize * channels.get() as usize;
        let capacity = samples_per_second
            .saturating_mul(BUFFER_SECONDS)
            .max(CHUNK_SAMPLES * 2);
        let prefill_target =
            (samples_per_second.saturating_mul(PREFILL_DURATION.as_millis() as usize) / 1000)
                .max(1);
        let metrics = PcmMetrics::new(samples_per_second, capacity);

        let shared = Arc::new(Shared {
            seq,
            state: Mutex::new(State {
                generation: 0,
                chunks: VecDeque::new(),
                buffered: 0,
                capacity,
                pending_seek: None,
                ended: false,
                cancelled: false,
                error: None,
            }),
            changed: Condvar::new(),
            cancel_download,
        });

        let producer_shared = Arc::clone(&shared);
        let producer_metrics = Arc::clone(&metrics);
        let producer = thread::Builder::new()
            .name(format!("tingyu-prefetch-{}", sample_rate.get()))
            .spawn(move || produce(producer_shared, source, producer_metrics))
            .expect("无法创建预解码线程");

        Self {
            shared,
            seq,
            metrics,
            current: Vec::new(),
            cursor: 0,
            channels,
            sample_rate,
            total_duration,
            prefill_target,
            stalled_samples: 0,
            last_chunk_at: None,
            last_chunk_len: 0,
            _producer: producer,
            _source: PhantomData,
        }
    }

    /// 给播放控制线程 / 日志用的健康计数句柄。
    pub fn metrics(&self) -> Arc<PcmMetrics> {
        Arc::clone(&self.metrics)
    }

    fn samples_per_second(&self) -> usize {
        self.sample_rate.get() as usize * self.channels.get() as usize
    }

    /// 开播前调用：尽量等到有半秒 PCM，最多等 `PREFILL_TIMEOUT`。
    /// 返回 `true` 表示已有缓冲或已经到结尾；超时且一点数据都没有时返回 `false`，仍可照常起播。
    pub fn wait_prefill(&self) -> bool {
        let deadline = Instant::now() + PREFILL_TIMEOUT;
        let mut state = self.shared.lock();
        loop {
            if state.cancelled {
                return false;
            }
            if state.buffered >= self.prefill_target || state.ended || state.error.is_some() {
                return state.buffered > 0 || state.ended;
            }
            let Some(remaining) = deadline.checked_duration_since(Instant::now()) else {
                return state.buffered > 0;
            };
            let (next, _) = self
                .shared
                .changed
                .wait_timeout(state, remaining)
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            state = next;
        }
    }

    #[cfg(test)]
    fn underruns(&self) -> u64 {
        self.metrics.underrun_samples.load(Ordering::Relaxed)
    }
}

impl<S> Iterator for PcmPrefetch<S>
where
    S: Source + Send + 'static,
{
    type Item = f32;

    fn next(&mut self) -> Option<f32> {
        loop {
            if self.cursor < self.current.len() {
                let sample = self.current[self.cursor];
                self.cursor += 1;
                return Some(sample);
            }

            let mut state = self.shared.lock();
            if let Some(chunk) = state.chunks.pop_front() {
                state.buffered = state.buffered.saturating_sub(chunk.samples.len());
                let buffered = state.buffered;
                drop(state);
                self.metrics.consumed_chunks.fetch_add(1, Ordering::Relaxed);
                self.metrics.buffered.store(buffered, Ordering::Relaxed);

                if self.stalled_samples > 0 {
                    let zero_samples = self.stalled_samples;
                    let zero_ms = zero_samples as f64 * 1000.0 / self.samples_per_second() as f64;
                    let total_samples = self.metrics.underrun_samples.load(Ordering::Relaxed);
                    audio_log::hot(HotEvent::UnderrunEnd {
                        seq: self.seq,
                        zero_samples,
                        zero_ms,
                        total_samples,
                    });
                    self.stalled_samples = 0;
                }

                // 正常情况下每消费完一块才来取下一块。若两次取块的间隔明显超过消费这一块
                // 应花的时间，说明声卡回调线程曾被拖延（或刚发生过暂停 / seek，需要结合时间线判断）。
                let now = Instant::now();
                if let Some(previous) = self.last_chunk_at {
                    let gap = now.saturating_duration_since(previous);
                    let expected = Duration::from_secs_f64(
                        self.last_chunk_len as f64 / self.samples_per_second() as f64,
                    );
                    if gap > expected * 2 + Duration::from_millis(30) {
                        audio_log::hot(HotEvent::PullGap {
                            seq: self.seq,
                            gap_ms: gap.as_millis() as u64,
                            expected_ms: expected.as_millis() as u64,
                            buffered_ms: samples_to_ms(buffered as u64, self.samples_per_second()),
                        });
                    }
                }
                self.last_chunk_at = Some(now);
                self.last_chunk_len = chunk.samples.len();

                // 有空位了，叫醒可能在等缓冲的生产者。
                self.shared.changed.notify_all();
                self.current = chunk.samples;
                self.cursor = 0;
                continue;
            }

            if state.ended || state.cancelled || state.error.is_some() {
                return None;
            }

            self.metrics
                .underrun_samples
                .fetch_add(1, Ordering::Relaxed);
            let first_of_stall = self.stalled_samples == 0;
            self.stalled_samples = self.stalled_samples.saturating_add(1);
            let give_up_after = (self.samples_per_second() as u64)
                .saturating_mul(GIVE_UP_AFTER_UNDERRUN.as_secs());
            if self.stalled_samples >= give_up_after {
                state.ended = true;
                self.metrics.gave_up.store(true, Ordering::Relaxed);
                let stalled_ms = samples_to_ms(self.stalled_samples, self.samples_per_second());
                drop(state);
                audio_log::hot(HotEvent::UnderrunGiveUp {
                    seq: self.seq,
                    stalled_ms,
                });
                self.shared.changed.notify_all();
                return None;
            }
            drop(state);
            if first_of_stall {
                let episodes = self
                    .metrics
                    .underrun_episodes
                    .fetch_add(1, Ordering::Relaxed)
                    + 1;
                audio_log::hot(HotEvent::UnderrunStart {
                    seq: self.seq,
                    buffered_ms: self.metrics.buffered_ms(),
                    capacity_ms: self.metrics.capacity_ms(),
                    episodes,
                });
            }
            // 还没播完，只是解码/下载没跟上：先补静音，保住这次播放。
            // 若连续补静音超过上限，上面的分支会主动结束，避免时钟无限空转。
            return Some(0.0);
        }
    }

    fn size_hint(&self) -> (usize, Option<usize>) {
        (0, None)
    }
}

impl<S> Source for PcmPrefetch<S>
where
    S: Source + Send + 'static,
{
    fn current_span_len(&self) -> Option<usize> {
        None
    }

    fn channels(&self) -> ChannelCount {
        self.channels
    }

    fn sample_rate(&self) -> SampleRate {
        self.sample_rate
    }

    fn total_duration(&self) -> Option<Duration> {
        self.total_duration
    }

    fn try_seek(&mut self, pos: Duration) -> Result<(), SeekError> {
        let mut state = self.shared.lock();
        state.generation = state.generation.wrapping_add(1);
        state.pending_seek = Some(pos);
        state.chunks.clear();
        state.buffered = 0;
        state.ended = false;
        state.error = None;
        self.current.clear();
        self.cursor = 0;
        self.stalled_samples = 0;
        self.last_chunk_at = None;
        self.last_chunk_len = 0;
        self.metrics.buffered.store(0, Ordering::Relaxed);
        self.metrics.gave_up.store(false, Ordering::Relaxed);
        drop(state);
        self.shared.changed.notify_all();
        Ok(())
    }
}

impl<S> Drop for PcmPrefetch<S>
where
    S: Source + Send + 'static,
{
    fn drop(&mut self) {
        {
            let mut state = self.shared.lock();
            state.cancelled = true;
            state.chunks.clear();
            state.buffered = 0;
        }
        self.metrics.buffered.store(0, Ordering::Relaxed);
        self.shared.changed.notify_all();
        if let Some(cancel) = &self.shared.cancel_download {
            cancel();
        }
    }
}

/// 生产者线程：唯一的解码器持有者。所有可能阻塞的事情（等网络、解码、读临时文件）都只发生在这里。
fn produce<S>(shared: Arc<Shared>, mut source: S, metrics: Arc<PcmMetrics>)
where
    S: Source + Send + 'static,
{
    let mut generation = 0u64;
    loop {
        // 先看有没有 seek、是否该等空位，或者在 EOF 后等下一次 seek / 取消。
        let target = {
            let mut state = shared.lock();
            loop {
                if state.cancelled {
                    return;
                }
                if state.generation != generation {
                    generation = state.generation;
                    if let Some(pos) = state.pending_seek.take() {
                        break Some(pos);
                    }
                }
                if state.ended || state.error.is_some() || state.buffered >= state.capacity {
                    state = shared
                        .changed
                        .wait(state)
                        .unwrap_or_else(|poisoned| poisoned.into_inner());
                    continue;
                }
                break None;
            }
        };

        if let Some(pos) = target {
            if let Err(error) = source.try_seek(pos) {
                audio_log::line(
                    "prefetch",
                    format_args!("seq={} 预解码缓冲跳转失败：{error}", shared.seq),
                );
                let mut state = shared.lock();
                if state.generation == generation {
                    state.error = Some(error.to_string());
                    state.ended = true;
                    drop(state);
                    shared.changed.notify_all();
                }
            }
            continue;
        }

        // 不开锁：解码、等网络都可能很慢，但只慢这一个线程，声卡回调照常从队列取样本。
        let mut samples = Vec::with_capacity(CHUNK_SAMPLES);
        while samples.len() < CHUNK_SAMPLES {
            match source.next() {
                Some(sample) => samples.push(sample),
                None => break,
            }
        }

        let mut state = shared.lock();
        if state.cancelled {
            return;
        }
        if state.generation != generation {
            // 这块钱是在旧位置解出来的，seek 后必须丢掉。
            continue;
        }
        if samples.is_empty() {
            state.ended = true;
            drop(state);
            shared.changed.notify_all();
            // 不退出线程：播到结尾后仍可能在同一首歌里往回 seek。等取消或新 generation。
            continue;
        }
        state.buffered = state.buffered.saturating_add(samples.len());
        state.chunks.push_back(Chunk { samples });
        metrics.produced_chunks.fetch_add(1, Ordering::Relaxed);
        metrics.buffered.store(state.buffered, Ordering::Relaxed);
        drop(state);
        shared.changed.notify_all();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::Arc;
    use std::time::Duration;

    #[derive(Default)]
    struct Gate {
        open: Mutex<bool>,
        changed: Condvar,
    }

    impl Gate {
        fn wait(&self) {
            let mut open = self.open.lock().unwrap_or_else(|p| p.into_inner());
            while !*open {
                open = self.changed.wait(open).unwrap_or_else(|p| p.into_inner());
            }
        }

        fn open(&self) {
            *self.open.lock().unwrap_or_else(|p| p.into_inner()) = true;
            self.changed.notify_all();
        }
    }

    /// 递增序列的可 seek 源：第 n 个采样值就是 n + 1，方便校验有没有播错位置 / 丢样本。
    struct CountingSource {
        position: usize,
        total: usize,
        channels: ChannelCount,
        sample_rate: SampleRate,
        gate: Option<Arc<Gate>>,
    }

    impl CountingSource {
        fn new(total: usize) -> Self {
            Self {
                position: 0,
                total,
                channels: std::num::NonZeroU16::new(2).unwrap(),
                sample_rate: std::num::NonZeroU32::new(48_000).unwrap(),
                gate: None,
            }
        }

        fn gated(mut self, gate: Arc<Gate>) -> Self {
            self.gate = Some(gate);
            self
        }
    }

    impl Iterator for CountingSource {
        type Item = f32;

        fn next(&mut self) -> Option<f32> {
            if let Some(gate) = &self.gate {
                gate.wait();
            }
            if self.position >= self.total {
                return None;
            }
            self.position += 1;
            Some(self.position as f32)
        }
    }

    impl Source for CountingSource {
        fn current_span_len(&self) -> Option<usize> {
            None
        }

        fn channels(&self) -> ChannelCount {
            self.channels
        }

        fn sample_rate(&self) -> SampleRate {
            self.sample_rate
        }

        fn total_duration(&self) -> Option<Duration> {
            Some(Duration::from_secs_f64(
                self.total as f64 / self.sample_rate.get() as f64 / self.channels.get() as f64,
            ))
        }

        fn try_seek(&mut self, pos: Duration) -> Result<(), SeekError> {
            let offset =
                pos.as_secs_f64() * self.sample_rate.get() as f64 * self.channels.get() as f64;
            self.position = (offset.round() as usize).min(self.total);
            Ok(())
        }
    }

    #[test]
    fn plays_every_decoded_sample_and_then_ends() {
        let total = 20_000;
        let mut source = PcmPrefetch::new(CountingSource::new(total), None, 1);
        // total 小于半秒，wait_prefill 会等到生产者解到结尾、全部进缓冲。
        assert!(source.wait_prefill());
        let samples: Vec<f32> = source.by_ref().collect();
        assert_eq!(samples.len(), total);
        assert_eq!(samples[0], 1.0);
        assert_eq!(samples[total - 1], total as f32);
        assert!(source.next().is_none(), "缓冲消费完后应返回 None");
    }

    #[test]
    fn seek_discards_buffered_audio_and_resumes_at_target() {
        let total = 400_000;
        let mut source = PcmPrefetch::new(CountingSource::new(total), None, 2);
        assert!(source.wait_prefill());

        // 先取一点旧位置的样本，确保队列和消费者的本地块里都有旧数据。
        let before: Vec<f32> = source.by_ref().take(1_000).collect();
        assert_eq!(before[0], 1.0);

        // 48kHz 立体声，2 秒处对应第 192000 个采样之后；重开后第一个值应为 192001。
        source.try_seek(Duration::from_secs(2)).unwrap();
        assert!(source.wait_prefill(), "seek 后应能重新预填充到目标位置");
        let after: Vec<f32> = source.by_ref().take(256).collect();
        assert_eq!(after[0], 192_001.0);
        assert_eq!(after[255], 192_256.0);
    }

    #[test]
    fn underrun_outputs_silence_instead_of_ending_the_track() {
        let gate = Arc::new(Gate::default());
        let mut source = PcmPrefetch::new(CountingSource::new(10_000).gated(gate.clone()), None, 3);

        // 生产者被门挡住，队列是空的；此时只能补静音，不能返回 None（那会被当成播完而切歌）。
        assert_eq!(source.next(), Some(0.0));
        assert_eq!(source.underruns(), 1);

        gate.open();
        assert!(source.wait_prefill());
        assert_eq!(source.next(), Some(1.0));
    }

    #[test]
    fn prolonged_underrun_gives_up_so_the_player_can_advance() {
        let gate = Arc::new(Gate::default());
        let mut source = PcmPrefetch::new(CountingSource::new(10_000).gated(gate.clone()), None, 6);
        let limit = source.samples_per_second() as u64 * GIVE_UP_AFTER_UNDERRUN.as_secs();

        // 尚未到上限时仍按旧策略补静音，不把短暂欠载误判成播完。
        source.stalled_samples = limit - 2;
        assert_eq!(source.next(), Some(0.0));
        assert!(!source.metrics.gave_up());

        // 到达上限才放弃当前 Source：这样 rodio 的 Player::empty() 才会成立，
        // 控制线程才会发出 player-ended、前端才会自动下一首。
        assert_eq!(source.next(), None);
        assert!(source.metrics.gave_up());
        assert_eq!(source.next(), None, "放弃后应持续视为已结束");

        gate.open();
        drop(source);
    }

    #[test]
    fn rodio_player_becomes_empty_after_prolonged_underrun() {
        let gate = Arc::new(Gate::default());
        let mut source = PcmPrefetch::new(CountingSource::new(10_000).gated(gate.clone()), None, 7);
        source.stalled_samples = source.samples_per_second() as u64 * GIVE_UP_AFTER_UNDERRUN.as_secs() - 8;
        let (player, mut output) = rodio::Player::new();
        player.append(source);

        // 真实 Player 经过多层 Source 包装后，最终会在超时后把最后一声 None 传回队列，
        // 使 sound_count 归零——控制线程的结束判断 active.empty() 才会成立。
        for _ in 0..10_000 {
            if player.empty() {
                break;
            }
            let _ = output.next();
        }
        assert!(player.empty(), "连续欠载超时后 Player 应报告已播完");
        gate.open();
    }

    #[test]
    fn dropping_the_source_requests_download_cancellation() {
        let cancelled = Arc::new(AtomicBool::new(false));
        let flag = Arc::clone(&cancelled);
        let source = PcmPrefetch::new(
            CountingSource::new(10_000),
            Some(Box::new(move || flag.store(true, Ordering::SeqCst))),
            4,
        );
        drop(source);
        assert!(cancelled.load(Ordering::SeqCst));
    }

    #[test]
    fn rodio_player_pause_holds_buffer_and_seek_restarts_at_target() {
        let total = 400_000;
        let source = PcmPrefetch::new(CountingSource::new(total), None, 5);
        assert!(source.wait_prefill());
        let (player, mut output) = rodio::Player::new();
        player.append(source);

        // 正常从头部取一小段：计数源第一个采样是 1。
        let lead: Vec<f32> = (0..2_048).map(|_| output.next().unwrap()).collect();
        assert_eq!(lead[0], 1.0);

        // 暂停：rodio 的 Pausable 只吐静音、不拉内层；预解码队列不该被消耗。
        player.pause();
        // Player 每 5ms（480 个交错采样）才把 pause 标志同步进源里，所以先允许它把当前
        // 这一小段播完，等到连续一个完整周期都是静音，才算真正进入暂停态。
        let mut consecutive_silence = 0usize;
        for _ in 0..2_000 {
            if output.next() == Some(0.0) {
                consecutive_silence += 1;
                if consecutive_silence >= 480 {
                    break;
                }
            } else {
                consecutive_silence = 0;
            }
        }
        assert_eq!(consecutive_silence, 480, "暂停后应在一个同步周期内转为静音");
        let paused_at = player.get_pos();
        for _ in 0..4_096 {
            assert_eq!(output.next(), Some(0.0));
        }
        assert_eq!(player.get_pos(), paused_at, "暂停期间播放位置不应变化");

        // 恢复后走 Player::try_seek 的完整链路（periodic_access 里调用我们的 try_seek）。
        player.play();
        for _ in 0..256 {
            let _ = output.next();
        }
        let target = Duration::from_secs(2);
        let seeked = Arc::new(AtomicBool::new(false));
        std::thread::scope(|scope| {
            let seeked_in_thread = Arc::clone(&seeked);
            let player = &player;
            let handle = scope.spawn(move || {
                player.try_seek(target).unwrap();
                seeked_in_thread.store(true, Ordering::SeqCst);
            });
            while !seeked.load(Ordering::SeqCst) {
                let _ = output.next();
            }
            handle.join().unwrap();
        });

        // 消费端已清掉旧块；生产者按新位置重新解码。跳过欠载补的静音后应直接从 192001 开始。
        let mut first_after_seek = None;
        for _ in 0..300_000 {
            match output.next() {
                Some(sample) if sample != 0.0 => {
                    first_after_seek = Some(sample);
                    break;
                }
                Some(_) => {}
                None => break,
            }
        }
        assert_eq!(first_after_seek, Some(192_001.0));
        assert!(player.get_pos() >= target);
    }
}
