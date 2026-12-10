use std::collections::BTreeMap;
use std::fs;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Instant;

#[derive(Clone, Default)]
pub struct Temperature {
    pub value: Option<f64>,
    pub limit: Option<f64>,
}

#[derive(Clone, Default)]
pub struct Gpu {
    pub pci: String,
    pub name: String,
    pub usage: Option<f64>,
    pub watts: Option<f64>,
    pub clock_mhz: Option<f64>,
    pub memory_clock_mhz: Option<f64>,
    pub vram_gib: Option<f64>,
    pub vram_total_gib: Option<f64>,
    pub temperature: Temperature,
    pub hotspot: Temperature,
    pub memory_temperature: Temperature,
    pub fan_rpm: Option<f64>,
    pub fan_percent: Option<f64>,
}

#[derive(Clone)]
pub struct Fan {
    pub id: String,
    pub name: String,
    pub rpm: f64,
    pub radiator: bool,
}

#[derive(Clone, Default)]
pub struct Snapshot {
    pub cpu_name: String,
    pub cpu_usage: Option<f64>,
    pub cpu_watts: Option<f64>,
    pub cpu_clock_mhz: Option<f64>,
    pub cpu_temperature: Temperature,
    pub ram_gib: Option<f64>,
    pub ram_total_gib: Option<f64>,
    pub fans: Vec<Fan>,
    pub gpus: Vec<Gpu>,
}

pub struct Sampler {
    procfs: PathBuf,
    sysfs: PathBuf,
    last_cpu: Option<(u64, u64)>,
    energy: BTreeMap<PathBuf, (f64, Instant)>,
    nvidia_tool: Option<PathBuf>,
}

impl Sampler {
    pub fn new() -> Self {
        Self {
            procfs: "/proc".into(),
            sysfs: "/sys".into(),
            last_cpu: None,
            energy: BTreeMap::new(),
            nvidia_tool: crate::linux::find_executable("nvidia-smi"),
        }
    }

    pub fn sample(&mut self) -> Snapshot {
        let cpuinfo = read(self.procfs.join("cpuinfo")).unwrap_or_default();
        let cpu_name = cpuinfo
            .lines()
            .filter_map(|line| line.split_once(':'))
            .find(|(key, _)| matches!(key.trim(), "model name" | "Hardware"))
            .map_or("CPU", |(_, name)| name.trim())
            .to_owned();
        let counters = read(self.procfs.join("stat")).and_then(|stat| cpu_counters(&stat));
        let cpu_usage = counters
            .zip(self.last_cpu)
            .and_then(|(new, old)| cpu_usage(new, old));
        self.last_cpu = counters;
        let (ram_gib, ram_total_gib) = read(self.procfs.join("meminfo"))
            .and_then(|text| memory(&text))
            .map_or((None, None), |(used, total)| (Some(used), Some(total)));
        let clock = read_max_clock(&self.sysfs).or_else(|| {
            cpuinfo
                .lines()
                .filter_map(|line| line.split_once(':'))
                .filter(|(key, _)| key.trim() == "cpu MHz")
                .filter_map(|(_, value)| number(value))
                .max_by(f64::total_cmp)
        });
        let mut cpu_temperature = Temperature::default();
        let mut fans = Vec::new();
        for hw in entries(self.sysfs.join("class/hwmon")) {
            let name = read(hw.join("name")).unwrap_or_default();
            if matches!(
                name.as_str(),
                "coretemp" | "k10temp" | "zenpower" | "cpu_thermal"
            ) {
                let t = temperature(&hw, &["tdie", "tctl", "package id 0"], true);
                if t.value > cpu_temperature.value {
                    cpu_temperature = t;
                }
            }
            if matches!(
                name.as_str(),
                "amdgpu" | "nvidia" | "nouveau" | "i915" | "xe"
            ) {
                continue;
            }
            let chip = fs::canonicalize(hw.join("device")).unwrap_or_else(|_| hw.clone());
            for path in entries(&hw) {
                let Some(channel) = path
                    .file_name()
                    .and_then(|file| file.to_str())
                    .and_then(|file| file.strip_suffix("_input"))
                    .filter(|channel| {
                        channel
                            .strip_prefix("fan")
                            .is_some_and(|id| id.parse::<u32>().is_ok())
                    })
                else {
                    continue;
                };
                let label =
                    read(hw.join(format!("{channel}_label"))).unwrap_or_else(|| channel.to_owned());
                let lower = label.to_ascii_lowercase();
                if lower.contains("pump") || lower.contains("bomba") {
                    continue;
                }
                if let Some(rpm) = read_number(&path) {
                    fans.push(Fan {
                        id: format!("{}/{channel}", chip.display()),
                        name: format!("{label} · {name}"),
                        rpm,
                        radiator: lower.contains("radiator"),
                    });
                }
            }
        }
        let cpu_watts = self.cpu_watts(Instant::now());
        let mut gpus = read_gpus(&self.sysfs);
        if let Some(tool) = &self.nvidia_tool
            && gpus.iter().any(|gpu| gpu.name.starts_with("NVIDIA"))
        {
            merge_nvidia(&mut gpus, tool);
        }
        Snapshot {
            cpu_name,
            cpu_usage,
            cpu_watts,
            cpu_clock_mhz: clock,
            cpu_temperature,
            ram_gib,
            ram_total_gib,
            fans,
            gpus,
        }
    }

    fn cpu_watts(&mut self, now: Instant) -> Option<f64> {
        let mut current = BTreeMap::new();
        let mut watts = 0.0;
        let mut packages = 0;
        let mut measured = 0;
        for package in entries(self.sysfs.join("class/powercap")) {
            if !read(package.join("name")).is_some_and(|name| name.starts_with("package-")) {
                continue;
            }
            packages += 1;
            let Some(energy) = read_number(package.join("energy_uj")) else {
                continue;
            };
            if let Some(&(old, then)) = self.energy.get(&package) {
                let elapsed = now.duration_since(then).as_secs_f64();
                let range = read_number(package.join("max_energy_range_uj"));
                if let Some(value) = package_power(old, energy, range, elapsed) {
                    watts += value;
                    measured += 1;
                }
            }
            current.insert(package, (energy, now));
        }
        self.energy = current;
        (measured > 0 && measured == packages).then_some(watts)
    }
}

pub fn read(path: impl AsRef<Path>) -> Option<String> {
    fs::read_to_string(path)
        .ok()
        .map(|value| value.trim().to_owned())
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GameProcess {
    pub pid: u32,
    pub name: String,
    started: u64,
}

impl GameProcess {
    pub fn ram_gib(&self) -> Option<f64> {
        let path = Path::new("/proc").join(self.pid.to_string());
        if process_start(&read(path.join("stat"))?)? != self.started {
            return None;
        }
        let ram = resident_memory(&read(path.join("status"))?)?;
        (process_start(&read(path.join("stat"))?)? == self.started).then_some(ram)
    }
}

pub fn game_processes() -> Vec<GameProcess> {
    let Ok(own_status) = fs::metadata("/proc/self") else {
        return Vec::new();
    };
    let mut processes = entries("/proc")
        .into_iter()
        .filter_map(|path| {
            let pid = path.file_name()?.to_str()?.parse::<u32>().ok()?;
            if pid == std::process::id() || fs::metadata(&path).ok()?.uid() != own_status.uid() {
                return None;
            }
            let started = process_start(&read(path.join("stat"))?)?;
            let name = read(path.join("comm"))?;
            let ram = resident_memory(&read(path.join("status"))?)?;
            (ram > 0.0).then_some((ram, GameProcess { pid, name, started }))
        })
        .collect::<Vec<_>>();
    processes.sort_unstable_by(|left, right| {
        right
            .0
            .total_cmp(&left.0)
            .then(left.1.pid.cmp(&right.1.pid))
    });
    processes.into_iter().map(|(_, process)| process).collect()
}

fn process_start(stat: &str) -> Option<u64> {
    // The process name can contain spaces and parentheses. Field 22 follows it.
    stat.rsplit_once(") ")?
        .1
        .split_whitespace()
        .nth(19)?
        .parse()
        .ok()
}

fn resident_memory(status: &str) -> Option<f64> {
    status.lines().find_map(|line| {
        let kib = line.strip_prefix("VmRSS:")?.split_whitespace().next()?;
        number(kib).map(|value| value / 1_048_576.0)
    })
}

fn number(value: &str) -> Option<f64> {
    value
        .trim()
        .parse::<f64>()
        .ok()
        .filter(|number| number.is_finite() && *number >= 0.0)
}

fn read_number(path: impl AsRef<Path>) -> Option<f64> {
    read(path).and_then(|text| number(&text))
}

fn entries(path: impl AsRef<Path>) -> Vec<PathBuf> {
    let mut paths = fs::read_dir(path)
        .into_iter()
        .flatten()
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .collect::<Vec<_>>();
    paths.sort_unstable();
    paths
}

fn cpu_counters(stat: &str) -> Option<(u64, u64)> {
    let values = stat
        .lines()
        .find_map(|line| line.strip_prefix("cpu "))?
        .split_whitespace()
        .take(8)
        .map(str::parse)
        .collect::<Result<Vec<u64>, _>>()
        .ok()?;
    Some((
        values.iter().sum(),
        values.get(3)? + values.get(4).copied().unwrap_or(0),
    ))
}

fn cpu_usage(new: (u64, u64), old: (u64, u64)) -> Option<f64> {
    let total = new.0.checked_sub(old.0)?;
    let idle = new.1.checked_sub(old.1)?;
    (total > 0).then(|| total.saturating_sub(idle) as f64 / total as f64 * 100.0)
}

fn memory(text: &str) -> Option<(f64, f64)> {
    let kib = |name| {
        text.lines()
            .find_map(|line| line.strip_prefix(name))
            .and_then(|line| line.split_whitespace().next())
            .and_then(number)
    };
    let total = kib("MemTotal:")?;
    let available = kib("MemAvailable:")?;
    Some((
        (total - available).max(0.0) / 1_048_576.0,
        total / 1_048_576.0,
    ))
}

fn package_power(old: f64, new: f64, range: Option<f64>, elapsed: f64) -> Option<f64> {
    let change = if new >= old {
        new - old
    } else {
        range? - old + new
    };
    (elapsed > 0.0 && change >= 0.0).then(|| change / elapsed / 1_000_000.0)
}

fn read_max_clock(sys: &Path) -> Option<f64> {
    entries(sys.join("devices/system/cpu/cpufreq"))
        .into_iter()
        .filter_map(|policy| read_number(policy.join("scaling_cur_freq")))
        .max_by(f64::total_cmp)
        .map(|khz| khz / 1000.0)
}

fn temperature(hw: &Path, labels: &[&str], accept_unlabelled: bool) -> Temperature {
    let mut closest = None;
    for path in entries(hw) {
        let Some(channel) = path
            .file_name()
            .and_then(|file| file.to_str())
            .and_then(|file| file.strip_suffix("_input"))
            .filter(|channel| channel.starts_with("temp"))
        else {
            continue;
        };
        let label = read(hw.join(format!("{channel}_label")))
            .unwrap_or_default()
            .to_ascii_lowercase();
        let rank = labels.iter().position(|text| label.starts_with(text));
        if rank.is_none() && !(accept_unlabelled && label.is_empty() && channel == "temp1") {
            continue;
        }
        let rank = rank.unwrap_or(labels.len());
        let Some(value) = read_number(&path).map(|mc| mc / 1000.0) else {
            continue;
        };
        let limit = read_number(hw.join(format!("{channel}_crit")))
            .map(|mc| mc / 1000.0)
            .filter(|c| (40.0..=150.0).contains(c));
        if closest
            .as_ref()
            .is_none_or(|&(previous, _)| rank < previous)
        {
            closest = Some((
                rank,
                Temperature {
                    value: Some(value),
                    limit,
                },
            ));
        }
    }
    closest.map_or_else(Temperature::default, |(_, metrics)| metrics)
}

pub fn pci_id(value: &str) -> Option<String> {
    let (domain, rest) = value.trim().split_once(':')?;
    let (bus, slot) = rest.split_once(':')?;
    let (slot, function) = slot.split_once('.')?;
    if bus.len() != 2 || slot.len() != 2 || function.len() != 1 || !matches!(domain.len(), 4 | 8) {
        return None;
    }
    let domain = u16::from_str_radix(domain, 16).ok()?;
    let bus = u8::from_str_radix(bus, 16).ok()?;
    let slot = u8::from_str_radix(slot, 16)
        .ok()
        .filter(|&slot| slot <= 31)?;
    let function = u8::from_str_radix(function, 16)
        .ok()
        .filter(|&function| function <= 7)?;
    Some(format!("{domain:04x}:{bus:02x}:{slot:02x}.{function}"))
}

fn read_gpus(sys: &Path) -> Vec<Gpu> {
    entries(sys.join("class/drm"))
        .into_iter()
        .filter_map(|card| {
            let name = card.file_name()?.to_str()?.strip_prefix("card")?;
            name.parse::<u32>().ok()?;
            let dev = card.join("device");
            let device_path = fs::canonicalize(&dev).ok()?;
            let pci = pci_id(device_path.file_name()?.to_str()?)?;
            let vendor = match read(dev.join("vendor"))?.as_str() {
                "0x1002" => "AMD",
                "0x10de" => "NVIDIA",
                "0x8086" => "Intel",
                _ => "GPU",
            };
            let pci_name = read(dev.join("device")).unwrap_or_default();
            let hw = entries(dev.join("hwmon"))
                .into_iter()
                .next()
                .unwrap_or_else(|| dev.clone());
            Some(Gpu {
                pci,
                name: read(dev.join("product_name"))
                    .filter(|name| !name.is_empty() && name != "N/A")
                    .unwrap_or_else(|| format!("{vendor} {pci_name}")),
                usage: read_number(dev.join("gpu_busy_percent")).filter(|value| *value <= 100.0),
                vram_gib: read_number(dev.join("mem_info_vram_used"))
                    .map(|bytes| bytes / 1_073_741_824.0),
                vram_total_gib: read_number(dev.join("mem_info_vram_total"))
                    .map(|bytes| bytes / 1_073_741_824.0),
                temperature: temperature(&hw, &["edge", "gpu", "package"], true),
                hotspot: temperature(&hw, &["junction", "hotspot"], false),
                memory_temperature: temperature(&hw, &["mem", "vram"], false),
                watts: read_number(hw.join("power1_average"))
                    .or_else(|| read_number(hw.join("power1_input")))
                    .map(|uw| uw / 1_000_000.0),
                clock_mhz: read_number(hw.join("freq1_input")).map(|hz| hz / 1_000_000.0),
                memory_clock_mhz: read_number(hw.join("freq2_input")).map(|hz| hz / 1_000_000.0),
                fan_rpm: read_number(hw.join("fan1_input")),
                ..Gpu::default()
            })
        })
        .collect()
}

fn merge_nvidia(gpus: &mut [Gpu], tool: &Path) {
    let Ok(output) = Command::new("timeout").arg("2s").arg(tool).args([
            "--query-gpu=pci.bus_id,name,utilization.gpu,power.draw,clocks.current.graphics,clocks.current.memory,memory.used,memory.total,temperature.gpu,fan.speed",
        "--format=csv,noheader,nounits",
    ]).output() else { return; };
    if !output.status.success() {
        return;
    }
    let mut reader = csv::ReaderBuilder::new()
        .has_headers(false)
        .from_reader(output.stdout.as_slice());
    for row in reader.records().filter_map(Result::ok) {
        let Some(pci) = row.get(0).and_then(pci_id) else {
            continue;
        };
        let Some(gpu) = gpus.iter_mut().find(|gpu| gpu.pci == pci) else {
            continue;
        };
        let numeric = |index| row.get(index).and_then(number);
        if let Some(name) = row.get(1) {
            gpu.name = name.trim().to_owned();
        }
        gpu.usage = numeric(2).or(gpu.usage);
        gpu.watts = numeric(3).or(gpu.watts);
        gpu.clock_mhz = numeric(4).or(gpu.clock_mhz);
        gpu.memory_clock_mhz = numeric(5).or(gpu.memory_clock_mhz);
        gpu.vram_gib = numeric(6).map(|mib| mib / 1024.0).or(gpu.vram_gib);
        gpu.vram_total_gib = numeric(7).map(|mib| mib / 1024.0).or(gpu.vram_total_gib);
        gpu.temperature.value = numeric(8).or(gpu.temperature.value);
        gpu.fan_percent = numeric(9).filter(|value| *value <= 100.0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cpu_deltas_do_not_double_count_guest_time_and_ram_uses_available() {
        let before = cpu_counters("cpu  10 1 5 70 10 1 2 1 7 0").unwrap();
        let after = cpu_counters("cpu  23 3 10 145 15 1 2 1 20 0").unwrap();
        assert_eq!(cpu_usage(after, before), Some(20.0));
        assert_eq!(cpu_usage(before, after), None);
        assert_eq!(
            memory("MemTotal: 4194304 kB\nMemFree: 123 kB\nMemAvailable: 1048576 kB"),
            Some((3.0, 4.0))
        );
    }

    #[test]
    fn reads_resident_memory_and_identifies_processes_by_start_time() {
        let fields = ["S"; 19].join(" ");
        assert_eq!(
            process_start(&format!("42 (game) (demo)) {fields} 987 0")),
            Some(987)
        );
        assert_eq!(
            resident_memory("VmSize: 8388608 kB\nVmRSS: 2097152 kB\n"),
            Some(2.0)
        );
        assert_eq!(resident_memory("VmSize: 8388608 kB\n"), None);
    }

    #[test]
    fn power_counter_wrap_and_pci_normalization() {
        assert_eq!(package_power(9e6, 2e6, Some(10e6), 0.25), Some(12.0));
        assert_eq!(package_power(9e6, 2e6, None, 0.25), None);
        assert_eq!(pci_id("00000000:2A:00.0").as_deref(), Some("0000:2a:00.0"));
        assert_eq!(pci_id("0000:01:00.0\ngpu_stats=0"), None);
    }
}
