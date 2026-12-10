use std::mem::{size_of, size_of_val, zeroed};
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
use std::ptr::null_mut;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use windows_sys::Win32::Foundation::{ERROR_SUCCESS, FILETIME};
use windows_sys::Win32::System::ProcessStatus::{K32GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS};
use windows_sys::Win32::System::Registry::{HKEY_LOCAL_MACHINE, RRF_RT_REG_SZ, RegGetValueW};
use windows_sys::Win32::System::SystemInformation::{
    GetPhysicallyInstalledSystemMemory, GlobalMemoryStatusEx, MEMORYSTATUSEX,
};
use windows_sys::Win32::System::Threading::{
    GetSystemTimes, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_VM_READ,
};
use windows_sys::w;

const GIB: f64 = 1_073_741_824.0;

pub fn cpu_name() -> Option<String> {
    let mut name = [0u16; 256];
    let mut bytes = size_of_val(&name) as u32;
    let status = unsafe {
        RegGetValueW(
            HKEY_LOCAL_MACHINE,
            w!(r"HARDWARE\DESCRIPTION\System\CentralProcessor\0"),
            w!("ProcessorNameString"),
            RRF_RT_REG_SZ,
            null_mut(),
            name.as_mut_ptr().cast(),
            &mut bytes,
        )
    };
    if status != ERROR_SUCCESS {
        return None;
    }
    let len = name
        .iter()
        .position(|&character| character == 0)
        .unwrap_or(name.len());
    let name = String::from_utf16_lossy(&name[..len]);
    let label = name.split_whitespace().collect::<Vec<_>>().join(" ");
    (!label.is_empty()).then_some(label)
}

pub fn installed_ram_gib() -> Option<f64> {
    let mut kib = 0;
    (unsafe { GetPhysicallyInstalledSystemMemory(&mut kib) } != 0 && kib > 0)
        .then(|| kib as f64 / 1_048_576.0)
}

pub struct ProcessMemory {
    process: OwnedHandle,
    last_refresh: Option<Instant>,
    ram_gib: Option<f64>,
}

impl ProcessMemory {
    pub fn open(pid: u32) -> Option<Self> {
        let process =
            unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_VM_READ, 0, pid) };
        if process.is_null() {
            return None;
        }
        Some(Self {
            process: unsafe { OwnedHandle::from_raw_handle(process) },
            last_refresh: None,
            ram_gib: None,
        })
    }

    pub fn ram_gib(&mut self, now: Instant) -> Option<f64> {
        if self
            .last_refresh
            .is_none_or(|last| now.duration_since(last) >= Duration::from_secs(1))
        {
            let mut counters = PROCESS_MEMORY_COUNTERS::default();
            counters.cb = size_of::<PROCESS_MEMORY_COUNTERS>() as u32;
            let read = unsafe {
                K32GetProcessMemoryInfo(self.process.as_raw_handle(), &mut counters, counters.cb)
            };
            self.ram_gib = (read != 0).then(|| counters.WorkingSetSize as f64 / GIB);
            self.last_refresh = Some(now);
        }
        self.ram_gib
    }
}

#[derive(Default)]
pub struct SystemSensors {
    previous: Option<[u64; 3]>,
    last_refresh: Option<Instant>,
    pub cpu_percent: Option<f64>,
    pub ram_gib: Option<f64>,
    pub usable_ram_gib: Option<f64>,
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
            let read_memory = GlobalMemoryStatusEx(&mut memory) != 0;
            self.ram_gib = read_memory
                .then(|| memory.ullTotalPhys.saturating_sub(memory.ullAvailPhys) as f64 / GIB);
            self.usable_ram_gib = read_memory.then(|| memory.ullTotalPhys as f64 / GIB);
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
    pub cpu_temperature: Option<f64>,
    pub cpu_clock_mhz: Option<f64>,
    pub gpu_temperature: Option<f64>,
    pub gpu_hotspot: Option<f64>,
    pub vram_temperature: Option<f64>,
    pub gpu_clock_mhz: Option<f64>,
    pub vram_clock_mhz: Option<f64>,
    pub gpu_fan_rpm: Option<f64>,
    pub cpu_power_state: CpuPowerState,
    pub gpu_percent: Option<f64>,
    pub gpu_watts: Option<f64>,
    pub vram_gib: Option<f64>,
    pub vram_total_gib: Option<f64>,
    pub gpu_name: String,
    pub gpu_id: String,
    pub thermal_limits: [Option<f64>; 4],
    pub gpu_source: String,
    pub gpu_choices: Vec<(String, String)>,
    pub cooler_fans: Vec<FanSensor>,
    pub radiator_id: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct FanSensor {
    pub id: String,
    pub label: String,
    pub rpm: Option<f64>,
}

impl HardwareSensors {
    pub fn cooler_fan(&self, selected: &str) -> Option<&FanSensor> {
        let id = if selected.is_empty() {
            &self.radiator_id
        } else {
            selected
        };
        self.cooler_fans.iter().find(|fan| fan.id == id)
    }
}

pub type HardwareFeed = Arc<Mutex<Option<(Instant, HardwareSensors)>>>;

pub fn snapshot(feed: &HardwareFeed) -> Option<HardwareSensors> {
    let guard = feed.lock().ok()?;
    let (read_at, sensors) = guard.as_ref()?;
    (read_at.elapsed() <= Duration::from_secs(6)).then(|| sensors.clone())
}

pub fn parse_hardware(line: &str) -> Option<HardwareSensors> {
    let fields: Vec<_> = line.split('|').collect();
    let [
        protocol @ ("PULSO" | "PULSO2" | "PULSO3" | "PULSO4" | "PULSO5"),
        cpu,
        gpu,
        power,
        memory,
        name,
        state @ ..,
    ] = fields.as_slice()
    else {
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
    let choices_start = match *protocol {
        "PULSO5" => 18,
        "PULSO4" => 13,
        "PULSO3" => 10,
        "PULSO2" => 5,
        _ => 3,
    };
    let reading = |index: usize| {
        if index < choices_start {
            number(state.get(index).copied()?)
        } else {
            None
        }
    };
    let temperature = |index| reading(index).filter(|value| *value > 0.0 && *value <= 200.0);
    let choices = state.get(choices_start..).unwrap_or_default();
    let (gpus, fans, radiator_id) = if matches!(*protocol, "PULSO4" | "PULSO5") {
        let gpu_fields = state
            .get(choices_start - 1)?
            .parse::<usize>()
            .ok()?
            .checked_mul(2)?;
        let (gpus, fans) = choices.split_at_checked(gpu_fields)?;
        if fans.len() % 3 != 0 {
            return None;
        }
        (gpus, fans, state[11])
    } else {
        (choices, &[][..], "")
    };
    Some(HardwareSensors {
        cpu_temperature: temperature(3),
        cpu_clock_mhz: reading(10).filter(|clock| *clock > 0.0),
        gpu_temperature: temperature(4),
        gpu_hotspot: temperature(5),
        vram_temperature: temperature(6),
        gpu_clock_mhz: reading(7),
        vram_clock_mhz: reading(8),
        gpu_fan_rpm: reading(9),
        cpu_watts,
        cpu_power_state,
        gpu_percent: number(gpu).filter(|n| *n <= 100.0),
        gpu_watts: number(power),
        vram_gib: number(memory).map(|mib| mib / 1024.0),
        vram_total_gib: state
            .get(1)
            .and_then(|value| number(value))
            .filter(|mib| *mib > 0.0)
            .map(|mib| mib / 1024.0),
        gpu_name: (*name).to_owned(),
        gpu_id: if *protocol == "PULSO5" {
            state[16].to_owned()
        } else {
            String::new()
        },
        thermal_limits: if *protocol == "PULSO5" {
            std::array::from_fn(|index| {
                reading(12 + index).filter(|limit| (40.0..=150.0).contains(limit))
            })
        } else {
            [None; 4]
        },
        gpu_source: state.get(2).copied().unwrap_or_default().to_owned(),
        gpu_choices: gpus
            .chunks_exact(2)
            .map(|pair| (pair[0].to_owned(), pair[1].to_owned()))
            .collect(),
        cooler_fans: fans
            .chunks_exact(3)
            .filter(|fields| !fields[0].is_empty())
            .map(|fields| FanSensor {
                id: fields[0].to_owned(),
                label: fields[1].to_owned(),
                rpm: number(fields[2]),
            })
            .collect(),
        radiator_id: radiator_id.to_owned(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_resident_memory_from_a_windows_process() {
        let mut memory = ProcessMemory::open(std::process::id()).unwrap();
        assert!(memory.ram_gib(Instant::now()).is_some_and(|ram| ram > 0.0));
    }

    #[test]
    fn thermal_limits_belong_to_the_selected_adapter_and_sensor() {
        let reading = "PULSO5|43|52|89|4096|GPU|ready|8192|manual|61.5|54|76|70|2415|1250|900|5123|/fan/0|95|89|-|110|/gpu/0 PCI A|1|/gpu/0|GPU|/fan/0|Radiator Fan|1120";
        let sensors = parse_hardware(reading).unwrap();
        assert_eq!(
            sensors.thermal_limits,
            [Some(95.0), Some(89.0), None, Some(110.0)]
        );
        assert_eq!(sensors.gpu_id, "/gpu/0 PCI A");
        assert_eq!(
            sensors.gpu_choices,
            [("/gpu/0".to_owned(), "GPU".to_owned())]
        );
        assert_eq!(sensors.cooler_fan("").unwrap().rpm, Some(1120.0));
    }

    #[test]
    fn cpu_clock_and_cooler_inputs_preserve_adapter_choices_and_zero_rpm() {
        let readings = "PULSO4|-|52|89|4096|GPU|driver|8192|manual|61.5|54|76|-|2415|1250|0|5123|/fan/0|1|/gpu/0|GPU|/fan/0|Radiator Fan|0|/fan/1|CPU Fan|1320";
        let sensors = parse_hardware(readings).unwrap();
        assert_eq!(sensors.cpu_clock_mhz, Some(5123.0));
        assert_eq!(sensors.gpu_choices[0].0, "/gpu/0");
        assert_eq!(sensors.cooler_fan("").unwrap().rpm, Some(0.0));
        assert_eq!(sensors.cooler_fan("/fan/1").unwrap().rpm, Some(1320.0));
        assert!(sensors.cooler_fan("/missing").is_none());
        assert!(parse_hardware(readings.strip_suffix("|1320").unwrap()).is_none());
    }

    #[test]
    fn temperature_fields_keep_the_gpu_choices_aligned() {
        let sensors =
            parse_hardware("PULSO2|-|52|89|4096|GPU|driver|8192|game|61.5|54|/gpu/0|GPU").unwrap();
        assert_eq!(sensors.cpu_temperature, Some(61.5));
        assert_eq!(sensors.gpu_temperature, Some(54.0));
        assert_eq!(sensors.gpu_hotspot, None);
        assert_eq!(sensors.gpu_choices, vec![("/gpu/0".into(), "GPU".into())]);
    }

    #[test]
    fn newest_sensor_readings_keep_hotspot_separate_and_preserve_zero_rpm() {
        let sensors = parse_hardware("PULSO3|-|52|89|4096|GPU|driver|8192|manual|61.5|54|76|NaN|2415|1250|0|/gpu/0|GPU|/gpu/1|Other GPU").unwrap();
        assert_eq!(sensors.gpu_temperature, Some(54.0));
        assert_eq!(sensors.gpu_hotspot, Some(76.0));
        assert_eq!(sensors.vram_temperature, None);
        assert_eq!(sensors.gpu_clock_mhz, Some(2415.0));
        assert_eq!(sensors.vram_clock_mhz, Some(1250.0));
        assert_eq!(sensors.gpu_fan_rpm, Some(0.0));
        assert_eq!(
            sensors.gpu_choices[1],
            ("/gpu/1".into(), "Other GPU".into())
        );
    }

    #[test]
    fn zero_cpu_watts_is_unavailable_without_hiding_other_sensors() {
        let sensors = parse_hardware("PULSO|0|73|87|5017|GPU|driver").unwrap();
        assert_eq!(sensors.cpu_watts, None);
        assert_eq!(sensors.cpu_power_state, CpuPowerState::DriverMissing);
        assert_eq!(sensors.gpu_watts, Some(87.0));
        assert_eq!(sensors.vram_total_gib, None);

        let sensors = parse_hardware(
            "PULSO|39.7|73|87|4096|GPU|ready|12288|game|/gpu/0|GPU|/gpu/1|Other GPU",
        )
        .unwrap();
        assert_eq!(sensors.cpu_watts, Some(39.7));
        assert_eq!(sensors.cpu_power_state, CpuPowerState::Ready);
        assert_eq!(sensors.vram_gib, Some(4.0));
        assert_eq!(sensors.vram_total_gib, Some(12.0));
        assert_eq!(sensors.gpu_name, "GPU");
        assert_eq!(sensors.gpu_source, "game");
        assert_eq!(
            sensors.gpu_choices[1],
            ("/gpu/1".into(), "Other GPU".into())
        );
    }
}
