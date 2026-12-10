#[cfg(windows)]
use crate::benchmark::Recording;
use csv::{ByteRecord, ReaderBuilder};
use std::collections::{HashMap, VecDeque};
use std::io::Read;
use std::time::{Duration, Instant};

pub const HISTORY: usize = 90;
const LOW_WINDOW_SECONDS: f64 = 30.0;
// Thirty seconds of presents fit even near 2,000 FPS.
const LOW_SAMPLE_LIMIT: usize = 65_536;
const LOW_MIN_SAMPLES: usize = 500;
const FRESHNESS: Duration = Duration::from_millis(1800);

pub fn read_capture(
    input: impl Read,
    mut on_frame: impl FnMut(&[u8], f64, f64, Option<GraphicsApi>),
) -> csv::Result<()> {
    let mut reader = ReaderBuilder::new()
        .has_headers(false)
        .flexible(true)
        .from_reader(input);
    let mut record = ByteRecord::new();
    let mut columns = None;
    while reader.read_byte_record(&mut record)? {
        // PresentMon emits "Application" in the first header column. Data rows
        // can use the known column offsets without scanning every field.
        if columns.is_none()
            || record
                .get(0)
                .is_some_and(|field| field.eq_ignore_ascii_case(b"Application"))
        {
            if let (Some(chain), Some(time), Some(interval)) = (
                record
                    .iter()
                    .position(|field| field.eq_ignore_ascii_case(b"SwapChainAddress")),
                record
                    .iter()
                    .position(|field| field.eq_ignore_ascii_case(b"TimeInSeconds")),
                record
                    .iter()
                    .position(|field| field.eq_ignore_ascii_case(b"MsBetweenPresents")),
            ) {
                let runtime = record.iter().position(|field| {
                    field.eq_ignore_ascii_case(b"Runtime")
                        || field.eq_ignore_ascii_case(b"PresentRuntime")
                });
                columns = Some((chain, time, interval, runtime));
                continue;
            }
        }
        let Some((chain, time, interval, runtime)) = columns else {
            continue;
        };
        let number = |index| {
            std::str::from_utf8(record.get(index)?)
                .ok()?
                .parse::<f64>()
                .ok()
        };
        if let (Some(chain), Some(time), Some(interval)) =
            (record.get(chain), number(time), number(interval))
        {
            if !chain.is_empty() && time.is_finite() && interval.is_finite() && interval >= 0.0 {
                let api = runtime
                    .and_then(|column| record.get(column))
                    .and_then(GraphicsApi::from_runtime);
                on_frame(chain, time, interval, api);
            }
        }
    }
    Ok(())
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GraphicsApi {
    Dxgi,
    D3d9,
}

impl GraphicsApi {
    fn from_runtime(value: &[u8]) -> Option<Self> {
        if value.eq_ignore_ascii_case(b"DXGI") {
            Some(Self::Dxgi)
        } else if value.eq_ignore_ascii_case(b"D3D9") {
            Some(Self::D3d9)
        } else {
            None
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Dxgi => "DXGI",
            Self::D3d9 => "D3D9",
        }
    }
}

#[derive(Default)]
pub struct Frames {
    chains: HashMap<Vec<u8>, Chain>,
    #[cfg(windows)]
    pub recording: Option<Recording>,
}

struct Chain {
    seen: Instant,
    count: u64,
    intervals: VecDeque<(f64, f64)>,
    api: Option<GraphicsApi>,
    low_samples: VecDeque<(f64, f64)>,
    window_total_ms: f64,
    low_cache: Option<(Instant, Option<f64>)>,
    low_scratch: Vec<f64>,
}

pub struct FrameStats {
    pub fps: Option<f64>,
    pub average_fps: Option<f64>,
    pub frame_ms: Option<f64>,
    pub history: Vec<f64>,
    pub api: Option<GraphicsApi>,
    pub low_fps: Option<f64>,
}

impl Frames {
    pub fn push(
        &mut self,
        address: &[u8],
        time: f64,
        interval: f64,
        api: Option<GraphicsApi>,
        now: Instant,
    ) {
        #[cfg(windows)]
        if let Some(recording) = self.recording.as_mut() {
            recording.push(address, time, interval);
        }
        if let Some(chain) = self.chains.get_mut(address) {
            chain.push(time, interval, api, now);
            return;
        }
        self.chains
            .retain(|_, chain| now.saturating_duration_since(chain.seen) <= FRESHNESS);
        let mut chain = Chain {
            seen: now,
            count: 0,
            intervals: VecDeque::with_capacity(HISTORY),
            api,
            low_samples: VecDeque::new(),
            window_total_ms: 0.0,
            low_cache: None,
            low_scratch: Vec::new(),
        };
        chain.push(time, interval, api, now);
        self.chains.insert(address.to_vec(), chain);
    }

    pub fn snapshot(&mut self, now: Instant, show_low: bool) -> Option<FrameStats> {
        let samples = |chain: &Chain| {
            chain.intervals.back().map_or(0, |(latest, _)| {
                chain
                    .intervals
                    .iter()
                    .rev()
                    .take_while(|(time, _)| latest - time <= 0.25)
                    .count()
            })
        };
        let chain = self
            .chains
            .values_mut()
            .filter(|chain| now.saturating_duration_since(chain.seen) <= FRESHNESS)
            .max_by_key(|chain| (samples(chain), chain.count, chain.seen))?;
        let count = samples(chain);
        let total: f64 = chain
            .intervals
            .iter()
            .rev()
            .take(count)
            .map(|(_, ms)| ms)
            .sum();
        Some(FrameStats {
            fps: (total > 0.0).then(|| 1000.0 * count as f64 / total),
            average_fps: (chain.window_total_ms > 0.0)
                .then(|| 1000.0 * chain.low_samples.len() as f64 / chain.window_total_ms),
            frame_ms: chain.intervals.back().map(|&(_, ms)| ms),
            history: chain.intervals.iter().map(|&(_, ms)| ms).collect(),
            api: chain.api,
            low_fps: if show_low { chain.low_fps(now) } else { None },
        })
    }
}

impl Chain {
    fn push(&mut self, time: f64, interval: f64, api: Option<GraphicsApi>, now: Instant) {
        self.seen = now;
        self.count += 1;
        if api.is_some() {
            self.api = api;
        }
        if interval > 0.0 {
            if interval >= FRESHNESS.as_secs_f64() * 1000.0 {
                self.intervals.clear();
                self.low_samples.clear();
                self.window_total_ms = 0.0;
                self.low_cache = None;
                return;
            }
            if self.intervals.len() == HISTORY {
                self.intervals.pop_front();
            }
            self.intervals.push_back((time, interval));
            while self
                .low_samples
                .front()
                .is_some_and(|(first, _)| time - first > LOW_WINDOW_SECONDS)
                || self.low_samples.len() >= LOW_SAMPLE_LIMIT
            {
                let (_, expired) = self.low_samples.pop_front().expect("expired frame");
                self.window_total_ms -= expired;
            }
            if self.low_samples.is_empty() {
                self.window_total_ms = 0.0;
            }
            self.low_samples.push_back((time, interval));
            self.window_total_ms += interval;
        }
    }

    fn low_fps(&mut self, now: Instant) -> Option<f64> {
        if let Some((cached_at, value)) = self.low_cache {
            if now.saturating_duration_since(cached_at) < Duration::from_secs(1) {
                return value;
            }
        }
        let span = self.low_samples.back()?.0 - self.low_samples.front()?.0;
        let enough = (self.low_samples.len() >= LOW_MIN_SAMPLES && span >= 5.0)
            || (self.low_samples.len() >= 120 && span >= LOW_WINDOW_SECONDS - 0.5);
        let value = enough.then(|| {
            let samples = &mut self.low_scratch;
            samples.clear();
            samples.extend(self.low_samples.iter().map(|&(_, ms)| ms));
            let count = samples.len().div_ceil(100);
            let start = samples.len() - count;
            samples.select_nth_unstable_by(start, f64::total_cmp);
            1000.0 * count as f64 / samples[start..].iter().sum::<f64>()
        });
        self.low_cache = Some((now, value));
        value
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn average_uses_frame_intervals_across_the_rolling_window() {
        let now = Instant::now();
        let mut frames = Frames::default();
        for (time, interval) in [(1.0, 20.0), (1.02, 20.0), (1.3, 10.0), (1.31, 10.0)] {
            frames.push(b"main", time, interval, None, now);
        }
        let stats = frames.snapshot(now, false).unwrap();
        assert_eq!(stats.fps, Some(100.0));
        assert_eq!(stats.average_fps, Some(4000.0 / 60.0));
        frames.push(b"main", 31.25, 10.0, None, now);
        assert_eq!(
            frames.snapshot(now, false).unwrap().average_fps,
            Some(100.0)
        );
    }

    #[test]
    fn reads_presentmon_csv_and_selects_active_main_chain() {
        let data = b"PresentMon startup message\r\nApplication,ProcessID,SwapChainAddress,Runtime,SyncInterval,PresentFlags,Dropped,TimeInSeconds,msInPresentAPI,msBetweenPresents\r\n\"game,name.exe\",42,a,DXGI,0,0,0,1.0,0.02,0\r\ngame.exe,42,b,D3D9,0,0,0,1.02,0.02,33.3\r\ngame.exe,42,a,DXGI,0,0,0,1.008,0.02,8\r\ngame.exe,42,a,DXGI,0,0,0,1.020,0.02,12\r\ngame.exe,42,a,DXGI,0,0,0,1.030,0.02,NaN\r\n";
        let now = Instant::now();
        let mut frames = Frames::default();
        read_capture(&data[..], |chain, at, ms, api| {
            frames.push(chain, at, ms, api, now)
        })
        .unwrap();
        let stats = frames.snapshot(now, false).unwrap();
        assert_eq!(frames.chains[b"a".as_slice()].count, 3);
        assert_eq!(stats.fps, Some(100.0));
        assert_eq!(stats.frame_ms, Some(12.0));
        assert_eq!(stats.api.map(GraphicsApi::label), Some("DXGI"));
        assert_eq!(stats.history, vec![8.0, 12.0]);
        assert!(
            frames
                .snapshot(now + Duration::from_secs(2), false)
                .is_none()
        );
    }

    #[test]
    fn unknown_runtime_does_not_discard_the_frame() {
        let data =
            b"SwapChainAddress,TimeInSeconds,MsBetweenPresents,PresentRuntime\na,1.0,15,Other\n";
        let mut parsed = None;
        read_capture(&data[..], |_, _, ms, api| parsed = Some((ms, api))).unwrap();
        assert_eq!(parsed, Some((15.0, None)));
    }

    #[test]
    fn recognizes_a_repeated_presentmon_header_with_new_column_offsets() {
        let data = b"Application,SwapChainAddress,TimeInSeconds,msBetweenPresents,Runtime\ngame.exe,a,1.0,12,DXGI\nApplication,Runtime,SwapChainAddress,msBetweenPresents,TimeInSeconds\ngame.exe,D3D9,a,14,1.014\n";
        let mut intervals = Vec::new();
        read_capture(&data[..], |_, _, ms, api| intervals.push((ms, api))).unwrap();
        assert_eq!(
            intervals,
            [
                (12.0, Some(GraphicsApi::Dxgi)),
                (14.0, Some(GraphicsApi::D3d9))
            ]
        );
    }

    #[test]
    fn fps_responds_to_recent_intervals_without_shortening_the_chart() {
        let now = Instant::now();
        let mut frames = Frames::default();
        frames.push(b"primary", 1.0, 40.0, None, now);
        frames.push(b"primary", 1.275, 10.0, None, now);
        frames.push(b"primary", 1.285, 10.0, None, now);
        let stats = frames.snapshot(now, false).unwrap();
        assert_eq!(stats.fps, Some(100.0));
        assert_eq!(stats.frame_ms, Some(10.0));
        assert_eq!(stats.history, vec![40.0, 10.0, 10.0]);
    }

    #[test]
    fn one_percent_low_uses_the_slowest_frames_after_warmup() {
        let mut frames = Frames::default();
        let now = Instant::now();
        frames.push(b"main", 0.0, 10.0, None, now);
        assert_eq!(frames.snapshot(now, true).unwrap().low_fps, None);
        for index in 1..=120 {
            frames.push(b"main", index as f64 * 0.03, 10.0, None, now);
        }
        assert_eq!(
            frames
                .snapshot(now + Duration::from_secs(1), true)
                .unwrap()
                .low_fps,
            None
        );
        let later = now + Duration::from_millis(2100);
        for index in 121..=600 {
            let ms = if index >= 594 { 50.0 } else { 10.0 };
            frames.push(b"main", index as f64 * 0.03, ms, None, later);
        }
        assert_eq!(frames.snapshot(later, true).unwrap().low_fps, Some(20.0));
    }

    #[test]
    fn unknown_runtime_keeps_the_last_known_api_of_its_swap_chain() {
        let now = Instant::now();
        let mut frames = Frames::default();
        frames.push(b"main", 1.0, 10.0, Some(GraphicsApi::Dxgi), now);
        frames.push(b"main", 1.01, 10.0, None, now);
        assert_eq!(
            frames.snapshot(now, false).unwrap().api,
            Some(GraphicsApi::Dxgi)
        );
        frames.push(b"main", 1.02, 10.0, Some(GraphicsApi::D3d9), now);
        assert_eq!(
            frames.snapshot(now, false).unwrap().api,
            Some(GraphicsApi::D3d9)
        );
    }

    #[test]
    fn high_frame_rate_retains_the_thirty_second_low_window() {
        let now = Instant::now();
        let mut frames = Frames::default();
        for index in 0..=40_000 {
            frames.push(b"main", index as f64 / 1000.0, 1.0, None, now);
        }
        let chain = &frames.chains[b"main".as_slice()];
        assert!(chain.low_samples.len() >= 30_000);
        assert!(chain.low_samples.front().unwrap().0 >= 10.0);
    }

    #[test]
    fn a_long_pause_clears_frame_intervals_without_resetting_count() {
        let now = Instant::now();
        let mut frames = Frames::default();
        frames.push(b"primary", 0.01, 10.0, None, now);
        frames.push(b"primary", 3.01, 3000.0, None, now + Duration::from_secs(3));
        let stats = frames.snapshot(now + Duration::from_secs(3), true).unwrap();
        assert_eq!(frames.chains[b"primary".as_slice()].count, 2);
        assert_eq!(stats.fps, None);
        assert_eq!(stats.average_fps, None);
        assert!(stats.history.is_empty());
    }
}
