#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Metric {
    Fps,
    Frame,
    Cpu,
    Gpu,
    Ram,
    Vram,
    CpuTemperature,
    GpuTemperature,
}

// Keep the metrics bitset wide enough for every card.
const _: () = assert!(METRICS.len() <= u16::BITS as usize);

pub const METRICS: [Metric; 8] = [
    Metric::Fps,
    Metric::Frame,
    Metric::Cpu,
    Metric::Gpu,
    Metric::Ram,
    Metric::Vram,
    Metric::CpuTemperature,
    Metric::GpuTemperature,
];

impl Metric {
    #[cfg(windows)]
    pub fn label(self) -> &'static str {
        match self {
            Self::Fps => "FPS",
            Self::Frame => "Tempo do frame",
            Self::Cpu => "Uso e potência da CPU",
            Self::Gpu => "Uso e potência da GPU",
            Self::Ram => "RAM",
            Self::Vram => "VRAM",
            Self::CpuTemperature => "Temperatura da CPU",
            Self::GpuTemperature => "Temperatura da GPU",
        }
    }

    fn key(self) -> &'static str {
        match self {
            Self::Fps => "fps",
            Self::Frame => "frame",
            Self::Cpu => "cpu",
            Self::Gpu => "gpu",
            Self::Ram => "ram",
            Self::Vram => "vram",
            Self::CpuTemperature => "cpu-temp",
            Self::GpuTemperature => "gpu-temp",
        }
    }

    fn bit(self) -> u16 {
        1 << self as u8
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Metrics {
    pub order: [Metric; METRICS.len()],
    mask: u16,
}

impl Default for Metrics {
    fn default() -> Self {
        Self {
            order: METRICS,
            mask: 0b0011_1111,
        }
    }
}

impl Metrics {
    pub fn shows(self, metric: Metric) -> bool {
        self.mask & metric.bit() != 0
    }

    pub fn visible(self) -> impl Iterator<Item = Metric> {
        self.order
            .into_iter()
            .filter(move |metric| self.shows(*metric))
    }

    pub fn count(self) -> usize {
        self.mask.count_ones() as usize
    }

    pub fn toggle(&mut self, metric: Metric) -> bool {
        if self.shows(metric) && self.count() == 1 {
            return false;
        }
        self.mask ^= metric.bit();
        true
    }

    pub fn encode(self) -> String {
        self.order
            .into_iter()
            .map(|metric| {
                let prefix = if self.shows(metric) { "" } else { "!" };
                format!("{prefix}{}", metric.key())
            })
            .collect::<Vec<_>>()
            .join(",")
    }

    pub fn decode(values: &str) -> Self {
        let mut order = METRICS;
        let mut used = 0;
        let mut visible = 0;
        let mut count = 0;
        for value in values.split(',') {
            let key = value.strip_prefix('!').unwrap_or(value);
            let Some(metric) = METRICS.into_iter().find(|metric| metric.key() == key) else {
                continue;
            };
            if used & metric.bit() != 0 {
                continue;
            }
            used |= metric.bit();
            if key == value {
                visible |= metric.bit();
            }
            order[count] = metric;
            count += 1;
        }
        for metric in METRICS
            .into_iter()
            .filter(|metric| used & metric.bit() == 0)
        {
            order[count] = metric;
            count += 1;
        }
        if visible == 0 {
            visible = order[0].bit();
        }
        Self {
            order,
            mask: visible,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn order_and_visibility_round_trip_without_losing_temperature_cards() {
        let mut metrics = Metrics::default();
        metrics.order.swap(0, 7);
        metrics.toggle(Metric::GpuTemperature);
        metrics.toggle(Metric::Ram);
        assert_eq!(Metrics::decode(&metrics.encode()), metrics);
        assert_eq!(metrics.visible().next(), Some(Metric::GpuTemperature));
    }

    #[test]
    fn malformed_configuration_cannot_create_duplicate_or_empty_cards() {
        let mut metrics = Metrics::decode("!fps,fps,unknown");
        assert_eq!(metrics.visible().collect::<Vec<_>>(), vec![Metric::Fps]);
        assert!(!metrics.toggle(Metric::Fps));
        assert_eq!(metrics.order, METRICS);
    }
}
