use crate::appearance::Appearance;
use crate::benchmark::{ComparisonRun, DURATION_OPTIONS, Recording, SampleLimit, Summary};
use crate::displays;
use crate::frames::{FrameStats, Frames, GraphicsApi, HISTORY, read_capture};
use crate::hotkeys::{BENCHMARK, Chord, EXIT, Hotkeys, SELECT, TOGGLE};
use crate::league::{LeagueFollow, LeagueProcess};
use crate::metrics::Metric;
use crate::panel::{self, Panel};
use crate::sensors::{self, CpuPowerState, HardwareFeed, HardwareSensors, SystemSensors};
use crate::telemetry::{FpsLevel, Level, Peaks, heat_level};
use crate::thermal::ThermalPreferences;
use crate::updater::{Update, UpdateEvent};
use crate::window_picker;
use crate::worker_job::WorkerJob;
use crate::{
    preferences::{self, OverlaySettings, Profiles},
    startup,
};
use std::cell::RefCell;
use std::collections::HashMap;
use std::io::{self, BufRead, BufReader, Error};
use std::mem::{size_of, zeroed};
use std::os::windows::ffi::{OsStrExt, OsStringExt};
use std::os::windows::io::AsRawHandle;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::ptr::{null, null_mut};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::System::Diagnostics::ToolHelp::*;
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::Threading::*;
use windows_sys::Win32::UI::Controls::Dialogs::{
    CommDlgExtendedError, GetOpenFileNameW, OFN_DONTADDTORECENT, OFN_EXPLORER, OFN_FILEMUSTEXIST,
    OFN_NOCHANGEDIR, OPENFILENAMEW,
};
use windows_sys::Win32::UI::HiDpi::*;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::*;
use windows_sys::Win32::UI::Shell::ShellExecuteW;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

const CORNER: i32 = 18;
const INSET: i32 = 14;
const DISPLAYS_CHANGED: u32 = WM_APP + 5;
const OVERLAY_TIMER: usize = 1;
const UPDATE_CHECK_INTERVAL: Duration = Duration::from_secs(6 * 60 * 60);
const UPDATE_CHECK_RETRY: Duration = Duration::from_secs(30 * 60);
const TRACE_SESSION: &str = "Pulso";
const START_MINIMIZED_FILE: &str = "abrir-recolhido.txt";

pub(crate) fn wide(value: &str) -> Vec<u16> {
    value.encode_utf16().chain(std::iter::once(0)).collect()
}

pub fn message(value: &str) {
    unsafe {
        MessageBoxW(
            null_mut(),
            wide(value).as_ptr(),
            wide("Pulso").as_ptr(),
            MB_OK | MB_SETFOREGROUND,
        )
    };
}

fn quiet_command(path: impl AsRef<Path>) -> Command {
    let mut command = Command::new(path.as_ref());
    command
        .creation_flags(CREATE_NO_WINDOW)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    command
}

struct Capture {
    child: Child,
    frames: Arc<Mutex<Frames>>,
    job: WorkerJob,
    executable: PathBuf,
    pid: u32,
    name: String,
    memory: Option<sensors::ProcessMemory>,
    profile: Option<String>,
    started: Instant,
}

impl Capture {
    fn start(executable: &Path, target: ProcessIdentity) -> Result<Self, String> {
        let pid = target.pid;
        let memory = sensors::ProcessMemory::open(pid);
        let job = WorkerJob::new().map_err(|error| format!("PresentMon: {error}"))?;
        let mut child = job
            .spawn(
                quiet_command(executable)
                    .args([
                        "--process_id",
                        &pid.to_string(),
                        "--session_name",
                        TRACE_SESSION,
                        "--stop_existing_session",
                        "--output_stdout",
                        "--v1_metrics",
                        "--no_track_display",
                        "--no_track_gpu",
                        "--no_track_input",
                        "--terminate_on_proc_exit",
                    ])
                    .stdout(Stdio::piped()),
            )
            .map_err(|error| format!("PresentMon: {error}"))?;
        let output = child.stdout.take().expect("saída configurada");
        let frames = Arc::new(Mutex::new(Frames::default()));
        let sink = Arc::clone(&frames);
        thread::spawn(move || {
            let _ = read_capture(output, |chain, time, interval, api| {
                if let Ok(mut frames) = sink.lock() {
                    frames.push(chain, time, interval, api, Instant::now());
                }
            });
        });
        Ok(Self {
            child,
            frames,
            job,
            executable: executable.to_owned(),
            pid,
            name: target.name,
            memory,
            profile: target.path.map(|path| path.to_lowercase()),
            started: Instant::now(),
        })
    }
}

impl Drop for Capture {
    fn drop(&mut self) {
        // Stopping the trace first lets PresentMon flush and release the ETW session.
        if let Ok(mut stop) = self.job.spawn(quiet_command(&self.executable).args([
            "--session_name",
            TRACE_SESSION,
            "--terminate_existing_session",
        ])) {
            if unsafe { WaitForSingleObject(stop.as_raw_handle(), 2000) } != WAIT_OBJECT_0 {
                let _ = stop.kill();
            }
            let _ = stop.wait();
        }
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

struct SensorProcess {
    child: Child,
    _job: WorkerJob,
    feed: HardwareFeed,
}

impl SensorProcess {
    fn start(root: &Path, pid: u32, gpu: &str, read_cooler: bool) -> Option<Self> {
        let library = root.join("dependencias/LibreHardwareMonitor/LibreHardwareMonitorLib.dll");
        let script = root.join("Sensores.ps1");
        if !library.is_file() || !script.is_file() {
            return None;
        }
        let powershell = PathBuf::from(std::env::var_os("SystemRoot")?)
            .join("System32/WindowsPowerShell/v1.0/powershell.exe");
        let mut command = quiet_command(powershell);
        command
            .args([
                "-NoProfile",
                "-NonInteractive",
                "-ExecutionPolicy",
                "Bypass",
                "-File",
            ])
            .arg(script)
            .arg(library)
            .args(["-GameProcessId", &pid.to_string()])
            .stdout(Stdio::piped());
        if !gpu.is_empty() {
            command.args(["-GpuId", gpu]);
        }
        if read_cooler {
            command.arg("-ReadCooler");
        }
        let job = WorkerJob::new().ok()?;
        let mut child = job.spawn(&mut command).ok()?;
        let output = child.stdout.take().expect("saída configurada");
        let feed = HardwareFeed::default();
        let sink = feed.clone();
        thread::spawn(move || {
            for line in BufReader::new(output).lines().map_while(Result::ok) {
                if let Some(sensors) = sensors::parse_hardware(&line) {
                    if let Ok(mut feed) = sink.lock() {
                        *feed = Some((Instant::now(), sensors));
                    }
                }
            }
        });
        Some(Self {
            child,
            _job: job,
            feed,
        })
    }
}

impl Drop for SensorProcess {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

#[derive(Default)]
struct View {
    surface: RefCell<Surface>,
    appearance: Appearance,
    dpi: i32,
    frames: Option<FrameStats>,
    cpu_name: Option<String>,
    cpu_percent: Option<f64>,
    ram_gib: Option<f64>,
    ram_total_gib: Option<f64>,
    game_ram_gib: Option<f64>,
    hardware: HardwareSensors,
    cooler_id: String,
    thermal_limits: [Option<f64>; 4],
    peaks: Peaks,
    fps_level: FpsLevel,
    fan_phase: [f64; 2],
    status: String,
    game_name: String,
    recording: bool,
    demo: bool,
}

impl View {
    fn radiator(&self) -> Option<&sensors::FanSensor> {
        self.hardware
            .cooler_fan(if self.demo { "" } else { &self.cooler_id })
    }

    fn sample(&self, field: Metric) -> Option<f64> {
        let h = &self.hardware;
        match field {
            Metric::Fps => self.frames.as_ref()?.fps,
            Metric::Frame => self.frames.as_ref()?.frame_ms,
            Metric::Cpu => self.cpu_percent,
            Metric::Gpu => h.gpu_percent,
            Metric::Ram => self.ram_gib,
            Metric::GameRam => self.game_ram_gib,
            Metric::Vram => h.vram_gib,
            Metric::CpuTemperature => h.cpu_temperature,
            Metric::GpuTemperature => h.gpu_temperature,
            Metric::GpuHotspot => h.gpu_hotspot,
            Metric::VramTemperature => h.vram_temperature,
            Metric::CpuClock => h.cpu_clock_mhz.map(|mhz| mhz / 1000.0),
            Metric::GpuClock => h.gpu_clock_mhz,
            Metric::VramClock => h.vram_clock_mhz,
            Metric::GpuFan => h.gpu_fan_rpm,
            Metric::RadiatorFan => self.radiator()?.rpm,
        }
    }

    fn update_indicators(&mut self, now: Instant, elapsed: f64) {
        let values = crate::metrics::METRICS.map(|metric| self.sample(metric));
        let radiator = self
            .radiator()
            .map_or_else(String::new, |fan| fan.id.clone());
        let hardware = &self.hardware;
        let gpu = if hardware.gpu_id.is_empty() {
            &hardware.gpu_name
        } else {
            &hardware.gpu_id
        };
        self.peaks.update(
            values,
            [hardware.cpu_watts, hardware.gpu_watts],
            gpu,
            &radiator,
        );
        self.fps_level.update(values[Metric::Fps as usize], now);
        for (phase, rpm) in self
            .fan_phase
            .iter_mut()
            .zip([values[Metric::RadiatorFan as usize], hardware.gpu_fan_rpm])
        {
            if let Some(rpm) = rpm.filter(|rpm| *rpm > 0.0) {
                // Show relative speed without aliasing at the actual RPM on the 10 Hz overlay.
                *phase = (*phase
                    + (rpm / 2500.0).clamp(0.22, 0.95) * elapsed * std::f64::consts::TAU)
                    .rem_euclid(std::f64::consts::TAU);
            }
        }
    }
}

fn foreground() -> Option<(HWND, u32)> {
    let window = unsafe { GetForegroundWindow() };
    window_picker::process_id(window).map(|pid| (window, pid))
}

pub(crate) struct ProcessIdentity {
    pid: u32,
    pub(crate) name: String,
    path: Option<String>,
}

impl ProcessIdentity {
    pub(crate) fn read(pid: u32) -> Self {
        let path = process_path(pid);
        let name = path
            .as_deref()
            .and_then(|path| path.rsplit('\\').next())
            .map(str::to_owned)
            .or_else(|| process_name_from_snapshot(pid))
            .unwrap_or_else(|| format!("Processo {pid}"));
        Self { pid, name, path }
    }

    pub(crate) fn league(&self) -> LeagueProcess {
        LeagueProcess::from_name(&self.name)
    }
}

fn process_name_from_snapshot(pid: u32) -> Option<String> {
    unsafe {
        let snapshot = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if snapshot == INVALID_HANDLE_VALUE {
            return None;
        }
        let mut entry = PROCESSENTRY32W {
            dwSize: size_of::<PROCESSENTRY32W>() as u32,
            ..zeroed()
        };
        let mut found = Process32FirstW(snapshot, &mut entry) != 0;
        let name = loop {
            if !found {
                break None;
            }
            if entry.th32ProcessID == pid {
                let length = entry
                    .szExeFile
                    .iter()
                    .position(|&unit| unit == 0)
                    .unwrap_or(entry.szExeFile.len());
                break Some(String::from_utf16_lossy(&entry.szExeFile[..length]));
            }
            found = Process32NextW(snapshot, &mut entry) != 0;
        };
        CloseHandle(snapshot);
        name
    }
}

fn process_path(pid: u32) -> Option<String> {
    unsafe {
        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if !process.is_null() {
            let mut path = [0u16; 1024];
            let mut len = path.len() as u32;
            let ok = QueryFullProcessImageNameW(process, 0, path.as_mut_ptr(), &mut len) != 0;
            CloseHandle(process);
            if ok {
                return Some(String::from_utf16_lossy(&path[..len as usize]));
            }
        }
        None
    }
}

fn game_area(window: HWND) -> Option<RECT> {
    unsafe {
        let mut area: RECT = zeroed();
        if IsIconic(window) != 0 || GetClientRect(window, &mut area) == 0 {
            return None;
        }
        let mut origin = POINT { x: 0, y: 0 };
        if ClientToScreen(window, &mut origin) == 0 {
            return None;
        }
        Some(RECT {
            left: origin.x,
            top: origin.y,
            right: origin.x + area.right,
            bottom: origin.y + area.bottom,
        })
    }
}

pub fn run() -> Result<(), String> {
    let _instance = Instance::open()?;
    let demo = std::env::args_os().any(|arg| arg == "--demo");
    let mut start_minimized = preferences::read(START_MINIMIZED_FILE).trim() == "1";
    let start_hidden = std::env::args_os().any(|arg| arg == "--tray") || (!demo && start_minimized);
    let root = std::env::current_exe()
        .map_err(|e| e.to_string())?
        .parent()
        .ok_or("Pasta do Pulso indisponível.")?
        .to_owned();
    let presentmon = root.join("dependencias/PresentMon.exe");
    unsafe { SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) };
    let mut defaults = OverlaySettings::load();
    let mut profiles = Profiles::load();
    let mut thermal_preferences = ThermalPreferences::load();
    let displays = displays::active();
    let upgrade = |id: &str| displays::upgrade_legacy_id(&displays, id);
    if let Some(id) = upgrade(&defaults.monitor) {
        let _ = defaults.migrate_monitor(id);
    }
    let _ = profiles.migrate_monitors(|id| upgrade(id).map(str::to_owned));
    let mut settings = defaults.clone();
    let installed_ram = sensors::installed_ram_gib();
    let view = RefCell::new(View {
        appearance: settings.appearance,
        cpu_name: sensors::cpu_name(),
        cooler_id: preferences::read("cooler.txt").trim().to_owned(),
        dpi: 96,
        demo,
        ..View::default()
    });
    let window = create_window(&view)?;
    let _window_guard = WindowGuard(window);
    let mut monitor = displays
        .into_iter()
        .find(|display| display.matches(&settings.monitor));
    let mut panel = Panel::open(settings.appearance, start_hidden, settings.monitor.clone())?;
    panel.set_monitor_label(monitor.as_ref());
    let mut auto_capture = preferences::read("auto-capture.txt").trim() == "1";
    let mut last_autofocus = None;
    panel.set_auto_capture(auto_capture);
    panel.set_start_minimized(start_minimized);
    let mut current_game = None::<String>;
    let mut benchmarks = Benchmarks::load();
    panel.set_benchmark_limit(benchmarks.minutes);
    let mut gpu_id = preferences::read("gpu.txt").trim().to_owned();
    panel.set_gpus(&[], &gpu_id, "");
    unsafe { SetLayeredWindowAttributes(window, 0, settings.appearance.alpha(), LWA_ALPHA) };
    let mut hotkeys = Hotkeys::open(window);
    let mut editing_shortcut = None;
    panel.set_shortcuts(&hotkeys.labels(), None);
    let mut updater = None::<Update>;
    let mut update_check = None::<Update>;
    let mut next_update_check = Instant::now() + Duration::from_secs(4);
    let mut available_update = None::<String>;
    let mut capture = None::<Capture>;
    let mut league = LeagueFollow::default();
    let mut system = SystemSensors::default();
    let mut hardware = None;
    let mut sensors_read_cooler = false;
    let mut enabled = true;
    let mut location = None;
    let mut last_target_window = null_mut();
    let start = Instant::now();
    let mut last_animation = start;

    let hardware_library =
        root.join("dependencias/LibreHardwareMonitor/LibreHardwareMonitorLib.dll");
    let mut dependencies_missing = !demo && (!presentmon.is_file() || !hardware_library.is_file());
    let prepare_available = root.join("Preparar.cmd").is_file();
    update_panel(
        &mut panel,
        demo,
        dependencies_missing,
        prepare_available,
        None,
        false,
        false,
        enabled,
        false,
        monitor.is_some(),
        &view.borrow(),
    );

    unsafe {
        if SetTimer(window, OVERLAY_TIMER, 100, None) == 0 {
            return Err(format!(
                "Não foi possível iniciar o monitoramento: {}",
                Error::last_os_error()
            ));
        }
        let mut event: MSG = zeroed();
        loop {
            match GetMessageW(&mut event, null_mut(), 0, 0) {
                -1 => return Err(Error::last_os_error().to_string()),
                0 => break,
                _ => {}
            }
            if editing_shortcut.is_some()
                && (GetForegroundWindow() != panel.window || !panel.shortcuts_visible())
            {
                editing_shortcut = None;
                panel.set_shortcuts(&hotkeys.labels(), None);
            }
            let global_action = (event.message == WM_HOTKEY)
                .then(|| hotkeys.action(event.wParam))
                .flatten();
            if let Some(action) = editing_shortcut {
                if matches!(event.message, WM_KEYDOWN | WM_SYSKEYDOWN | WM_HOTKEY) {
                    let escape = event.message != WM_HOTKEY && event.wParam == VK_ESCAPE as usize;
                    let chord = if event.message == WM_HOTKEY {
                        global_action.map(|action| hotkeys.chord(action))
                    } else {
                        Chord::from_key(event.wParam as u32)
                    };
                    if escape || chord.is_some() {
                        editing_shortcut = None;
                        if let Some(chord) = chord.filter(|_| !escape) {
                            if let Err(error) = hotkeys.change(action, chord) {
                                message(&error);
                            }
                        }
                        panel.set_shortcuts(&hotkeys.labels(), None);
                    }
                    continue;
                }
            }
            let mut selected_pid = None;
            let mut reload_sensors = false;
            match event.message {
                WM_HOTKEY if global_action == Some(EXIT) => break,
                panel::ACTION if event.wParam == panel::QUIT => break,
                WM_HOTKEY if global_action == Some(TOGGLE) => enabled = !enabled,
                panel::ACTION if event.wParam == panel::TOGGLE => enabled = !enabled,
                WM_HOTKEY if global_action == Some(BENCHMARK) && !demo => {
                    benchmarks.toggle(capture.as_mut());
                }
                panel::ACTION if event.wParam == panel::BENCHMARK && !demo => {
                    benchmarks.toggle(capture.as_mut());
                }
                panel::ACTION
                    if (panel::BENCHMARK_LIMIT_BASE
                        ..panel::BENCHMARK_LIMIT_BASE + DURATION_OPTIONS.len())
                        .contains(&event.wParam) =>
                {
                    let minutes = DURATION_OPTIONS[event.wParam - panel::BENCHMARK_LIMIT_BASE];
                    match preferences::write("benchmark-minutes.txt", &minutes.to_string()) {
                        Ok(()) => {
                            benchmarks.minutes = minutes;
                            panel.set_benchmark_limit(minutes);
                        }
                        Err(error) => {
                            message(&format!("Não foi possível salvar a duração. {error}"))
                        }
                    }
                }
                panel::ACTION if event.wParam == panel::OPEN_BENCHMARKS => {
                    if let Err(error) = open_benchmarks(panel.window) {
                        message(&format!("Não foi possível abrir a pasta. {error}"));
                    }
                }
                panel::ACTION
                    if matches!(
                        event.wParam,
                        panel::PICK_NATIVE_RUN | panel::PICK_FRAMEGEN_RUN
                    ) =>
                {
                    let slot = usize::from(event.wParam == panel::PICK_FRAMEGEN_RUN);
                    if let Err(error) = benchmarks.compare(&panel, slot) {
                        message(&format!("Não foi possível carregar a gravação. {error}"));
                    }
                }
                panel::ACTION if event.wParam == panel::CPU_HELP => show_cpu_help(panel.window),
                panel::ACTION if event.wParam == panel::THERMAL_LIMITS => {
                    let readings = view.borrow();
                    if let Err(error) = thermal_preferences.edit(
                        panel.window,
                        readings.cpu_name.as_deref(),
                        &readings.hardware,
                    ) {
                        message(&format!(
                            "Não foi possível salvar os limites térmicos. {error}"
                        ));
                    }
                }
                panel::ACTION if event.wParam == panel::UPDATE => {
                    if updater.is_none() {
                        match Update::start(&root, demo) {
                            Ok(update) => {
                                updater = Some(update);
                                update_check = None;
                                next_update_check = Instant::now() + UPDATE_CHECK_INTERVAL;
                                panel.set_update(available_update.as_deref(), true);
                            }
                            Err(error) => message(&error),
                        }
                    }
                }
                panel::ACTION if event.wParam == panel::PREPARE => {
                    let setup = root.join("Preparar.cmd");
                    let file: Vec<u16> = setup.as_os_str().encode_wide().chain(Some(0)).collect();
                    let result = ShellExecuteW(
                        panel.window,
                        null(),
                        file.as_ptr(),
                        null(),
                        null(),
                        SW_SHOWNORMAL,
                    );
                    if result as isize <= 32 {
                        message(
                            "Não foi possível abrir Preparar.cmd. Verifique se o ZIP foi extraído por completo.",
                        );
                    }
                }
                WM_HOTKEY if global_action == Some(SELECT) && !demo => {
                    selected_pid = foreground().map(|(_, pid)| pid);
                    if selected_pid.is_none() && GetForegroundWindow() == panel.window {
                        message(
                            "O painel está em foco. Clique em Escolher janela ou use o atalho com o jogo em foco.",
                        );
                    }
                }
                panel::SELECT_WINDOW => {
                    if demo {
                        message(
                            "Abra Pulso.exe para capturar um jogo. A demonstração usa dados simulados.",
                        );
                    } else if window_picker::process_id(event.lParam as HWND)
                        == Some(event.wParam as u32)
                    {
                        editing_shortcut = None;
                        panel.set_shortcuts(&hotkeys.labels(), None);
                        selected_pid = Some(event.wParam as u32);
                    } else {
                        message("Essa janela foi fechada. Abra Escolher janela novamente.");
                    }
                }
                panel::ACTION if event.wParam == panel::RESET_SHORTCUTS => {
                    editing_shortcut = None;
                    let restored = hotkeys.reset();
                    panel.set_shortcuts(&hotkeys.labels(), None);
                    match restored {
                        Ok(unavailable) if !unavailable.is_empty() => message(&format!(
                            "Os atalhos disponíveis foram restaurados. Em uso pelo Windows ou por outro programa: {}.",
                            unavailable
                                .iter()
                                .map(ToString::to_string)
                                .collect::<Vec<_>>()
                                .join(", "),
                        )),
                        Err(error) => message(&error),
                        _ => {}
                    }
                }
                panel::ACTION if event.wParam == panel::STARTUP => {
                    if startup::managed() {
                        message(
                            "O instalador configurou o Pulso no Agendador de Tarefas. Para retirar a tarefa, execute o instalador novamente e desmarque a opção de iniciar como administrador.",
                        );
                    } else if let Err(error) = startup::set_enabled(!startup::enabled()) {
                        message(&format!(
                            "Não foi possível alterar a inicialização. {error}"
                        ));
                    }
                    panel.refresh_startup();
                }
                panel::ACTION if event.wParam == panel::AUTO_CAPTURE => {
                    match preferences::write(
                        "auto-capture.txt",
                        if auto_capture { "0" } else { "1" },
                    ) {
                        Ok(()) => {
                            auto_capture = !auto_capture;
                            last_autofocus = None;
                            panel.set_auto_capture(auto_capture);
                        }
                        Err(error) => message(&format!(
                            "Não foi possível salvar a captura automática. {error}"
                        )),
                    }
                }
                panel::ACTION if event.wParam == panel::START_MINIMIZED => {
                    match preferences::write(
                        START_MINIMIZED_FILE,
                        if start_minimized { "0" } else { "1" },
                    ) {
                        Ok(()) => {
                            start_minimized = !start_minimized;
                            panel.set_start_minimized(start_minimized);
                        }
                        Err(error) => message(&format!(
                            "Não foi possível salvar a abertura recolhida. {error}"
                        )),
                    }
                }
                DISPLAYS_CHANGED => {
                    monitor = displays::preferred(&settings.monitor);
                    panel.set_monitor_label(monitor.as_ref());
                }
                panel::MONITOR_CHANGED => {
                    let mut next = settings.clone();
                    next.monitor = panel.monitor_id();
                    match save_settings(
                        &next,
                        current_game.as_deref(),
                        &mut defaults,
                        &mut profiles,
                    ) {
                        Ok(()) => {
                            settings = next;
                            monitor = displays::preferred(&settings.monitor);
                        }
                        Err(error) => {
                            message(&format!("Não foi possível salvar o monitor. {error}"))
                        }
                    }
                    panel.set_monitor_id(&settings.monitor);
                    panel.set_monitor_label(monitor.as_ref());
                    panel.set_profile(
                        current_game.is_some(),
                        current_game
                            .as_deref()
                            .is_some_and(|game| profiles.has_custom(game)),
                    );
                }
                panel::ACTION if event.wParam == panel::RESTORE_PROFILE => {
                    if let Some(game) = current_game.as_deref()
                        && MessageBoxW(
                            panel.window, wide("Usar os ajustes padrão neste jogo e remover as personalizações dele?").as_ptr(),
                            wide("Perfil do jogo").as_ptr(), MB_YESNO | MB_ICONQUESTION | MB_DEFBUTTON2,
                        ) == IDYES
                    {
                        if let Err(error) = profiles.set(game, None) {
                            message(&format!("Não foi possível restaurar o perfil. {error}"));
                        } else {
                            settings = defaults.clone();
                            monitor = apply_settings(window, &view, &panel, &settings);
                            panel.set_profile(true, false);
                        }
                    }
                }
                panel::ACTION
                    if matches!(event.wParam, panel::METRIC_PREVIOUS | panel::METRIC_NEXT) =>
                {
                    panel.change_metric_page(event.wParam == panel::METRIC_NEXT);
                }
                panel::ACTION => {
                    let mut next = settings.clone();
                    let appearance_changed = if (panel::CORNER_BASE
                        ..panel::CORNER_BASE + preferences::CORNERS.len())
                        .contains(&event.wParam)
                    {
                        next.appearance.corner = event.wParam - panel::CORNER_BASE;
                        true
                    } else {
                        panel::apply_appearance_choice(&mut next.appearance, event.wParam)
                    };
                    if appearance_changed {
                        match save_settings(
                            &next,
                            current_game.as_deref(),
                            &mut defaults,
                            &mut profiles,
                        ) {
                            Ok(()) => {
                                settings = next;
                                apply_appearance(window, &view, &panel, settings.appearance);
                                panel.set_profile(current_game.is_some(), current_game.is_some());
                            }
                            Err(error) => {
                                message(&format!("Não foi possível salvar a aparência. {error}"))
                            }
                        }
                    } else if let Some(device) = panel.gpu_choice(event.wParam) {
                        if let Err(error) = preferences::write("gpu.txt", &device) {
                            message(&format!("Não foi possível salvar a GPU. {error}"));
                        } else {
                            gpu_id = device;
                            reload_sensors = true;
                        }
                    } else if let Some(fan) = panel.cooler_choice(event.wParam) {
                        if let Err(error) = preferences::write("cooler.txt", &fan) {
                            message(&format!(
                                "Não foi possível salvar a ventoinha do radiador. {error}"
                            ));
                        } else {
                            view.borrow_mut().cooler_id = fan;
                        }
                    } else if let Some(action) = panel::shortcut_action(event.wParam) {
                        editing_shortcut = Some(action);
                        panel.set_shortcuts(&hotkeys.labels(), editing_shortcut);
                    }
                }
                WM_TIMER if event.hwnd == window && event.wParam == OVERLAY_TIMER => {}
                _ => {
                    let panel_message =
                        event.hwnd == panel.window || IsChild(panel.window, event.hwnd) != 0;
                    if !panel_message || IsDialogMessageW(panel.window, &event) == 0 {
                        TranslateMessage(&event);
                        DispatchMessageW(&event);
                    }
                    continue;
                }
            }

            if !demo
                && updater.is_none()
                && update_check.is_none()
                && Instant::now() >= next_update_check
            {
                update_check = Update::check(&root).ok();
                next_update_check = Instant::now() + UPDATE_CHECK_RETRY;
            }
            if let Some(outcome) = update_check.as_ref().and_then(Update::poll) {
                update_check = None;
                let notice = match outcome {
                    UpdateEvent::Available(version) => Some(Some(version)),
                    UpdateEvent::Current => Some(None),
                    _ => None,
                };
                if let Some(version) = notice {
                    available_update = version;
                    panel.set_update(available_update.as_deref(), false);
                    next_update_check = Instant::now() + UPDATE_CHECK_INTERVAL;
                }
            }
            if let Some(update) = updater.as_mut()
                && let Some(outcome) = update.poll()
            {
                match outcome {
                    UpdateEvent::Ready(version) => {
                        let prompt = format!(
                            "A versão {version} está pronta. Instalar agora e reabrir o Pulso?"
                        );
                        let choice = MessageBoxW(
                            panel.window,
                            wide(&prompt).as_ptr(),
                            wide("Atualização do Pulso").as_ptr(),
                            MB_YESNO | MB_ICONINFORMATION | MB_SETFOREGROUND,
                        );
                        if choice == IDYES {
                            match update.confirm() {
                                Ok(()) => break,
                                Err(error) => message(&format!(
                                    "Não foi possível confirmar a instalação. {error}"
                                )),
                            }
                        }
                        available_update = Some(version);
                    }
                    UpdateEvent::Current => {
                        available_update = None;
                        message("Você já está usando a versão mais recente do Pulso.")
                    }
                    UpdateEvent::Error(reason) => {
                        next_update_check = Instant::now() + UPDATE_CHECK_RETRY;
                        message(&reason);
                    }
                    UpdateEvent::Available(version) => available_update = Some(version),
                }
                updater = None;
                panel.set_update(available_update.as_deref(), false);
            }

            if dependencies_missing {
                dependencies_missing = !presentmon.is_file() || !hardware_library.is_file();
            }
            let focused = foreground();
            let focused_pid = focused.map(|(_, pid)| pid);
            let current_pid = capture.as_ref().map(|capture| capture.pid);
            let auto_focused = if auto_capture
                && !demo
                && enabled
                && benchmarks.started.is_none()
                && focused_pid != last_autofocus
            {
                last_autofocus = focused_pid;
                focused_pid.filter(|pid| Some(*pid) != current_pid)
            } else {
                None
            };
            let requested = if let Some(pid) = selected_pid {
                if presentmon.is_file() {
                    let target = ProcessIdentity::read(pid);
                    enabled = true;
                    Some((target, true))
                } else {
                    message(if prepare_available {
                        "Clique em Preparar no painel para instalar o PresentMon."
                    } else {
                        "O PresentMon está ausente. Reinstale o Pulso para restaurar as dependências."
                    });
                    None
                }
            } else if benchmarks.started.is_none() {
                league
                    .check(focused_pid, current_pid)
                    .map(ProcessIdentity::read)
                    .filter(|target| target.league() == LeagueProcess::Match)
                    .map(|target| (target, true))
                    .or_else(|| {
                        let pid = auto_focused?;
                        let path = process_path(pid)?;
                        if !profiles.known(&path.to_lowercase()) || !presentmon.is_file() {
                            return None;
                        }
                        let name = path.rsplit('\\').next()?.to_owned();
                        Some((
                            ProcessIdentity {
                                pid,
                                name,
                                path: Some(path),
                            },
                            false,
                        ))
                    })
            } else {
                None
            };
            if let Some((target, remember)) = requested {
                let game_type = target.league();
                league.select(target.pid, game_type);
                benchmarks.stop(capture.as_ref());
                drop(capture.take());
                drop(hardware.take());
                {
                    let mut view = view.borrow_mut();
                    view.peaks = Peaks::default();
                    view.fps_level = FpsLevel::default();
                    view.frames = None;
                    view.hardware = HardwareSensors::default();
                    view.cpu_percent = None;
                    view.ram_gib = None;
                    view.game_ram_gib = None;
                }
                if game_type != LeagueProcess::Client {
                    match Capture::start(&presentmon, target) {
                        Ok(new_capture) => {
                            if remember && let Some(profile) = new_capture.profile.as_deref() {
                                let _ = profiles.remember(profile);
                            }
                            capture = Some(new_capture);
                            reload_sensors = true;
                        }
                        Err(error) => message(&error),
                    }
                }
            }
            let ended = capture.as_mut().map(|capture| capture.child.try_wait());
            let stopped = ended
                .as_ref()
                .is_some_and(|status| !matches!(status, Ok(None)));
            let failed = ended.is_some_and(|status| match status {
                Ok(Some(exit)) => !exit.success(),
                Ok(None) => false,
                Err(_) => true,
            });
            let game = capture
                .as_ref()
                .filter(|_| !stopped)
                .and_then(|capture| capture.profile.as_deref());
            if current_game.as_deref() != game {
                current_game = game.map(str::to_owned);
                settings = profiles.effective(game, &defaults);
                monitor = apply_settings(window, &view, &panel, &settings);
                panel.set_profile(
                    game.is_some(),
                    game.is_some_and(|game| profiles.has_custom(game)),
                );
            }
            let appearance = settings.appearance;
            let read_cooler = appearance.metrics.shows(Metric::RadiatorFan);
            if stopped {
                drop(hardware.take());
            } else if (reload_sensors || read_cooler != sensors_read_cooler)
                && let Some(capture) = &capture
            {
                sensors_read_cooler = read_cooler;
                drop(hardware.take());
                hardware = SensorProcess::start(&root, capture.pid, &gpu_id, read_cooler);
            }
            benchmarks.update(
                &panel,
                capture.as_ref(),
                stopped,
                demo,
                hotkeys.chord(BENCHMARK),
            );
            {
                let mut view = view.borrow_mut();
                view.recording = benchmarks.started.is_some();
                if demo {
                    update_demo(&mut view, start.elapsed().as_secs_f64());
                } else if let Some(capture) = &mut capture {
                    if view.game_name != capture.name {
                        view.game_name.clone_from(&capture.name);
                    }
                    if enabled {
                        system.refresh(Instant::now());
                    }
                    view.cpu_percent = system.cpu_percent;
                    view.ram_gib = system.ram_gib;
                    view.ram_total_gib = installed_ram.or(system.usable_ram_gib);
                    if stopped {
                        view.game_ram_gib = None;
                    } else if enabled && appearance.metrics.shows(Metric::GameRam) {
                        view.game_ram_gib = capture
                            .memory
                            .as_mut()
                            .and_then(|memory| memory.ram_gib(Instant::now()));
                    }
                    view.hardware = hardware
                        .as_ref()
                        .and_then(|process| sensors::snapshot(&process.feed))
                        .unwrap_or_default();
                    view.frames = if stopped {
                        None
                    } else {
                        capture.frames.lock().ok().and_then(|mut frames| {
                            frames.snapshot(
                                Instant::now(),
                                appearance.show_low && appearance.metrics.shows(Metric::Fps),
                            )
                        })
                    };
                    view.status = if failed {
                        "Falha na captura de frames".into()
                    } else if stopped {
                        "Captura encerrada".into()
                    } else if view.frames.is_none()
                        && capture.started.elapsed() >= Duration::from_secs(5)
                    {
                        format!("Sem frames · {}", hotkeys.chord(SELECT))
                    } else if view.frames.is_none() {
                        "Aguardando frames do jogo…".into()
                    } else if view.hardware.cpu_watts.is_none() {
                        cpu_status(&view, true).into()
                    } else {
                        "Captura ativa".into()
                    };
                }
                if !demo {
                    view.thermal_limits =
                        thermal_preferences.effective(view.cpu_name.as_deref(), &view.hardware);
                }
                let now = Instant::now();
                view.update_indicators(
                    now,
                    now.duration_since(last_animation).as_secs_f64().min(0.25),
                );
                last_animation = now;
                panel.set_gpus(
                    &view.hardware.gpu_choices,
                    &gpu_id,
                    &view.hardware.gpu_source,
                );
                let fans = if capture.is_some() && !stopped && !demo && read_cooler {
                    view.hardware.cooler_fans.as_slice()
                } else {
                    &[]
                };
                panel.set_coolers(fans, &view.cooler_id, read_cooler);
                update_panel(
                    &mut panel,
                    demo,
                    dependencies_missing,
                    prepare_available,
                    capture.as_ref(),
                    stopped,
                    league.active(),
                    enabled,
                    capture
                        .as_ref()
                        .is_some_and(|capture| focused_pid == Some(capture.pid)),
                    monitor.is_some(),
                    &view,
                );
            }
            let corner = appearance.corner;
            panel.position_context(corner, current_game.is_some());
            let target = focused.filter(|(_, pid)| capture.as_ref().is_some_and(|c| c.pid == *pid));
            let position = if let Some(monitor) = &monitor {
                (demo || capture.is_some() && !stopped).then_some((monitor.work_area, monitor.dpi))
            } else if demo {
                let mut desktop: RECT = zeroed();
                (SystemParametersInfoW(SPI_GETWORKAREA, 0, (&mut desktop as *mut RECT).cast(), 0)
                    != 0)
                    .then(|| (desktop, GetDpiForSystem()))
            } else {
                target
                    .and_then(|(game, _)| game_area(game).map(|area| (area, GetDpiForWindow(game))))
            };
            let Some((area, dpi)) = position.filter(|_| enabled) else {
                if location.take().is_some() {
                    ShowWindow(window, SW_HIDE);
                }
                continue;
            };
            let (logical_width, logical_height) = appearance.dimensions();
            let dpi = appearance
                .scaled_dpi(if dpi == 0 { 96 } else { dpi as i32 })
                .min((area.right - area.left) * 96 / (logical_width + 2 * INSET))
                .min((area.bottom - area.top) * 96 / (logical_height + 2 * INSET))
                .max(1);
            view.borrow_mut().dpi = dpi;
            let width = scale(logical_width, dpi);
            let height = scale(logical_height, dpi);
            let (left, top) = overlay_origin(area, width, height, scale(INSET, dpi), corner);
            let next = (left, top, width, height);
            let target_window = target.map_or(null_mut(), |(window, _)| window);
            if location != Some(next)
                || last_target_window != target_window
                || IsWindowVisible(window) == 0
            {
                if location.is_none_or(|previous| previous.2 != width || previous.3 != height) {
                    let radius = scale(CORNER, dpi);
                    let region = CreateRoundRectRgn(0, 0, width + 1, height + 1, radius, radius);
                    if !region.is_null() && SetWindowRgn(window, region, 0) == 0 {
                        DeleteObject(region);
                    }
                }
                if SetWindowPos(
                    window,
                    HWND_TOPMOST,
                    left,
                    top,
                    width,
                    height,
                    SWP_NOACTIVATE | SWP_SHOWWINDOW,
                ) != 0
                {
                    location = Some(next);
                    last_target_window = target_window;
                }
            }

            InvalidateRect(window, null(), 0);
        }
    }
    benchmarks.stop(capture.as_ref());
    if let Some(export) = benchmarks.export.take() {
        match export.join() {
            Ok(Ok(_)) => {}
            Ok(Err(error)) => message(&format!("Falha ao salvar o benchmark. {error}")),
            Err(_) => message("O benchmark não pôde ser salvo."),
        }
    }
    Ok(())
}

fn save_settings(
    settings: &OverlaySettings,
    game: Option<&str>,
    defaults: &mut OverlaySettings,
    profiles: &mut Profiles,
) -> io::Result<()> {
    if let Some(game) = game {
        profiles.set(game, Some(settings))
    } else {
        settings.save()?;
        defaults.clone_from(settings);
        Ok(())
    }
}

fn apply_settings(
    window: HWND,
    view: &RefCell<View>,
    panel: &Panel,
    settings: &OverlaySettings,
) -> Option<displays::Display> {
    apply_appearance(window, view, panel, settings.appearance);
    panel.set_monitor_id(&settings.monitor);
    let monitor = displays::preferred(&settings.monitor);
    panel.set_monitor_label(monitor.as_ref());
    monitor
}

fn apply_appearance(window: HWND, view: &RefCell<View>, panel: &Panel, appearance: Appearance) {
    let previous = std::mem::replace(&mut view.borrow_mut().appearance, appearance);
    panel.set_appearance(appearance);
    if previous.alpha() != appearance.alpha() {
        unsafe { SetLayeredWindowAttributes(window, 0, appearance.alpha(), LWA_ALPHA) };
    }
}

struct Benchmarks {
    started: Option<Instant>,
    minutes: u64,
    active_minutes: u64,
    stop_reason: Option<&'static str>,
    export: Option<thread::JoinHandle<io::Result<Summary>>>,
    comparison: [Option<(PathBuf, ComparisonRun)>; 2],
}

impl Benchmarks {
    fn load() -> Self {
        let minutes = preferences::read("benchmark-minutes.txt")
            .trim()
            .parse()
            .ok()
            .filter(|value| DURATION_OPTIONS.contains(value))
            .unwrap_or(15);
        Self {
            started: None,
            minutes,
            active_minutes: minutes,
            stop_reason: None,
            export: None,
            comparison: [None, None],
        }
    }

    fn compare(&mut self, panel: &Panel, slot: usize) -> io::Result<()> {
        let Some(path) = pick_benchmark(panel.window, slot == 1)? else {
            return Ok(());
        };
        let run = ComparisonRun::open(&path)?;
        self.comparison[slot] = Some((path, run));
        let [native, framegen] = &self.comparison;
        let variation = match (native, framegen) {
            (Some((left, _)), Some((right, _))) if left == right => {
                "Escolha dois CSVs diferentes.".to_owned()
            }
            (Some((_, native)), Some((_, framegen))) => {
                let change = (framegen.average_fps / native.average_fps - 1.0) * 100.0;
                format!("Variação do FPS medido · {change:+.1}%").replace('.', ",")
            }
            _ => "Variação do FPS medido · —".to_owned(),
        };
        let describe = |run: &Option<(PathBuf, ComparisonRun)>| match run {
            Some((path, run)) => format!(
                "{} · {} frames\r\n{}",
                metric(Some(run.average_fps), 1, " FPS"),
                run.samples,
                path.file_name().unwrap_or_default().to_string_lossy(),
            ),
            None => "Selecione o CSV da captura.".to_owned(),
        };
        panel.framegen_comparison(&describe(native), &describe(framegen), &variation);
        Ok(())
    }

    fn toggle(&mut self, capture: Option<&mut Capture>) {
        if self.started.is_some() {
            self.stop(capture.as_deref());
        } else if self.export.is_none()
            && let Some(capture) = capture
            && matches!(capture.child.try_wait(), Ok(None))
            && let Ok(mut frames) = capture.frames.lock()
        {
            frames.recording = Some(Recording::default());
            self.active_minutes = self.minutes;
            self.stop_reason = None;
            self.started = Some(Instant::now());
        }
    }

    fn stop(&mut self, capture: Option<&Capture>) {
        if self.started.take().is_none() {
            return;
        }
        if let Some(capture) = capture
            && let Some(recording) = capture
                .frames
                .lock()
                .ok()
                .and_then(|mut frames| frames.recording.take())
        {
            let game = capture.name.clone();
            self.export = Some(thread::spawn(move || {
                recording.export(&benchmark_directory()?, &game)
            }));
        }
    }

    fn update(
        &mut self,
        panel: &Panel,
        capture: Option<&Capture>,
        stopped: bool,
        demo: bool,
        chord: Chord,
    ) {
        if let Some(started) = self.started {
            let elapsed = started.elapsed().as_secs();
            let reason = if stopped {
                Some("Captura encerrada pelo jogo.")
            } else if elapsed >= self.active_minutes * 60 {
                Some("Limite de duração atingido.")
            } else {
                capture
                    .and_then(|capture| {
                        capture
                            .frames
                            .lock()
                            .ok()?
                            .recording
                            .as_ref()?
                            .sample_limit()
                    })
                    .map(|limit| match limit {
                        SampleLimit::SwapChain => {
                            "A cadeia de apresentação atingiu o limite de amostras."
                        }
                        SampleLimit::Memory => "Limite de memória da gravação atingido.",
                    })
            };
            if let Some(reason) = reason {
                self.stop_reason = Some(reason);
                if !stopped {
                    panel.notify_benchmark_limit(reason);
                }
                self.stop(capture);
            } else {
                if panel.benchmark_visible() {
                    panel.benchmark_status(
                        "Gravação em andamento",
                        &format!(
                            "{:02}:{:02} · {} para parar",
                            elapsed / 60,
                            elapsed % 60,
                            chord
                        ),
                        "Parar e salvar",
                        true,
                    );
                }
                return;
            }
        }
        if self
            .export
            .as_ref()
            .is_some_and(|export| export.is_finished())
        {
            let report = self.export.take().expect("finished export").join();
            let mut summary = match report {
                Ok(Ok(result)) => format!(
                    "FPS médio  {}    ·    1% low  {}\r\nPico  {}    ·    {} frames\r\nCSV salvo na pasta Benchmarks.",
                    metric(Some(result.average_fps), 1, ""),
                    metric(Some(result.low_fps), 1, ""),
                    metric(Some(result.peak_ms), 2, " ms"),
                    result.samples,
                ),
                Ok(Err(error)) => format!("Falha ao salvar. {error}"),
                Err(_) => "O benchmark não pôde ser salvo.".to_owned(),
            };
            if let Some(reason) = self.stop_reason.take() {
                summary.push_str("\r\n");
                summary.push_str(reason);
            }
            panel.benchmark_summary(&summary);
        }
        if !panel.benchmark_visible() {
            return;
        }
        if self.export.is_some() {
            panel.benchmark_status(
                "Salvando a sessão",
                self.stop_reason
                    .unwrap_or("Gerando o CSV com os tempos de frame."),
                "Salvando…",
                false,
            );
        } else if capture.is_some() && !stopped && !demo {
            panel.benchmark_status(
                "Pronto para gravar",
                &format!("{chord} inicia ou para a sessão."),
                "Iniciar gravação",
                true,
            );
        } else {
            panel.benchmark_status(
                "Pronto para gravar",
                "Selecione um jogo para começar.",
                "Iniciar gravação",
                false,
            );
        }
    }
}

fn benchmark_directory() -> io::Result<PathBuf> {
    preferences::path("Benchmarks").ok_or_else(|| io::Error::other("LOCALAPPDATA indisponível"))
}

fn pick_benchmark(window: HWND, framegen: bool) -> io::Result<Option<PathBuf>> {
    let directory = benchmark_directory()?;
    std::fs::create_dir_all(&directory)?;
    let directory: Vec<u16> = directory.as_os_str().encode_wide().chain(Some(0)).collect();
    let title = wide(if framegen {
        "Escolher captura com FrameGen"
    } else {
        "Escolher captura sem FrameGen"
    });
    let mut path = vec![0; 32_768];
    let mut dialog = OPENFILENAMEW {
        lStructSize: size_of::<OPENFILENAMEW>() as u32,
        hwndOwner: window,
        lpstrFilter: windows_sys::w!("CSV do Pulso (*.csv)\0*.csv\0"),
        lpstrFile: path.as_mut_ptr(),
        nMaxFile: path.len() as u32,
        lpstrInitialDir: directory.as_ptr(),
        lpstrTitle: title.as_ptr(),
        Flags: OFN_EXPLORER | OFN_FILEMUSTEXIST | OFN_NOCHANGEDIR | OFN_DONTADDTORECENT,
        ..Default::default()
    };
    if unsafe { GetOpenFileNameW(&mut dialog) } != 0 {
        let len = path
            .iter()
            .position(|&unit| unit == 0)
            .unwrap_or(path.len());
        return std::fs::canonicalize(std::ffi::OsString::from_wide(&path[..len])).map(Some);
    }
    let error = unsafe { CommDlgExtendedError() };
    if error == 0 {
        Ok(None)
    } else {
        Err(io::Error::other(format!(
            "Erro do seletor de arquivos ({error:#x})."
        )))
    }
}

fn open_benchmarks(window: HWND) -> io::Result<()> {
    let directory = benchmark_directory()?;
    std::fs::create_dir_all(&directory)?;
    let path: Vec<u16> = directory.as_os_str().encode_wide().chain(Some(0)).collect();
    let result =
        unsafe { ShellExecuteW(window, null(), path.as_ptr(), null(), null(), SW_SHOWNORMAL) };
    if result as isize <= 32 {
        return Err(io::Error::other("O Windows não abriu a pasta Benchmarks."));
    }
    Ok(())
}

fn update_panel(
    panel: &mut Panel,
    demo: bool,
    dependencies_missing: bool,
    prepare_available: bool,
    capture: Option<&Capture>,
    stopped: bool,
    following_league: bool,
    enabled: bool,
    game_focused: bool,
    fixed_monitor: bool,
    view: &View,
) {
    let waiting_for_league = following_league && capture.is_none();
    let status = if demo {
        "Demonstração com dados simulados"
    } else if dependencies_missing {
        "Dependências ausentes"
    } else if waiting_for_league {
        "Aguardando partida do LoL"
    } else if let Some(capture) = capture {
        &capture.name
    } else {
        "Aguardando seleção do jogo"
    };
    let detail = if dependencies_missing {
        if prepare_available {
            "Clique em Preparar para instalar as dependências."
        } else {
            "Reinstale o Pulso para restaurar as dependências."
        }
    } else if waiting_for_league && fixed_monitor {
        "Entre na partida para iniciar a captura."
    } else if waiting_for_league {
        "Abra a partida em modo Sem bordas para exibir o overlay."
    } else if stopped && following_league && view.status == "Captura encerrada" {
        "Captura encerrada · aguardando a próxima partida."
    } else if stopped {
        &view.status
    } else if !demo && capture.is_none() {
        "Abra o jogo e clique em Escolher janela."
    } else if enabled && !demo && !fixed_monitor && !game_focused && view.frames.is_none() {
        "Janela selecionada · volte ao jogo para ver o overlay."
    } else if following_league && enabled && !fixed_monitor && view.frames.is_some() {
        "Partida detectada · se o overlay sumir, use Sem bordas."
    } else if enabled {
        &view.status
    } else {
        "Overlay oculto."
    };
    panel.sync(
        status,
        detail,
        cpu_status(view, capture.is_some()),
        enabled,
        dependencies_missing && prepare_available,
    );
}

fn cpu_status(view: &View, capturing: bool) -> &'static str {
    if view.demo {
        "Potência da CPU · simulada"
    } else {
        match view.hardware.cpu_power_state {
            CpuPowerState::Ready => "Potência da CPU · sensor ativo",
            CpuPowerState::DriverMissing => "Potência da CPU · requer PawnIO",
            CpuPowerState::NeedsAdministrator => "Potência da CPU · requer administrador",
            CpuPowerState::Unavailable => "Potência da CPU · sensor indisponível",
            CpuPowerState::Unknown if !capturing => "Potência da CPU · aguardando captura",
            CpuPowerState::Unknown => "Potência da CPU · aguardando sensor",
        }
    }
}

fn show_cpu_help(window: HWND) {
    unsafe {
        let selected = MessageBoxW(
            window,
            wide("Instale o PawnIO pelo site oficial e reinicie o Pulso. Se a potência continuar indisponível, abra Pulso.exe como administrador. A leitura depende do seu processador.

Abrir o site oficial do PawnIO?").as_ptr(),
            wide("Potência da CPU").as_ptr(),
            MB_YESNO | MB_ICONINFORMATION | MB_DEFBUTTON2,
        );
        if selected == IDYES {
            ShellExecuteW(
                window,
                null(),
                wide("https://pawnio.eu/").as_ptr(),
                null(),
                null(),
                SW_SHOWNORMAL,
            );
        }
    }
}

struct Instance(HANDLE);

impl Instance {
    fn open() -> Result<Self, String> {
        unsafe {
            let handle = CreateMutexW(null(), 0, wide(r"Local\Pulso.Instance").as_ptr());
            let error = GetLastError();
            if handle.is_null() {
                return Err(Error::from_raw_os_error(error as i32).to_string());
            }
            let instance = Self(handle);
            if error == ERROR_ALREADY_EXISTS {
                return Err(
                    "O Pulso já está aberto. Procure o ícone na área de notificação.".into(),
                );
            }
            Ok(instance)
        }
    }
}

impl Drop for Instance {
    fn drop(&mut self) {
        unsafe { CloseHandle(self.0) };
    }
}

struct WindowGuard(HWND);

impl Drop for WindowGuard {
    fn drop(&mut self) {
        unsafe {
            KillTimer(self.0, 1);
            DestroyWindow(self.0);
        }
    }
}

fn create_window(view: &RefCell<View>) -> Result<HWND, String> {
    let (width, height) = view.borrow().appearance.dimensions();
    unsafe {
        let instance = GetModuleHandleW(null());
        let name = wide("PulsoOverlay");
        let mut class: WNDCLASSEXW = zeroed();
        class.cbSize = size_of::<WNDCLASSEXW>() as u32;
        class.lpfnWndProc = Some(window_proc);
        class.hInstance = instance;
        class.lpszClassName = name.as_ptr();
        if RegisterClassExW(&class) == 0 {
            return Err(Error::last_os_error().to_string());
        }
        let window = CreateWindowExW(
            WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW,
            name.as_ptr(),
            wide("Pulso").as_ptr(),
            WS_POPUP,
            0,
            0,
            width,
            height,
            null_mut(),
            null_mut(),
            instance,
            null(),
        );
        if window.is_null() {
            return Err(Error::last_os_error().to_string());
        }
        let guard = WindowGuard(window);
        SetWindowLongPtrW(
            window,
            GWLP_USERDATA,
            (view as *const RefCell<View>) as isize,
        );
        if SetLayeredWindowAttributes(window, 0, 237, LWA_ALPHA) == 0 {
            return Err(Error::last_os_error().to_string());
        }
        std::mem::forget(guard);
        Ok(window)
    }
}

unsafe extern "system" fn window_proc(window: HWND, message: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    unsafe {
        match message {
            WM_ERASEBKGND => 1,
            WM_NCHITTEST => HTTRANSPARENT as LRESULT,
            WM_DISPLAYCHANGE | WM_DPICHANGED | WM_SETTINGCHANGE => {
                PostMessageW(window, DISPLAYS_CHANGED, 0, 0);
                DefWindowProcW(window, message, w, l)
            }
            WM_CLOSE => {
                PostQuitMessage(0);
                0
            }
            WM_PAINT => {
                let mut paint: PAINTSTRUCT = zeroed();
                let dc = BeginPaint(window, &mut paint);
                let view = GetWindowLongPtrW(window, GWLP_USERDATA) as *const RefCell<View>;
                if let Some(view) = view.as_ref().and_then(|view| view.try_borrow().ok()) {
                    if let Ok(mut surface) = view.surface.try_borrow_mut() {
                        surface.paint(dc, &view);
                    }
                }
                EndPaint(window, &paint);
                0
            }
            _ => DefWindowProcW(window, message, w, l),
        }
    }
}

fn scale(value: i32, dpi: i32) -> i32 {
    (value * dpi + 48) / 96
}

fn overlay_origin(area: RECT, width: i32, height: i32, inset: i32, position: usize) -> (i32, i32) {
    let right = area.right - width;
    let bottom = area.bottom - height;
    let left = match position {
        1 | 3 => area.left + inset,
        4 | 5 => area.left + (right - area.left) / 2,
        _ => right - inset,
    };
    let top = match position {
        2 | 3 | 5 => bottom - inset,
        _ => area.top + inset,
    };
    (
        left.clamp(area.left, right.max(area.left)),
        top.clamp(area.top, bottom.max(area.top)),
    )
}

#[cfg(test)]
mod placement_tests {
    use super::overlay_origin;
    use windows_sys::Win32::Foundation::RECT;

    #[test]
    fn places_overlay_inside_work_area_of_screen_to_the_left() {
        let area = RECT {
            left: -1920,
            top: -60,
            right: 0,
            bottom: 980,
        };
        assert_eq!(overlay_origin(area, 330, 334, 14, 0), (-344, -46));
        assert_eq!(overlay_origin(area, 330, 334, 14, 3), (-1906, 632));
        assert_eq!(overlay_origin(area, 916, 140, 14, 4), (-1418, -46));
        assert_eq!(overlay_origin(area, 916, 140, 14, 5), (-1418, 826));
    }

    #[test]
    fn keeps_origin_inside_an_area_smaller_than_the_overlay() {
        let area = RECT {
            left: -240,
            top: -20,
            right: 0,
            bottom: 160,
        };
        for position in 0..6 {
            assert_eq!(overlay_origin(area, 330, 334, 14, position), (-240, -20));
        }
    }
}

pub(crate) const fn rgb(r: u8, g: u8, b: u8) -> COLORREF {
    r as u32 | (g as u32) << 8 | (b as u32) << 16
}

pub(crate) const BACK: COLORREF = rgb(18, 22, 29);
pub(crate) const CARD: COLORREF = rgb(27, 34, 44);
pub(crate) const WHITE: COLORREF = rgb(239, 246, 250);

#[derive(Default)]
struct Surface {
    buffer: Option<BackBuffer>,
    fonts: FontCache,
}

impl Surface {
    fn paint(&mut self, dc: HDC, view: &View) {
        let (width, height) = view.appearance.dimensions();
        let width = scale(width, view.dpi);
        let height = scale(height, view.dpi);
        let family = view.appearance.family();
        if self.fonts.family != family || self.fonts.dpi != view.dpi {
            self.fonts = FontCache {
                family,
                dpi: view.dpi,
                fonts: RefCell::default(),
            };
        }
        if self
            .buffer
            .as_ref()
            .is_none_or(|buffer| buffer.width != width || buffer.height != height)
        {
            self.buffer = BackBuffer::new(dc, width, height);
        }
        if let Some(buffer) = &self.buffer {
            draw(buffer.dc, view, &self.fonts);
            unsafe { BitBlt(dc, 0, 0, width, height, buffer.dc, 0, 0, SRCCOPY) };
        } else {
            draw(dc, view, &self.fonts);
        }
    }
}

struct BackBuffer {
    dc: HDC,
    bitmap: HBITMAP,
    previous: HGDIOBJ,
    width: i32,
    height: i32,
}

impl BackBuffer {
    fn new(target: HDC, width: i32, height: i32) -> Option<Self> {
        unsafe {
            let dc = CreateCompatibleDC(target);
            if dc.is_null() {
                return None;
            }
            let bitmap = CreateCompatibleBitmap(target, width, height);
            if bitmap.is_null() {
                DeleteDC(dc);
                return None;
            }
            let previous = SelectObject(dc, bitmap);
            if previous.is_null() || previous as isize == -1 {
                DeleteObject(bitmap);
                DeleteDC(dc);
                return None;
            }
            Some(Self {
                dc,
                bitmap,
                previous,
                width,
                height,
            })
        }
    }
}

impl Drop for BackBuffer {
    fn drop(&mut self) {
        unsafe {
            SelectObject(self.dc, self.previous);
            DeleteObject(self.bitmap);
            DeleteDC(self.dc);
        }
    }
}

#[derive(Default)]
pub(crate) struct FontCache {
    family: &'static str,
    dpi: i32,
    fonts: RefCell<HashMap<(i32, i32), HFONT>>,
}

impl FontCache {
    fn font(&self, height: i32, weight: i32) -> HFONT {
        *self
            .fonts
            .borrow_mut()
            .entry((height, weight))
            .or_insert_with(|| create_font(self.family, height, weight))
    }
}

impl Drop for FontCache {
    fn drop(&mut self) {
        unsafe {
            for font in self.fonts.get_mut().values().filter(|font| !font.is_null()) {
                DeleteObject(*font);
            }
        }
    }
}

fn create_font(family: &str, height: i32, weight: i32) -> HFONT {
    unsafe {
        CreateFontW(
            -height,
            0,
            0,
            0,
            weight,
            0,
            0,
            0,
            DEFAULT_CHARSET.into(),
            0,
            0,
            ANTIALIASED_QUALITY.into(),
            0,
            wide(family).as_ptr(),
        )
    }
}

pub(crate) struct Canvas<'a> {
    pub(crate) dc: HDC,
    pub(crate) dpi: i32,
    pub(crate) fonts: Option<&'a FontCache>,
}

impl Canvas<'_> {
    fn fan(&self, x: i32, y: i32, size: i32, phase: f64, color: COLORREF) {
        let paint = |value: f64| (value * self.dpi as f64 / 96.0).round() as i32;
        let radius = f64::from(size) / 2.0;
        unsafe {
            let previous_pen = SelectObject(self.dc, GetStockObject(NULL_PEN));
            let previous_brush = SelectObject(self.dc, GetStockObject(DC_BRUSH));
            SetDCBrushColor(self.dc, color);
            for blade in 0..3 {
                let angle = phase + f64::from(blade) * std::f64::consts::TAU / 3.0;
                let (sin, cos) = angle.sin_cos();
                let points = [
                    (0.16, -0.09),
                    (0.63, -0.54),
                    (0.94, -0.27),
                    (0.81, 0.28),
                    (0.30, 0.30),
                ]
                .map(|(dx, dy)| POINT {
                    x: paint(f64::from(x) + radius + radius * (dx * cos - dy * sin)),
                    y: paint(f64::from(y) + radius + radius * (dx * sin + dy * cos)),
                });
                Polygon(self.dc, points.as_ptr(), points.len() as i32);
            }
            SelectObject(self.dc, previous_brush);
            SelectObject(self.dc, previous_pen);
        }
        self.round((x + size / 2 - 2, y + size / 2 - 2, 4, 4), 4, color);
    }

    fn peak_bar(
        &self,
        (x, y, width): (i32, i32, i32),
        sample: (Option<f64>, Option<f64>, Option<f64>),
        label: &str,
        ink: COLORREF,
        theme: &crate::appearance::Theme,
    ) {
        let (value, peak, ceiling) = sample;
        self.text((x, y, width), 10, 600, theme.muted, label);
        self.round((x, y + 14, width, 4), 4, theme.line);
        let Some(maximum) = ceiling.or(peak).filter(|max| *max > 0.0) else {
            return;
        };
        let pixels =
            |value: f64| (f64::from(width) * (value / maximum).clamp(0.0, 1.0)).round() as i32;
        if let Some(value) = value {
            let fill = pixels(value);
            if fill > 0 {
                self.round((x, y + 14, fill, 4), 4, ink);
            }
        }
        if let Some(peak) = peak {
            let marker = pixels(peak).clamp(0, width - 1);
            self.fill(x + marker, y + 12, 1, 8, theme.text);
        }
    }

    pub(crate) fn fill(&self, x: i32, y: i32, width: i32, height: i32, color: COLORREF) {
        let s = |v| scale(v, self.dpi);
        let rect = RECT {
            left: s(x),
            top: s(y),
            right: s(x + width),
            bottom: s(y + height),
        };
        unsafe {
            SetDCBrushColor(self.dc, color);
            FillRect(self.dc, &rect, GetStockObject(DC_BRUSH));
        }
    }

    pub(crate) fn round(&self, bounds: (i32, i32, i32, i32), radius: i32, color: COLORREF) {
        let (x, y, width, height) = bounds;
        let s = |v| scale(v, self.dpi);
        unsafe {
            let previous_brush = SelectObject(self.dc, GetStockObject(DC_BRUSH));
            let previous_pen = SelectObject(self.dc, GetStockObject(NULL_PEN));
            SetDCBrushColor(self.dc, color);
            RoundRect(
                self.dc,
                s(x),
                s(y),
                s(x + width),
                s(y + height),
                s(radius),
                s(radius),
            );
            SelectObject(self.dc, previous_pen);
            SelectObject(self.dc, previous_brush);
        }
    }

    fn text(&self, bounds: (i32, i32, i32), size: i32, weight: i32, color: COLORREF, value: &str) {
        let (x, y, width) = bounds;
        let s = |v| scale(v, self.dpi);
        let font = self.fonts.map_or_else(
            || create_font("Segoe UI", s(size), weight),
            |fonts| fonts.font(s(size), weight),
        );
        let mut rect = RECT {
            left: s(x),
            top: s(y),
            right: s(x + width),
            bottom: s(y + size + 12),
        };
        let value = wide(value);
        unsafe {
            let previous = if font.is_null() {
                null_mut()
            } else {
                SelectObject(self.dc, font)
            };
            SetBkMode(self.dc, TRANSPARENT as i32);
            SetTextColor(self.dc, color);
            DrawTextW(
                self.dc,
                value.as_ptr(),
                value.len() as i32 - 1,
                &mut rect,
                DT_TOP | DT_SINGLELINE | DT_END_ELLIPSIS | DT_NOPREFIX,
            );
            if !font.is_null() {
                SelectObject(self.dc, previous);
                if self.fonts.is_none() {
                    DeleteObject(font);
                }
            }
        }
    }

    fn chart(
        &self,
        bounds: (i32, i32, i32, i32),
        history: &[f64],
        accent: COLORREF,
        line: COLORREF,
    ) {
        let (left, top, width, height) = bounds;
        let bottom = top + height;
        self.fill(left, bottom + 1, width, 1, line);
        self.fill(left, top + (height + 1) / 2 + 1, width, 1, line);
        if history.len() < 2 {
            return;
        }
        let peak = history.iter().copied().fold(25.0, f64::max);
        let mut points = [POINT { x: 0, y: 0 }; HISTORY];
        let count = history.len().min(HISTORY);
        for (index, (point, value)) in points.iter_mut().zip(history).enumerate() {
            let x = left + index as i32 * (width - 1) / (count as i32 - 1);
            let y = bottom - (value / peak * f64::from(height)).round() as i32;
            *point = POINT {
                x: scale(x, self.dpi),
                y: scale(y, self.dpi),
            };
        }
        unsafe {
            let pen = CreatePen(PS_SOLID, scale(1, self.dpi), accent);
            if !pen.is_null() {
                let previous = SelectObject(self.dc, pen);
                Polyline(self.dc, points.as_ptr(), count as i32);
                SelectObject(self.dc, previous);
                DeleteObject(pen);
            }
        }
    }
}

fn metric(value: Option<f64>, precision: usize, unit: &str) -> String {
    value.map_or_else(
        || "—".to_owned(),
        |value| format!("{value:.precision$}").replace('.', ",") + unit,
    )
}

fn formatted_sample(field: Metric, value: Option<f64>) -> String {
    let (precision, unit) = match field {
        Metric::Fps => (0, ""),
        Metric::Frame => (2, " ms"),
        Metric::Cpu | Metric::Gpu => (0, "%"),
        Metric::Ram | Metric::GameRam | Metric::Vram => (1, " GiB"),
        Metric::CpuClock => (2, " GHz"),
        Metric::GpuClock | Metric::VramClock => (0, " MHz"),
        Metric::RadiatorFan | Metric::GpuFan => (0, " RPM"),
        _ => (0, " °C"),
    };
    metric(value, precision, unit)
}

fn indicator_color(level: Level) -> COLORREF {
    match level {
        Level::Green => rgb(125, 231, 154),
        Level::Yellow => rgb(255, 222, 121),
        Level::Orange => rgb(255, 169, 101),
        Level::Red => rgb(255, 121, 140),
    }
}

fn draw_fps_card(
    canvas: &Canvas,
    view: &View,
    (left, top, width): (i32, i32, i32),
    compact: bool,
    dashboard: bool,
    fps_color: COLORREF,
) {
    let theme = view.appearance.palette();
    let frames = view.frames.as_ref();
    let columns = if view.appearance.show_low { 3 } else { 2 };
    let column = width / columns;
    let (title_y, number_y, api_y, title_size, number_size) = if compact {
        (2, 13, 29, 10, 15)
    } else if dashboard {
        (11, 32, 75, 15, 32)
    } else {
        (7, 23, 53, 11, if column < 56 { 17 } else { 22 })
    };
    for (index, (label, value)) in [
        ("FPS", frames.and_then(|frame| frame.fps)),
        ("Média", frames.and_then(|frame| frame.average_fps)),
        ("1% low", frames.and_then(|frame| frame.low_fps)),
    ]
    .into_iter()
    .take(columns as usize)
    .enumerate()
    {
        let x = left + index as i32 * column;
        canvas.text(
            (x, top + title_y, column - 2),
            title_size,
            600,
            theme.muted,
            label,
        );
        canvas.text(
            (x, top + number_y, column - 2),
            number_size,
            700,
            if index == 0 { fps_color } else { theme.text },
            &metric(value, 0, ""),
        );
    }
    let api = frames
        .and_then(|frame| frame.api)
        .map_or("API —", GraphicsApi::label);
    if compact {
        canvas.text((left, top + api_y, width), 9, 600, theme.muted, api);
    } else {
        canvas.round((left, top + api_y, 53, 19), 7, theme.line);
        canvas.text((left + 6, top + api_y + 1, 44), 11, 600, theme.text, api);
    }
}

fn draw(dc: HDC, view: &View, fonts: &FontCache) {
    let canvas = Canvas {
        dc,
        dpi: view.dpi,
        fonts: Some(fonts),
    };
    let appearance = view.appearance;
    let accent = appearance.accent();
    let theme = appearance.palette();
    let (width, height) = appearance.dimensions();
    let grid = appearance.grid();
    let dashboard = appearance.layout == 2;
    let hardware_columns = appearance.hardware_columns(&grid);
    let compact =
        appearance.layout == crate::appearance::COMPACT_LAYOUT || hardware_columns.is_some();
    let frames = view.frames.as_ref();
    let history = frames.map_or(&[][..], |frame| frame.history.as_slice());
    let peak = history.iter().copied().max_by(f64::total_cmp);
    canvas.fill(0, 0, width, height, theme.background);
    canvas.round(
        (
            grid.margin,
            if dashboard {
                23
            } else if compact {
                14
            } else {
                17
            },
            8,
            8,
        ),
        8,
        if view.recording {
            rgb(255, 110, 130)
        } else {
            accent
        },
    );
    canvas.text(
        (
            grid.margin + 15,
            if dashboard {
                14
            } else if compact {
                9
            } else {
                12
            },
            110,
        ),
        if dashboard { 25 } else { 14 },
        700,
        theme.text,
        "Pulso",
    );
    let status = if view.recording {
        "Gravando benchmark"
    } else if view.demo {
        "Dados de demonstração"
    } else {
        &view.status
    };
    if dashboard {
        canvas.text(
            (grid.margin + 15, 49, width - 270),
            14,
            500,
            theme.muted,
            if view.game_name.is_empty() {
                status
            } else {
                &view.game_name
            },
        );
        canvas.text(
            (width - 249, 20, 218),
            14,
            600,
            if view.recording { accent } else { theme.muted },
            status,
        );
        if appearance.metrics.shows(Metric::Frame) {
            canvas.round((22, 80, width - 44, 142), 18, theme.card);
            canvas.text(
                (39, 92, width - 310),
                16,
                600,
                theme.text,
                "Tempo de frame · histórico recente",
            );
            let detail = format!("Pico  {}", metric(peak, 2, " ms"));
            canvas.text((width - 247, 94, 205), 14, 600, theme.muted, &detail);
            canvas.chart((39, 132, width - 78, 65), history, accent, theme.line);
        }
    } else if width > 160 {
        canvas.text(
            (80, if compact { 10 } else { 13 }, width - 94),
            11,
            500,
            theme.muted,
            status,
        );
    }

    use crate::metrics::HardwareGroup;
    let h = &view.hardware;
    let cpu = view.cpu_name.as_deref().unwrap_or("CPU");
    let gpu = if h.gpu_name.is_empty() {
        "GPU"
    } else {
        &h.gpu_name
    };
    let groups = [HardwareGroup::Cpu, HardwareGroup::Gpu];
    let bounds = groups.map(|group| hardware_columns.as_ref()?.bounds(group, &grid));
    for (group, title, model) in [
        (HardwareGroup::Cpu, "CPU", cpu),
        (HardwareGroup::Gpu, "GPU", gpu),
    ] {
        if let Some((x, y, width, height)) = bounds[group as usize] {
            let color = appearance.group_color(group);
            canvas.round(
                (x, y, width, height),
                9,
                crate::ui_paint::mix(theme.card, color, 7),
            );
            canvas.round((x + 8, y + 8, 3, 23), 3, color);
            canvas.text((x + 18, y + 4, width - 27), 14, 700, color, title);
            if model != title {
                canvas.text((x + 18, y + 21, width - 27), 11, 500, theme.text, model);
            }
        }
    }

    let general_top = hardware_columns
        .as_ref()
        .map_or(grid.top, |columns| columns.general_top(&grid));
    let mut general = 0;
    let mut group_rows = [0; 2];
    for field in appearance.metrics.visible() {
        let group = field.hardware_group();
        let group_bounds =
            group.and_then(|group| bounds[group as usize].map(|bounds| (group as usize, bounds)));
        let (x, y, card_width) = if let Some((group, (x, top, width, _))) = group_bounds {
            let row = &mut group_rows[group];
            let y = top
                + crate::appearance::HARDWARE_HEADER_HEIGHT
                + *row * (grid.card_height + grid.gap);
            *row += 1;
            canvas.fill(x + 8, y - 2, width - 16, 1, theme.line);
            (x + 5, y, width - 10)
        } else {
            let x = grid.margin + (general % grid.columns) * (grid.card_width + grid.gap);
            let y = general_top + (general / grid.columns) * (grid.card_height + grid.gap);
            general += 1;
            canvas.round(
                (x, y, grid.card_width, grid.card_height),
                if dashboard {
                    18
                } else if compact {
                    6
                } else {
                    12
                },
                theme.card,
            );
            if let Some(group) = group {
                canvas.round((x + 3, y + 7, 2, 12), 2, appearance.group_color(group));
            }
            (x, y, grid.card_width)
        };
        let label_color = group.map_or(theme.muted, |group| appearance.group_color(group));
        let current = view.sample(field);
        let thermal_limit = field
            .thermal_slot()
            .and_then(|slot| view.thermal_limits[slot]);
        let level = if field == Metric::Fps {
            view.fps_level.level
        } else {
            heat_level(current, thermal_limit)
        };
        let value_color = level.map_or(theme.text, indicator_color);
        let (label, detail) = match field {
            Metric::Fps => ("FPS", String::new()),
            Metric::Frame => (
                "Tempo do frame",
                format!("Pico recente  {}", metric(peak, 2, " ms")),
            ),
            Metric::Cpu => (cpu, metric(h.cpu_watts, 1, " W")),
            Metric::Gpu => (gpu, metric(h.gpu_watts, 1, " W")),
            Metric::Ram => (
                "RAM do sistema",
                format!("Total  {}", metric(view.ram_total_gib, 1, " GiB")),
            ),
            Metric::GameRam => ("RAM do jogo", "Memória residente".to_owned()),
            Metric::Vram => (
                "VRAM",
                format!("Total  {}", metric(h.vram_total_gib, 1, " GiB")),
            ),
            Metric::CpuTemperature => ("Temperatura da CPU", cpu.to_owned()),
            Metric::GpuTemperature => ("Temperatura da GPU", gpu.to_owned()),
            Metric::GpuHotspot => ("Hotspot da GPU", gpu.to_owned()),
            Metric::VramTemperature => ("Temperatura da VRAM", gpu.to_owned()),
            Metric::CpuClock => ("Frequência da CPU", "Núcleo mais rápido".to_owned()),
            Metric::GpuClock => ("Clock da GPU", gpu.to_owned()),
            Metric::VramClock => ("Clock da VRAM", gpu.to_owned()),
            Metric::RadiatorFan => (
                "Ventoinha do radiador",
                view.radiator()
                    .map_or_else(|| "Sensor indisponível".to_owned(), |fan| fan.label.clone()),
            ),
            Metric::GpuFan => ("Ventoinhas da GPU", "Maior rotação".to_owned()),
        };
        let detail = thermal_limit.map_or(detail, |limit| {
            format!("Limite  {}", metric(Some(limit), 0, " °C"))
        });
        let inset = if dashboard {
            17
        } else if compact {
            7
        } else {
            10
        };
        let left = x + inset;
        let text_width = card_width - 2 * inset;
        let fan = match field {
            Metric::RadiatorFan => Some(view.fan_phase[0]),
            Metric::GpuFan => Some(view.fan_phase[1]),
            _ => None,
        };
        let fan_size = if dashboard { 27 } else { 18 };
        let value_width = text_width - if fan.is_some() { fan_size + 4 } else { 0 };
        if let Some(phase) = fan {
            let top = if dashboard {
                38
            } else if compact {
                17
            } else {
                28
            };
            canvas.fan(
                left + text_width - fan_size,
                y + top,
                fan_size,
                phase,
                label_color,
            );
        }
        if appearance.show_graphs {
            let top = y + grid.card_height - crate::appearance::GRAPH_HEIGHT - 2;
            let observed = view.peaks.values[field as usize];
            let ceiling = match field {
                Metric::Cpu | Metric::Gpu => Some(100.0),
                Metric::Ram => view.ram_total_gib,
                Metric::Vram => h.vram_total_gib,
                _ => thermal_limit,
            };
            let power = match field {
                Metric::Cpu => Some((h.cpu_watts, view.peaks.watts[HardwareGroup::Cpu as usize])),
                Metric::Gpu => Some((h.gpu_watts, view.peaks.watts[HardwareGroup::Gpu as usize])),
                _ => None,
            };
            let primary_width = if power.is_some() {
                (text_width - 8) / 2
            } else {
                text_width
            };
            canvas.peak_bar(
                (left, top, primary_width),
                (current, observed, ceiling),
                &format!("Máx. {}", formatted_sample(field, observed)),
                level.map_or(
                    group.map_or(accent, |group| appearance.group_color(group)),
                    indicator_color,
                ),
                theme,
            );
            if let Some((current, peak)) = power {
                canvas.peak_bar(
                    (
                        left + primary_width + 8,
                        top,
                        text_width - primary_width - 8,
                    ),
                    (current, peak, None),
                    &format!("Máx. {}", metric(peak, 0, " W")),
                    label_color,
                    theme,
                );
            }
        }
        if field == Metric::Fps {
            draw_fps_card(
                &canvas,
                view,
                (left, y, text_width),
                compact,
                dashboard,
                value_color,
            );
            continue;
        }
        let value = formatted_sample(field, current);
        if compact {
            let label = match field {
                Metric::Cpu | Metric::Gpu if group_bounds.is_some() => "Uso",
                Metric::Cpu => "CPU",
                Metric::Gpu => "GPU",
                Metric::Ram => "RAM sist.",
                Metric::GameRam => "RAM jogo",
                Metric::CpuTemperature => "Temp. CPU",
                Metric::GpuTemperature => "Temp. GPU",
                Metric::VramTemperature => "Temp. VRAM",
                _ => label,
            };
            let detail = match field {
                Metric::Cpu | Metric::Gpu | Metric::Ram | Metric::Vram => detail.as_str(),
                _ => "",
            };
            let label_width = if detail.is_empty() { text_width } else { 48 };
            canvas.text((left, y + 4, label_width), 11, 600, label_color, label);
            canvas.text((left, y + 17, value_width), 16, 700, value_color, &value);
            if !detail.is_empty() {
                canvas.text(
                    (left + label_width, y + 4, text_width - label_width),
                    11,
                    600,
                    theme.muted,
                    detail,
                );
            }
            continue;
        }
        canvas.text(
            (left, y + if dashboard { 11 } else { 7 }, text_width),
            if dashboard { 15 } else { 11 },
            600,
            label_color,
            label,
        );
        canvas.text(
            (left, y + if dashboard { 32 } else { 23 }, value_width),
            if dashboard { 34 } else { 22 },
            700,
            value_color,
            &value,
        );
        if field == Metric::Frame && !dashboard {
            canvas.chart((left, y + 57, text_width, 12), history, accent, theme.line);
        } else {
            canvas.text(
                (left, y + if dashboard { 77 } else { 55 }, text_width),
                if dashboard { 15 } else { 11 },
                500,
                theme.muted,
                &detail,
            );
        }
    }
}

pub(crate) fn draw_preview(dc: HDC, bounds: RECT, appearance: Appearance) {
    let (width, height) = appearance.dimensions();
    let max_dpi =
        ((bounds.right - bounds.left) * 96 / width).min((bounds.bottom - bounds.top) * 96 / height);
    let max_scale = crate::appearance::SCALES.last().expect("overlay scales").1;
    let dpi = appearance.scaled_dpi(max_dpi * 100 / max_scale);
    if dpi < 1 {
        return;
    }
    let width = scale(width, dpi);
    let height = scale(height, dpi);
    let Some(buffer) = BackBuffer::new(dc, width, height) else {
        return;
    };
    let mut view = View {
        appearance,
        dpi,
        demo: true,
        ..View::default()
    };
    update_demo(&mut view, 1.0);
    let now = Instant::now();
    view.update_indicators(now - Duration::from_secs(1), 0.0);
    view.update_indicators(now, 0.3);
    let fonts = FontCache {
        family: appearance.family(),
        dpi,
        fonts: RefCell::default(),
    };
    draw(buffer.dc, &view, &fonts);
    unsafe {
        let saved = SaveDC(dc);
        let x = bounds.left + (bounds.right - bounds.left - width) / 2;
        let y = bounds.top + (bounds.bottom - bounds.top - height) / 2;
        let region = CreateRoundRectRgn(
            x,
            y,
            x + width + 1,
            y + height + 1,
            scale(CORNER, dpi),
            scale(CORNER, dpi),
        );
        if saved != 0 && !region.is_null() {
            ExtSelectClipRgn(dc, region, RGN_AND);
        }
        AlphaBlend(
            dc,
            x,
            y,
            width,
            height,
            buffer.dc,
            0,
            0,
            width,
            height,
            BLENDFUNCTION {
                BlendOp: AC_SRC_OVER as u8,
                BlendFlags: 0,
                SourceConstantAlpha: appearance.alpha(),
                AlphaFormat: 0,
            },
        );
        if saved != 0 {
            RestoreDC(dc, saved);
        }
        if !region.is_null() {
            DeleteObject(region);
        }
    }
}

fn update_demo(view: &mut View, seconds: f64) {
    let history: Vec<f64> = (0..90)
        .map(|i| {
            let phase = i as f64 * 0.23 + seconds * 2.0;
            8.0 + 1.3 * phase.sin() + 7.5 * phase.cos().max(0.0).powi(24)
        })
        .collect();
    view.frames = Some(FrameStats {
        fps: Some(1000.0 * history.len() as f64 / history.iter().sum::<f64>()),
        average_fps: Some(109.0),
        frame_ms: history.last().copied(),
        history,
        api: Some(GraphicsApi::Dxgi),
        low_fps: Some(68.0),
    });
    view.cpu_percent = Some(38.0 + seconds.floor().sin() * 6.0);
    if view.hardware.gpu_name.is_empty() {
        view.cpu_name = Some("AMD Ryzen 7 7800X3D".into());
        view.hardware.gpu_name = "NVIDIA GeForce RTX 4070".into();
    }
    view.ram_gib = Some(11.2);
    view.ram_total_gib = Some(32.0);
    view.game_ram_gib = Some(4.6);
    view.hardware.cpu_watts = Some(46.2);
    view.hardware.cpu_temperature = Some(62.0);
    view.thermal_limits = [Some(89.0), Some(90.0), Some(105.0), Some(105.0)];
    view.hardware.cpu_clock_mhz = Some(4850.0);
    if view.hardware.cooler_fans.is_empty() {
        view.hardware.radiator_id = "/demo/radiator".to_owned();
        view.hardware.cooler_fans.push(sensors::FanSensor {
            id: view.hardware.radiator_id.clone(),
            label: "Radiador · demonstração".to_owned(),
            rpm: Some(1240.0),
        });
    }
    view.hardware.gpu_temperature = Some(57.0);
    view.hardware.gpu_hotspot = Some(72.0);
    view.hardware.vram_temperature = Some(65.0);
    view.hardware.gpu_clock_mhz = Some(2460.0);
    view.hardware.vram_clock_mhz = Some(1313.0);
    view.hardware.gpu_fan_rpm = Some(1440.0);
    view.hardware.gpu_percent = Some(92.0 + seconds.cos() * 4.0);
    view.hardware.gpu_watts = Some(175.1);
    view.hardware.vram_gib = Some(6.2);
    view.hardware.vram_total_gib = Some(12.0);
}
