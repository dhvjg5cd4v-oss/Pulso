use std::mem::{size_of, zeroed};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use windows_sys::Win32::Foundation::FILETIME;
use windows_sys::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
use windows_sys::Win32::System::Threading::GetSystemTimes;

#[derive(Default)]
pub struct SystemSensors {
    previous: Option<[u64; 3]>,
    pub cpu_percent: Option<f64>,
    pub ram_gib: Option<f64>,
}

impl SystemSensors {
    pub fn refresh(&mut self) {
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
                        self.cpu_percent =
                            Some(100.0 * total.saturating_sub(idle) as f64 / total as f64);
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

#[derive(Clone, Debug, Default)]
pub struct HardwareSensors {
    pub cpu_watts: Option<f64>,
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
    let fields: Vec<_> = line.splitn(6, '|').collect();
    let ["PULSO", cpu, gpu, power, memory, name] = fields.as_slice() else {
        return None;
    };
    let number = |text: &str| {
        text.parse::<f64>()
            .ok()
            .filter(|n| n.is_finite() && *n >= 0.0)
    };
    Some(HardwareSensors {
        cpu_watts: number(cpu),
        gpu_percent: number(gpu).filter(|n| *n <= 100.0),
        gpu_watts: number(power),
        vram_gib: number(memory).map(|mib| mib / 1024.0),
        gpu_name: (*name).to_owned(),
    })
}
