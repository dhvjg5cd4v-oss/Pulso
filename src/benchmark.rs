use std::collections::HashMap;
use std::fs::{self, OpenOptions};
use std::io;
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

const MAX_CHAIN_SAMPLES: usize = 500_000;
const MAX_TOTAL_SAMPLES: usize = 2 * MAX_CHAIN_SAMPLES;
#[cfg(windows)]
pub const DURATION_OPTIONS: [u64; 4] = [5, 15, 30, 60];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SampleLimit {
    SwapChain,
    Memory,
}

#[derive(Clone, Copy)]
struct Sample {
    time: f64,
    ms: f64,
}

#[derive(Default)]
pub struct Recording {
    chains: HashMap<Vec<u8>, Vec<Sample>>,
    count: usize,
    longest: usize,
}

impl Recording {
    pub fn push(&mut self, address: &[u8], time: f64, ms: f64) {
        if self.sample_limit().is_some() || !time.is_finite() || !ms.is_finite() || ms <= 0.0 {
            return;
        }
        let sample = Sample { time, ms };
        let length = if let Some(chain) = self.chains.get_mut(address) {
            chain.push(sample);
            chain.len()
        } else {
            self.chains.insert(address.to_owned(), vec![sample]);
            1
        };
        self.longest = self.longest.max(length);
        self.count += 1;
    }

    pub fn sample_limit(&self) -> Option<SampleLimit> {
        if self.longest >= MAX_CHAIN_SAMPLES {
            Some(SampleLimit::SwapChain)
        } else if self.count >= MAX_TOTAL_SAMPLES {
            Some(SampleLimit::Memory)
        } else {
            None
        }
    }

    pub fn export(self, directory: &Path, game: &str) -> io::Result<Summary> {
        // Alternate swap chains can present menus or auxiliary surfaces. Use the
        // chain with the most intervals so overlapping presents aren't counted twice.
        let samples = self
            .chains
            .into_iter()
            .max_by(|(a, a_samples), (b, b_samples)| {
                a_samples.len().cmp(&b_samples.len()).then_with(|| b.cmp(a))
            })
            .map(|(_, samples)| samples)
            .filter(|samples| samples.len() >= 2)
            .ok_or_else(|| io::Error::other("A sessão não recebeu frames suficientes."))?;

        let summary = Summary::from_samples(&samples);
        fs::create_dir_all(directory)?;
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_millis();
        let label: String = game
            .chars()
            .take(55)
            .map(|c| {
                if c.is_ascii_alphanumeric() || c == '-' {
                    c
                } else {
                    '_'
                }
            })
            .collect();
        let destination = directory.join(format!("{label}-{stamp}.csv"));
        let temporary = destination.with_extension("csv.tmp");
        let output = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&temporary)?;
        let result = (|| -> io::Result<()> {
            let mut writer = csv::Writer::from_writer(output);
            writer.write_record(["tempo_s", "frametime_ms", "fps_instantaneo"])?;
            let start = samples[0].time;
            for Sample { time, ms } in samples {
                writer.serialize(((time - start).max(0.0), ms, 1000.0 / ms))?;
            }
            writer.flush()?;
            drop(writer);
            fs::rename(&temporary, &destination)
        })();
        if result.is_err() {
            let _ = fs::remove_file(&temporary);
        }
        result.map(|()| summary)
    }
}

#[derive(Debug)]
pub struct Summary {
    pub samples: usize,
    pub average_fps: f64,
    pub low_fps: f64,
    pub peak_ms: f64,
}

impl Summary {
    fn from_samples(samples: &[Sample]) -> Self {
        let mut intervals: Vec<_> = samples.iter().map(|frame| frame.ms).collect();
        let total: f64 = intervals.iter().sum();
        let peak_ms = intervals.iter().copied().fold(0.0, f64::max);
        let count = intervals.len().div_ceil(100);
        let start = intervals.len() - count;
        intervals.select_nth_unstable_by(start, f64::total_cmp);
        Self {
            samples: samples.len(),
            average_fps: 1000.0 * samples.len() as f64 / total,
            low_fps: 1000.0 * count as f64 / intervals[start..].iter().sum::<f64>(),
            peak_ms,
        }
    }
}

pub struct ComparisonRun {
    pub average_fps: f64,
    pub samples: usize,
}

impl ComparisonRun {
    #[cfg(windows)]
    pub fn open(path: &Path) -> io::Result<Self> {
        Self::read(fs::File::open(path)?)
    }

    fn read(input: impl io::Read) -> io::Result<Self> {
        let mut csv = csv::Reader::from_reader(input);
        let column = csv
            .headers()?
            .iter()
            .position(|field| field == "frametime_ms")
            .ok_or_else(|| {
                io::Error::new(
                    io::ErrorKind::InvalidData,
                    "Escolha um CSV exportado pelo Benchmark do Pulso para Windows.",
                )
            })?;
        let mut samples = 0;
        let mut total_ms = 0.0;
        for row in csv.records() {
            let row = row?;
            let interval = row
                .get(column)
                .and_then(|value| value.parse::<f64>().ok())
                .filter(|value| value.is_finite() && *value > 0.0)
                .ok_or_else(|| {
                    io::Error::new(
                        io::ErrorKind::InvalidData,
                        "O CSV contém um tempo de frame inválido.",
                    )
                })?;
            samples += 1;
            total_ms += interval;
            if samples > MAX_CHAIN_SAMPLES {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidData,
                    "O CSV ultrapassa o limite de frames do Benchmark.",
                ));
            }
        }
        let average_fps = 1000.0 * samples as f64 / total_ms;
        if samples < 2 || !average_fps.is_finite() || average_fps <= 0.0 {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "O CSV não contém frames suficientes para comparar.",
            ));
        }
        Ok(Self {
            average_fps,
            samples,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn two_chains_do_not_share_the_primary_sample_limit() {
        let mut recording = Recording::default();
        for index in 0..=MAX_CHAIN_SAMPLES / 2 {
            let time = index as f64;
            recording.push(b"game", time, 6.0);
            recording.push(b"aux", time, 12.0);
        }
        assert!(recording.sample_limit().is_none());
        for index in MAX_CHAIN_SAMPLES / 2 + 1..MAX_CHAIN_SAMPLES {
            recording.push(b"game", index as f64, 6.0);
        }
        assert_eq!(recording.sample_limit(), Some(SampleLimit::SwapChain));
    }

    #[test]
    fn export_uses_dominant_chain_and_preserves_a_long_frame() {
        let mut recording = Recording::default();
        recording.push(b"menu", 1.0, 2.0);
        recording.push(b"game", 1.0, 10.0);
        recording.push(b"game", 1.01, 10.0);
        recording.push(b"game", 3.01, 2000.0);
        let directory =
            std::env::temp_dir().join(format!("pulso-benchmark-test-{}", std::process::id()));
        let summary = recording.export(&directory, "Game.exe").unwrap();
        assert_eq!(summary.samples, 3);
        assert_eq!(summary.peak_ms, 2000.0);
        assert_eq!(summary.low_fps, 0.5);
        assert!((summary.average_fps - 3000.0 / 2020.0).abs() < 1e-9);
        let file = fs::read_dir(&directory)
            .unwrap()
            .next()
            .unwrap()
            .unwrap()
            .path();
        let data = fs::read_to_string(file).unwrap();
        let imported = ComparisonRun::read(data.as_bytes()).unwrap();
        assert_eq!(imported.samples, summary.samples);
        assert_eq!(imported.average_fps, summary.average_fps);
        assert_eq!(data.lines().count(), 4);
        assert!(data.contains("frametime_ms"));
        fs::remove_dir_all(directory).unwrap();
    }

    #[test]
    fn comparison_rejects_other_csv_formats_and_invalid_frame_times() {
        for csv in ["fps,frametime\n60,16\n", "frametime_ms\n16\nNaN\n"] {
            assert!(ComparisonRun::read(csv.as_bytes()).is_err());
        }
    }
}
