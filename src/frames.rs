use csv::{ByteRecord, ReaderBuilder};
use std::collections::{HashMap, VecDeque};
use std::io::Read;
use std::time::{Duration, Instant};

const HISTORY: usize = 90;
const FRESHNESS: Duration = Duration::from_millis(1800);

pub fn read_capture(
    input: impl Read,
    mut on_frame: impl FnMut(&[u8], f64, f64),
) -> csv::Result<()> {
    let mut reader = ReaderBuilder::new()
        .has_headers(false)
        .flexible(true)
        .from_reader(input);
    let mut record = ByteRecord::new();
    let mut columns = None;
    while reader.read_byte_record(&mut record)? {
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
            columns = Some((chain, time, interval));
            continue;
        }
        let Some((chain, time, interval)) = columns else {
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
                on_frame(chain, time, interval);
            }
        }
    }
    Ok(())
}

#[derive(Default)]
pub struct Frames {
    chains: HashMap<Vec<u8>, Chain>,
}

struct Chain {
    seen: Instant,
    count: u64,
    intervals: VecDeque<(f64, f64)>,
}

pub struct FrameStats {
    pub fps: Option<f64>,
    pub frame_ms: Option<f64>,
    pub history: Vec<f64>,
}

impl Frames {
    pub fn push(&mut self, address: &[u8], time: f64, interval: f64, now: Instant) {
        if !self.chains.contains_key(address) {
            self.chains
                .retain(|_, chain| now.saturating_duration_since(chain.seen) <= FRESHNESS);
            self.chains.insert(
                address.to_vec(),
                Chain {
                    seen: now,
                    count: 0,
                    intervals: VecDeque::with_capacity(HISTORY),
                },
            );
        }
        let chain = self.chains.get_mut(address).unwrap();
        chain.seen = now;
        chain.count += 1;
        if interval > 0.0 {
            if interval >= FRESHNESS.as_secs_f64() * 1000.0 {
                chain.intervals.clear();
                return;
            }
            if chain.intervals.len() == HISTORY {
                chain.intervals.pop_front();
            }
            chain.intervals.push_back((time, interval));
        }
    }

    pub fn snapshot(&self, now: Instant) -> Option<FrameStats> {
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
            .values()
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
            frame_ms: chain.intervals.back().map(|&(_, ms)| ms),
            history: chain.intervals.iter().map(|&(_, ms)| ms).collect(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_presentmon_csv_and_selects_active_main_chain() {
        let data = b"PresentMon startup message\r\nApplication,ProcessID,SwapChainAddress,Runtime,SyncInterval,PresentFlags,Dropped,TimeInSeconds,msInPresentAPI,msBetweenPresents\r\n\"game,name.exe\",42,a,DXGI,0,0,0,1.0,0.02,0\r\ngame.exe,42,b,DXGI,0,0,0,1.02,0.02,33.3\r\ngame.exe,42,a,DXGI,0,0,0,1.008,0.02,8\r\ngame.exe,42,a,DXGI,0,0,0,1.020,0.02,12\r\ngame.exe,42,a,DXGI,0,0,0,1.030,0.02,NaN\r\n";
        let now = Instant::now();
        let mut frames = Frames::default();
        read_capture(&data[..], |chain, at, ms| frames.push(chain, at, ms, now)).unwrap();
        let stats = frames.snapshot(now).unwrap();
        assert_eq!(frames.chains[b"a".as_slice()].count, 3);
        assert_eq!(stats.fps, Some(100.0));
        assert_eq!(stats.frame_ms, Some(12.0));
        assert_eq!(stats.history, vec![8.0, 12.0]);
        assert!(frames.snapshot(now + Duration::from_secs(2)).is_none());
    }

    #[test]
    fn fps_responds_to_recent_intervals_without_shortening_the_chart() {
        let now = Instant::now();
        let mut frames = Frames::default();
        frames.push(b"primary", 1.0, 40.0, now);
        frames.push(b"primary", 1.275, 10.0, now);
        frames.push(b"primary", 1.285, 10.0, now);
        let stats = frames.snapshot(now).unwrap();
        assert_eq!(stats.fps, Some(100.0));
        assert_eq!(stats.frame_ms, Some(10.0));
        assert_eq!(stats.history, vec![40.0, 10.0, 10.0]);
    }

    #[test]
    fn a_long_pause_clears_frame_intervals_without_resetting_count() {
        let now = Instant::now();
        let mut frames = Frames::default();
        frames.push(b"primary", 0.01, 10.0, now);
        frames.push(b"primary", 3.01, 3000.0, now + Duration::from_secs(3));
        let stats = frames.snapshot(now + Duration::from_secs(3)).unwrap();
        assert_eq!(frames.chains[b"primary".as_slice()].count, 2);
        assert_eq!(stats.fps, None);
        assert!(stats.history.is_empty());
    }
}
