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
    GpuHotspot,
    VramTemperature,
    GpuClock,
    VramClock,
    GpuFan,
    CpuClock,
    RadiatorFan,
    GameRam,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HardwareGroup {
    Cpu,
    Gpu,
}

// Keep the metrics bitset wide enough for every card.
const _: () = assert!(METRICS.len() <= u16::BITS as usize);

pub const METRICS: [Metric; 16] = [
    Metric::Fps,
    Metric::Frame,
    Metric::Cpu,
    Metric::Gpu,
    Metric::Ram,
    Metric::Vram,
    Metric::CpuTemperature,
    Metric::GpuTemperature,
    Metric::GpuHotspot,
    Metric::VramTemperature,
    Metric::GpuClock,
    Metric::VramClock,
    Metric::GpuFan,
    Metric::CpuClock,
    Metric::RadiatorFan,
    Metric::GameRam,
];

impl Metric {
    #[cfg(windows)]
    pub fn thermal_slot(self) -> Option<usize> {
        match self {
            Self::CpuTemperature => Some(0),
            Self::GpuTemperature => Some(1),
            Self::GpuHotspot => Some(2),
            Self::VramTemperature => Some(3),
            _ => None,
        }
    }

    #[cfg(windows)]
    pub fn label(self) -> &'static str {
        match self {
            Self::Fps => "FPS",
            Self::Frame => "Tempo do frame",
            Self::Cpu => "Uso e potência da CPU",
            Self::Gpu => "Uso e potência da GPU",
            Self::Ram => "RAM do sistema",
            Self::GameRam => "RAM do jogo",
            Self::Vram => "VRAM",
            Self::CpuTemperature => "Temperatura da CPU",
            Self::GpuTemperature => "Temperatura da GPU",
            Self::GpuHotspot => "Hotspot da GPU",
            Self::VramTemperature => "Temperatura da VRAM",
            Self::GpuClock => "Clock da GPU",
            Self::VramClock => "Clock da VRAM",
            Self::GpuFan => "Ventoinhas da GPU",
            Self::CpuClock => "Frequência da CPU",
            Self::RadiatorFan => "Ventoinha do radiador",
        }
    }

    fn key(self) -> &'static str {
        match self {
            Self::Fps => "fps",
            Self::Frame => "frame",
            Self::Cpu => "cpu",
            Self::Gpu => "gpu",
            Self::Ram => "ram",
            Self::GameRam => "game-ram",
            Self::Vram => "vram",
            Self::CpuTemperature => "cpu-temp",
            Self::GpuTemperature => "gpu-temp",
            Self::GpuHotspot => "gpu-hotspot",
            Self::VramTemperature => "vram-temp",
            Self::GpuClock => "gpu-clock",
            Self::VramClock => "vram-clock",
            Self::GpuFan => "gpu-fan",
            Self::CpuClock => "cpu-clock",
            Self::RadiatorFan => "radiator-fan",
        }
    }

    pub fn hardware_group(self) -> Option<HardwareGroup> {
        match self {
            Self::Cpu
            | Self::CpuTemperature
            | Self::CpuClock
            | Self::RadiatorFan
            | Self::Ram
            | Self::GameRam => Some(HardwareGroup::Cpu),
            Self::Gpu
            | Self::Vram
            | Self::GpuTemperature
            | Self::GpuHotspot
            | Self::VramTemperature
            | Self::GpuClock
            | Self::VramClock
            | Self::GpuFan => Some(HardwareGroup::Gpu),
            _ => None,
        }
    }

    const fn bit(self) -> u16 {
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
            mask: 0b0011_1111 | Metric::GameRam.bit(),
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

    pub fn group_hardware(&mut self) -> bool {
        // Keep the location of the first card in each group and the order within it.
        let original = self.order;
        self.order.sort_by_key(|metric| {
            original
                .iter()
                .position(|&candidate| match metric.hardware_group() {
                    Some(group) => candidate.hardware_group() == Some(group),
                    None => candidate == *metric,
                })
                .expect("every metric is in the original order")
        });
        self.order != original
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

    #[test]
    fn upgrades_old_layouts_and_groups_hardware_without_changing_visibility() {
        let old = "fps,cpu,ram,gpu,cpu-temp,gpu-temp,vram,frame";
        let mut metrics = Metrics::decode(old);
        assert_eq!(metrics.order[8], Metric::GpuHotspot);
        assert!(!metrics.shows(Metric::GpuHotspot));
        metrics.toggle(Metric::GpuHotspot);
        assert!(metrics.group_hardware());
        assert_eq!(
            metrics.visible().collect::<Vec<_>>(),
            [
                Metric::Fps,
                Metric::Cpu,
                Metric::Ram,
                Metric::CpuTemperature,
                Metric::Gpu,
                Metric::GpuTemperature,
                Metric::Vram,
                Metric::GpuHotspot,
                Metric::Frame
            ]
        );
        assert!(!metrics.group_hardware());
        assert_eq!(Metrics::decode(&metrics.encode()), metrics);
    }
}
