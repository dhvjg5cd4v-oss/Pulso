#[cfg(any(windows, test))]
use crate::metrics::{HardwareGroup, METRICS, Metric};
#[cfg(any(windows, test))]
use std::time::{Duration, Instant};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Level {
    Green,
    Yellow,
    Orange,
    Red,
}

pub fn heat_level(temperature: Option<f64>, limit: Option<f64>) -> Option<Level> {
    let headroom = limit? - temperature?;
    Some(if headroom <= 3.0 {
        Level::Red
    } else if headroom <= 7.0 {
        Level::Orange
    } else if headroom <= 15.0 {
        Level::Yellow
    } else {
        Level::Green
    })
}

#[derive(Default)]
#[cfg(any(windows, test))]
pub struct FpsLevel {
    above_sixty: Option<Instant>,
    pub level: Option<Level>,
}

#[cfg(any(windows, test))]
impl FpsLevel {
    pub fn update(&mut self, fps: Option<f64>, now: Instant) {
        self.level = match fps {
            Some(fps) if fps >= 60.0 => {
                let since = *self.above_sixty.get_or_insert(now);
                Some(if now.duration_since(since) >= Duration::from_secs(1) {
                    Level::Green
                } else {
                    Level::Yellow
                })
            }
            _ => {
                self.above_sixty = None;
                fps.map(|fps| match fps {
                    value if value >= 30.0 => Level::Yellow,
                    value if value >= 20.0 => Level::Orange,
                    _ => Level::Red,
                })
            }
        };
    }
}

#[derive(Default)]
#[cfg(any(windows, test))]
pub struct Peaks {
    pub values: [Option<f64>; METRICS.len()],
    pub watts: [Option<f64>; 2],
    gpu: String,
    radiator: String,
}

#[cfg(any(windows, test))]
impl Peaks {
    pub fn update(
        &mut self,
        values: [Option<f64>; METRICS.len()],
        watts: [Option<f64>; 2],
        gpu: &str,
        radiator: &str,
    ) {
        if !gpu.is_empty() && self.gpu != gpu {
            gpu.clone_into(&mut self.gpu);
            for field in METRICS
                .into_iter()
                .filter(|metric| metric.hardware_group() == Some(HardwareGroup::Gpu))
            {
                self.values[field as usize] = None;
            }
            self.watts[HardwareGroup::Gpu as usize] = None;
        }
        if !radiator.is_empty() && self.radiator != radiator {
            radiator.clone_into(&mut self.radiator);
            self.values[Metric::RadiatorFan as usize] = None;
        }
        for (peak, current) in self
            .values
            .iter_mut()
            .zip(values)
            .chain(self.watts.iter_mut().zip(watts))
        {
            if let Some(current) = current.filter(|value| value.is_finite() && *value >= 0.0) {
                *peak = Some(peak.map_or(current, |previous| previous.max(current)));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fps_requires_a_second_above_sixty_and_downgrades_at_the_thresholds() {
        let now = Instant::now();
        let mut fps = FpsLevel::default();
        fps.update(Some(60.0), now);
        assert_eq!(fps.level, Some(Level::Yellow));
        fps.update(Some(61.0), now + Duration::from_secs(1));
        assert_eq!(fps.level, Some(Level::Green));
        for (reading, expected) in [
            (Some(30.0), Some(Level::Yellow)),
            (Some(20.0), Some(Level::Orange)),
            (Some(19.9), Some(Level::Red)),
            (None, None),
        ] {
            fps.update(reading, now + Duration::from_secs(2));
            assert_eq!(fps.level, expected);
        }
    }

    #[test]
    fn changing_adapters_keeps_cpu_peaks_and_clears_gpu_peaks() {
        let mut peak = Peaks::default();
        let mut values = [None; METRICS.len()];
        values[Metric::Cpu as usize] = Some(90.0);
        values[Metric::Gpu as usize] = Some(99.0);
        peak.update(values, [Some(100.0), Some(200.0)], "gpu 1", "");
        values[Metric::Cpu as usize] = Some(40.0);
        values[Metric::Gpu as usize] = Some(20.0);
        peak.update(values, [Some(50.0), None], "gpu 2", "");
        assert_eq!(peak.values[Metric::Cpu as usize], Some(90.0));
        assert_eq!(peak.values[Metric::Gpu as usize], Some(20.0));
        assert_eq!(peak.watts, [Some(100.0), None]);
        assert_eq!(heat_level(Some(80.0), None), None);
        assert_eq!(heat_level(Some(80.0), Some(83.0)), Some(Level::Red));
        assert_eq!(heat_level(Some(80.0), Some(95.0)), Some(Level::Yellow));
    }
}
