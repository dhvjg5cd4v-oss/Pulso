use crate::linux_sensors::{Sampler, pci_id, read};
use std::env;
use std::ffi::OsString;
use std::fs;
use std::io;
use std::os::unix::{fs::PermissionsExt, process::CommandExt};
use std::path::{Path, PathBuf};
use std::process::Command;

pub const POSITIONS: [(&str, &str); 4] = [
    ("Superior direito", "top-right"),
    ("Superior esquerdo", "top-left"),
    ("Inferior direito", "bottom-right"),
    ("Inferior esquerdo", "bottom-left"),
];

#[derive(Clone, PartialEq)]
pub struct Settings {
    pub position: usize,
    pub temperatures: bool,
    pub clocks: bool,
    pub power: bool,
    pub system_ram: bool,
    pub game_ram: bool,
    pub vram: bool,
    pub fans: bool,
    pub graphs: bool,
    pub show_peaks: bool,
    pub compact: bool,
    pub gpu: String,
    pub cooler: String,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            position: 0,
            temperatures: true,
            clocks: true,
            power: true,
            system_ram: true,
            game_ram: true,
            vram: true,
            fans: true,
            graphs: false,
            show_peaks: true,
            compact: false,
            gpu: String::new(),
            cooler: String::new(),
        }
    }
}

impl Settings {
    fn decode(text: &str) -> Self {
        let mut settings = Self::default();
        let entries = text.lines().filter_map(|line| line.split_once('='));
        if let Some((_, value)) = entries.clone().filter(|(key, _)| *key == "memory").last() {
            settings.system_ram = value == "1";
            settings.game_ram = value == "1";
            settings.vram = value == "1";
        }
        for (key, value) in entries {
            let enabled = value == "1";
            match key {
                "position" => {
                    settings.position = POSITIONS
                        .iter()
                        .position(|(_, position)| *position == value)
                        .unwrap_or(0)
                }
                "temperatures" => settings.temperatures = enabled,
                "clocks" => settings.clocks = enabled,
                "power" => settings.power = enabled,
                "system_ram" => settings.system_ram = enabled,
                "game_ram" => settings.game_ram = enabled,
                "vram" => settings.vram = enabled,
                "fans" => settings.fans = enabled,
                "graphs" => settings.graphs = enabled,
                "show_peaks" => settings.show_peaks = enabled,
                "compact" => settings.compact = enabled,
                "gpu" => settings.gpu = pci_id(value).unwrap_or_default(),
                "cooler" => value.clone_into(&mut settings.cooler),
                _ => {}
            }
        }
        settings
    }

    pub fn save(&self, paths: &Paths) -> io::Result<()> {
        let settings = format!(
            "position={}\ntemperatures={}\nclocks={}\npower={}\nsystem_ram={}\ngame_ram={}\nvram={}\nfans={}\ngraphs={}\nshow_peaks={}\ncompact={}\ngpu={}\ncooler={}\n",
            POSITIONS[self.position].1,
            u8::from(self.temperatures),
            u8::from(self.clocks),
            u8::from(self.power),
            u8::from(self.system_ram),
            u8::from(self.game_ram),
            u8::from(self.vram),
            u8::from(self.fans),
            u8::from(self.graphs),
            u8::from(self.show_peaks),
            u8::from(self.compact),
            self.gpu,
            self.cooler
        );
        self.write_hud(paths)?;
        write(&paths.settings, &settings)
    }

    fn write_hud(&self, paths: &Paths) -> io::Result<()> {
        fs::create_dir_all(&paths.benchmarks)?;
        write(&paths.hud, &self.hud_config(&paths.benchmarks))
    }

    fn hud_config(&self, benchmarks: &Path) -> String {
        let mut lines = vec![
            "# Gerado pelo Pulso",
            "legacy_layout=0",
            "fps",
            "frametime",
            "engine_version",
            "fps_color_change",
            "fps_value=30,60",
            "fps_color=FF798C,FFDE79,7DE79A",
            "gpu_stats",
            "cpu_stats",
            "gpu_name",
            "cpu_color=9ACDFF",
            "ram_color=9ACDFF",
            "gpu_color=FFCF8B",
            "vram_color=FFCF8B",
            "text_color=EDF2F7",
            "background_color=12161D",
            "background_alpha=0.90",
            "round_corners=8",
            "toggle_hud=Shift_R+F12",
            "toggle_logging=Shift_L+F2",
            "log_interval=100",
            "permit_upload=0",
        ];
        if self.temperatures {
            lines.extend(["cpu_temp", "gpu_temp", "gpu_junction_temp"]);
            if self.vram {
                lines.push("gpu_mem_temp");
            }
        }
        if self.clocks {
            lines.extend(["cpu_mhz", "gpu_core_clock"]);
            if self.vram {
                lines.push("gpu_mem_clock");
            }
        }
        if self.power {
            lines.extend(["cpu_power", "gpu_power"]);
        }
        if self.system_ram {
            lines.push("ram");
        }
        if self.game_ram {
            lines.push("procmem");
        }
        if self.vram {
            lines.push("vram");
        }
        if self.fans {
            lines.push("gpu_fan");
        }
        if self.compact {
            lines.push("hud_compact");
        }
        if self.graphs {
            lines.extend(["frame_timing", "graphs=cpu_load,gpu_load"]);
        } else {
            lines.push("frame_timing=0");
        }
        let mut config = lines.join("\n");
        config.push_str(&format!("\nposition={}\n", POSITIONS[self.position].1));
        if let Some(pci) = pci_id(&self.gpu) {
            config.push_str(&format!("pci_dev={pci}\n"));
        }
        if let Some(path) = benchmarks
            .to_str()
            .filter(|path| !path.contains(['\r', '\n', '#', ',']))
        {
            config.push_str(&format!("output_folder={path}\n"));
        }
        config
    }
}

pub struct Paths {
    settings: PathBuf,
    pub hud: PathBuf,
    pub benchmarks: PathBuf,
}

impl Paths {
    fn new() -> io::Result<Self> {
        let directory = |variable, default: &str| {
            env::var_os(variable)
                .map(PathBuf::from)
                .filter(|path| path.is_absolute())
                .or_else(|| {
                    env::var_os("HOME")
                        .map(PathBuf::from)
                        .filter(|path| path.is_absolute())
                        .map(|home| home.join(default))
                })
                .ok_or_else(|| {
                    io::Error::new(io::ErrorKind::NotFound, "pasta pessoal indisponível")
                })
        };
        let config = directory("XDG_CONFIG_HOME", ".config")?.join("pulso");
        let benchmarks = directory("XDG_DATA_HOME", ".local/share")?.join("pulso/benchmarks");
        Ok(Self {
            settings: config.join("settings.ini"),
            hud: config.join("MangoHud.conf"),
            benchmarks,
        })
    }
}

fn write(path: &Path, contents: &str) -> io::Result<()> {
    fs::create_dir_all(path.parent().ok_or(io::ErrorKind::InvalidInput)?)?;
    let temporary = path.with_extension(format!("{}.tmp", std::process::id()));
    let result = fs::write(&temporary, contents).and_then(|()| fs::rename(&temporary, path));
    if result.is_err() {
        let _ = fs::remove_file(temporary);
    }
    result
}

pub fn find_executable(name: &str) -> Option<PathBuf> {
    env::split_paths(&env::var_os("PATH")?)
        .map(|path| path.join(name))
        .find(|file| {
            fs::metadata(file)
                .is_ok_and(|meta| meta.is_file() && meta.permissions().mode() & 0o111 != 0)
        })
}

pub fn launch_option(vulkan: bool) -> String {
    let api = if vulkan { " --vulkan" } else { "" };
    env::current_exe()
        .ok()
        .filter(|path| path.to_str().is_some())
        .map_or_else(
            || format!("pulso run{api} -- %command%"),
            |path| {
                format!(
                    "'{}' run{api} -- %command%",
                    path.to_string_lossy().replace('\'', "'\\''")
                )
            },
        )
}

fn launch_game(
    mut args: impl Iterator<Item = OsString>,
    paths: &Paths,
    settings: &Settings,
) -> io::Error {
    let mut first = args.next();
    let vulkan = first
        .as_deref()
        .is_some_and(|argument| argument == "--vulkan");
    if vulkan {
        first = args.next();
    }
    let Some(program) = first else {
        return io::Error::new(
            io::ErrorKind::InvalidInput,
            "use pulso run [--vulkan] -- JOGO [ARGUMENTOS]",
        );
    };
    let program = if program == "--" {
        let Some(program) = args.next() else {
            return io::Error::new(
                io::ErrorKind::InvalidInput,
                "informe o executável do jogo após --",
            );
        };
        program
    } else {
        program
    };
    // MangoHud parses initial options itself, so pass a path for executable names starting with '-'.
    if program.as_encoded_bytes().starts_with(b"-") {
        return io::Error::new(
            io::ErrorKind::InvalidInput,
            "use um caminho relativo ou absoluto para o executável do jogo",
        );
    }
    let Some(mangohud) = find_executable("mangohud") else {
        return io::Error::new(
            io::ErrorKind::NotFound,
            "MangoHud indisponível. No CachyOS, instale com sudo pacman -S mangohud.",
        );
    };
    if let Err(error) = settings.write_hud(paths) {
        return error;
    }
    let mut command = if vulkan {
        // Vulkan uses MangoHud's implicit layer. Loading its OpenGL hook can interfere with Wayland clients.
        let mut command = Command::new(program);
        command.env("MANGOHUD", "1");
        command
    } else {
        let mut command = Command::new(mangohud);
        command.arg(program);
        command
    };
    command
        .args(args)
        .env("MANGOHUD_CONFIGFILE", &paths.hud)
        .env_remove("MANGOHUD_CONFIG")
        .exec()
}

pub fn run() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = env::args_os().skip(1);
    let mode = args.next();
    if matches!(
        mode.as_deref().and_then(|mode| mode.to_str()),
        Some("--help" | "-h")
    ) {
        println!(
            "Pulso {}\n\n  pulso                        painel de sensores\n  pulso --demo                 painel com dados simulados\n  pulso run --vulkan -- JOGO   overlay para Vulkan e Proton\n  pulso run -- JOGO            overlay para OpenGL\n  pulso status                 ler sensores no terminal\n  pulso --version              versão instalada",
            env!("CARGO_PKG_VERSION")
        );
        return Ok(());
    }
    if mode
        .as_deref()
        .is_some_and(|mode| mode == "--version" || mode == "-V")
    {
        println!("Pulso {}", env!("CARGO_PKG_VERSION"));
        return Ok(());
    }
    let paths = Paths::new()?;
    let settings = Settings::decode(&read(&paths.settings).unwrap_or_default());
    match mode.as_deref().and_then(|mode| mode.to_str()) {
        Some("run") => Err(launch_game(args, &paths, &settings).into()),
        Some("status") => {
            let mut sampler = Sampler::new();
            sampler.sample();
            std::thread::sleep(std::time::Duration::from_millis(350));
            let sensors = sampler.sample();
            println!(
                "{} · {} · {} · {}",
                sensors.cpu_name,
                crate::linux_ui::reading(sensors.cpu_usage, 0, "%"),
                crate::linux_ui::reading(sensors.cpu_temperature.value, 0, " °C"),
                crate::linux_ui::reading(sensors.cpu_watts, 1, " W")
            );
            println!(
                "RAM {} / {}",
                crate::linux_ui::reading(sensors.ram_gib, 1, " GiB"),
                crate::linux_ui::reading(sensors.ram_total_gib, 1, " GiB")
            );
            for gpu in sensors.gpus {
                println!(
                    "{} ({}) · {} · {}",
                    gpu.name,
                    gpu.pci,
                    crate::linux_ui::reading(gpu.usage, 0, "%"),
                    crate::linux_ui::reading(gpu.temperature.value, 0, " °C")
                );
            }
            Ok(())
        }
        Some("--demo") => crate::linux_ui::run(settings, paths, true),
        None if mode.is_none() => crate::linux_ui::run(settings, paths, false),
        _ => Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "argumento desconhecido. Use pulso --help.",
        )
        .into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn generated_profile_keeps_desktop_and_overlay_options_distinct() {
        let settings = Settings::decode(
            "gpu=00000000:09:00.0\ncooler=/sys/fan1\ngraphs=1\nmemory=0\nposition=bottom-left\n",
        );
        let config = settings.hud_config(Path::new("/home/me/Pulso Logs"));
        for expected in [
            "pci_dev=0000:09:00.0",
            "position=bottom-left",
            "frame_timing",
            "graphs=cpu_load,gpu_load",
            "output_folder=/home/me/Pulso Logs",
        ] {
            assert!(config.lines().any(|line| line == expected), "{expected}");
        }
        assert!(!config.lines().any(|line| matches!(
            line,
            "vram" | "ram" | "procmem" | "gpu_mem_clock" | "gpu_mem_temp"
        )));
        assert!(!config.contains("/sys/fan1"));
    }

    #[test]
    fn process_ram_can_be_enabled_without_system_ram_or_vram() {
        let settings = Settings::decode("game_ram=1\nmemory=0\n");
        let config = settings.hud_config(Path::new("/tmp/pulso"));
        assert!(config.lines().any(|line| line == "procmem"));
        assert!(!config.lines().any(|line| matches!(line, "ram" | "vram")));
    }
}
