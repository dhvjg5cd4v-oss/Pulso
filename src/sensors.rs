use std::mem::{size_of, zeroed};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use windows_sys::Win32::Foundation::FILETIME;
use windows_sys::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
use windows_sys::Win32::System::Threading::GetSystemTimes;

#[derive(Default)]
pub struct SystemSensors {
    previous: Option<[u64; 3]>,
    last_refresh: Option<Instant>,
    pub cpu_percent: Option<f64>,
    pub ram_gib: Option<f64>,
}

impl SystemSensors {
    pub fn refresh(&mut self, now: Instant) {
        if self
            .last_refresh
            .is_some_and(|last| now.duration_since(last) < Duration::from_secs(1))
        {
            return;
        }
        self.last_refresh = Some(now);
        unsafe {
            let mut times: [FILETIME; 3] = zeroed();
            let [idle, kernel, user] = &mut times;
            if GetSystemTimes(idle, kernel, user) != 0 {
                let current =
                    times.map(|t| u64::from(t.dwHighDateTime) << 32 | u64::from(t.dwLowDateTime));
                if let Some(previous) = self.previous.replace(current) {
                    let [idle, kernel, user] =
                        std::array::from_fn(|i| current[i].saturating_sub(previous[i]));
                    let total = kernel + user;
                    if total != 0 {
                        let latest = 100.0 * total.saturating_sub(idle) as f64 / total as f64;
                        self.cpu_percent = Some(
                            self.cpu_percent
                                .map_or(latest, |previous| previous + 0.55 * (latest - previous)),
                        );
                    }
                }
            } else {
                self.cpu_percent = None;
                self.previous = None;
            }

            let mut memory = MEMORYSTATUSEX {
                dwLength: size_of::<MEMORYSTATUSEX>() as u32,
                ..zeroed()
            };
            self.ram_gib = (GlobalMemoryStatusEx(&mut memory) != 0).then(|| {
                memory.ullTotalPhys.saturating_sub(memory.ullAvailPhys) as f64 / 1_073_741_824.0
            });
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum CpuPowerState {
    #[default]
    Unknown,
    Ready,
    DriverMissing,
    NeedsAdministrator,
    Unavailable,
}

#[derive(Clone, Debug, Default)]
pub struct HardwareSensors {
    pub cpu_watts: Option<f64>,
    pub cpu_power_state: CpuPowerState,
    pub gpu_percent: Option<f64>,
    pub gpu_watts: Option<f64>,
    pub vram_gib: Option<f64>,
    pub gpu_name: String,
}

pub type HardwareFeed = Arc<Mutex<Option<(Instant, HardwareSensors)>>>;

pub fn snapshot(feed: &HardwareFeed) -> Option<HardwareSensors> {
    let guard = feed.lock().ok()?;
    let (read_at, sensors) = guard.as_ref()?;
    (read_at.elapsed() <= Duration::from_secs(4)).then(|| sensors.clone())
}

pub fn parse_hardware(line: &str) -> Option<HardwareSensors> {
    let fields: Vec<_> = line.split('|').collect();
    let ["PULSO", cpu, gpu, power, memory, name, state @ ..] = fields.as_slice() else {
        return None;
    };
    let number = |text: &str| {
        text.parse::<f64>()
            .ok()
            .filter(|n| n.is_finite() && *n >= 0.0)
    };
    let cpu_watts = number(cpu).filter(|watts| *watts > 0.0);
    let cpu_power_state = if cpu_watts.is_some() {
        CpuPowerState::Ready
    } else {
        match state.first().copied() {
            Some("driver") => CpuPowerState::DriverMissing,
            Some("admin") => CpuPowerState::NeedsAdministrator,
            _ => CpuPowerState::Unavailable,
        }
    };
    Some(HardwareSensors {
        cpu_watts,
        cpu_power_state,
        gpu_percent: number(gpu).filter(|n| *n <= 100.0),
        gpu_watts: number(power),
        vram_gib: number(memory).map(|mib| mib / 1024.0),
        gpu_name: (*name).to_owned(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn zero_cpu_watts_is_unavailable_without_hiding_other_sensors() {
        let sensors = parse_hardware("PULSO|0|73|87|5017|GPU|driver").unwrap();
        assert_eq!(sensors.cpu_watts, None);
        assert_eq!(sensors.cpu_power_state, CpuPowerState::DriverMissing);
        assert_eq!(sensors.gpu_watts, Some(87.0));

        let sensors = parse_hardware("PULSO|39.7|73|87|5017|GPU|ready").unwrap();
        assert_eq!(sensors.cpu_watts, Some(39.7));
        assert_eq!(sensors.cpu_power_state, CpuPowerState::Ready);
    }
}
