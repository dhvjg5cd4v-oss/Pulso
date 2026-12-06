use crate::appearance::Appearance;
use crate::displays;
use crate::frames::{FrameStats, Frames, GraphicsApi, HISTORY, read_capture};
use crate::hotkeys::{Chord, EXIT, Hotkeys, SELECT, TOGGLE};
use crate::league::{LeagueFollow, LeagueProcess};
use crate::panel::{self, Panel};
use crate::sensors::{self, CpuPowerState, HardwareFeed, HardwareSensors, SystemSensors};
use crate::updater::{Update, UpdateEvent};
use crate::window_picker;
use crate::{
    preferences::{self, Profiles},
    startup,
};
use std::cell::RefCell;
use std::collections::HashMap;
use std::io::{BufRead, BufReader, Error};
use std::mem::{size_of, zeroed};
use std::os::windows::ffi::OsStrExt;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::ptr::{null, null_mut};
use std::sync::mpsc::TryRecvError;
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::System::Diagnostics::ToolHelp::*;
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::Threading::*;
use windows_sys::Win32::UI::HiDpi::*;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::*;
use windows_sys::Win32::UI::Shell::ShellExecuteW;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

const CORNER: i32 = 18;
const INSET: i32 = 14;
const DISPLAYS_CHANGED: u32 = WM_APP + 5;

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
    session: String,
    executable: PathBuf,
    pid: u32,
    name: String,
    profile: Option<String>,
    started: Instant,
}

impl Capture {
    fn start(executable: &Path, target: ProcessIdentity) -> Result<Self, String> {
        let pid = target.pid;
        let session = format!("Pulso-{}", std::process::id());
        let mut child = quiet_command(executable)
            .args([
                "--process_id",
                &pid.to_string(),
                "--session_name",
                &session,
                "--stop_existing_session",
                "--output_stdout",
                "--v1_metrics",
                "--no_track_display",
                "--no_track_gpu",
                "--no_track_input",
                "--terminate_on_proc_exit",
            ])
            .stdout(Stdio::piped())
            .spawn()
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
            session,
            executable: executable.to_owned(),
            pid,
            name: target.name,
            profile: target.path.map(|path| path.to_lowercase()),
            started: Instant::now(),
        })
    }
}

impl Drop for Capture {
    fn drop(&mut self) {
        // Stopping the trace first lets PresentMon flush and release the ETW session.
        let _ = quiet_command(&self.executable)
            .args([
                "--session_name",
                &self.session,
                "--terminate_existing_session",
            ])
            .status();
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

struct SensorProcess {
    child: Child,
    feed: HardwareFeed,
}

impl SensorProcess {
    fn start(root: &Path, pid: u32, gpu: &str) -> Option<Self> {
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
        let mut child = command.spawn().ok()?;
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
        Some(Self { child, feed })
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
    hardware: HardwareSensors,
    status: String,
    demo: bool,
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
    let start_hidden = std::env::args_os().any(|arg| arg == "--tray");
    let root = std::env::current_exe()
        .map_err(|e| e.to_string())?
        .parent()
        .ok_or("Pasta do Pulso indisponível.")?
        .to_owned();
    let presentmon = root.join("dependencias/PresentMon.exe");
    unsafe { SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) };
    let mut appearance = Appearance::load();
    let installed_ram = sensors::installed_ram_gib();
    let view = RefCell::new(View {
        appearance,
        cpu_name: sensors::cpu_name(),
        dpi: 96,
        demo,
        ..View::default()
    });
    let window = create_window(&view)?;
    let _window_guard = WindowGuard(window);
    let monitor_id = preferences::read("monitor.txt").trim().to_owned();
    let mut monitor = displays::preferred(&monitor_id);
    let mut panel = Panel::open(appearance, start_hidden, monitor_id)?;
    panel.set_monitor_label(monitor.as_ref());
    let mut profiles = Profiles::load();
    let mut gpu_id = preferences::read("gpu.txt").trim().to_owned();
    panel.set_gpus(&[], &gpu_id, "");
    unsafe { SetLayeredWindowAttributes(window, 0, appearance.alpha(), LWA_ALPHA) };
    let mut hotkeys = Hotkeys::open(window);
    let mut editing_shortcut = None;
    panel.set_shortcuts(&hotkeys.labels(), None);
    let mut updater = None::<Update>;
    let mut capture = None::<Capture>;
    let mut league = LeagueFollow::default();
    let mut system = SystemSensors::default();
    let mut hardware = None;
    let mut enabled = true;
    let mut location = None;
    let mut last_target_window = null_mut();
    let start = Instant::now();

    let hardware_library =
        root.join("dependencias/LibreHardwareMonitor/LibreHardwareMonitorLib.dll");
    let mut dependencies_missing = !demo && (!presentmon.is_file() || !hardware_library.is_file());
    update_panel(
        &mut panel,
        demo,
        dependencies_missing,
        None,
        false,
        false,
        enabled,
        false,
        monitor.is_some(),
        &view.borrow(),
    );

    unsafe {
        if SetTimer(window, 1, 100, None) == 0 {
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
            match event.message {
                WM_HOTKEY if global_action == Some(EXIT) => break,
                panel::ACTION if event.wParam == panel::QUIT => break,
                WM_HOTKEY if global_action == Some(TOGGLE) => enabled = !enabled,
                panel::ACTION if event.wParam == panel::TOGGLE => enabled = !enabled,
                panel::ACTION if event.wParam == panel::CPU_HELP => show_cpu_help(panel.window),
                panel::ACTION if event.wParam == panel::UPDATE => {
                    if updater.is_none() {
                        match Update::start(&root, demo) {
                            Ok(update) => {
                                updater = Some(update);
                                panel.set_updating(true);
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
                    if let Err(error) = hotkeys.reset() {
                        message(&error);
                    }
                    panel.set_shortcuts(&hotkeys.labels(), None);
                }
                panel::ACTION if event.wParam == panel::STARTUP => {
                    if let Err(error) = startup::set_enabled(!startup::enabled()) {
                        message(&format!(
                            "Não foi possível alterar a inicialização. {error}"
                        ));
                    }
                    panel.refresh_startup();
                }
                panel::MONITOR_CHANGED | DISPLAYS_CHANGED => {
                    let id = panel.monitor_id();
                    monitor = displays::preferred(&id);
                    panel.set_monitor_label(monitor.as_ref());
                    if event.message == panel::MONITOR_CHANGED
                        && let Err(error) = preferences::write("monitor.txt", &id)
                    {
                        message(&format!("Não foi possível salvar o monitor. {error}"));
                    }
                }
                panel::ACTION => {
                    if (panel::CORNER_BASE..panel::CORNER_BASE + preferences::CORNERS.len())
                        .contains(&event.wParam)
                    {
                        let corner = event.wParam - panel::CORNER_BASE;
                        let profile = capture
                            .as_ref()
                            .and_then(|capture| capture.profile.as_deref());
                        let result = if let Some(profile) = profile {
                            profiles.set_corner(profile, corner)
                        } else {
                            appearance.corner = corner;
                            appearance.save()
                        };
                        if let Err(error) = result {
                            message(&format!("Não foi possível salvar a posição. {error}"));
                        }
                    } else if let Some(device) = panel.gpu_choice(event.wParam) {
                        if let Err(error) = preferences::write("gpu.txt", &device) {
                            message(&format!("Não foi possível salvar a GPU. {error}"));
                        } else {
                            gpu_id = device;
                            if let Some(capture) = &capture {
                                drop(hardware.take());
                                hardware = SensorProcess::start(&root, capture.pid, &gpu_id);
                            }
                        }
                    } else if let Some(action) = panel::shortcut_action(event.wParam) {
                        editing_shortcut = Some(action);
                        panel.set_shortcuts(&hotkeys.labels(), editing_shortcut);
                    } else if panel::apply_appearance_choice(&mut appearance, event.wParam) {
                        view.borrow_mut().appearance = appearance;
                        panel.set_appearance(appearance);
                        SetLayeredWindowAttributes(window, 0, appearance.alpha(), LWA_ALPHA);
                        if let Err(error) = appearance.save() {
                            message(&format!(
                                "A aparência foi aplicada, mas não pôde ser salva. {error}"
                            ));
                        }
                    }
                }
                WM_TIMER => {}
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

            if let Some(update) = updater.as_mut() {
                let outcome = match update.events.try_recv() {
                    Ok(event) => Some(event),
                    Err(TryRecvError::Disconnected) => Some(UpdateEvent::Error(
                        "O atualizador foi encerrado antes de responder.".into(),
                    )),
                    Err(TryRecvError::Empty) => None,
                };
                if let Some(outcome) = outcome {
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
                        }
                        UpdateEvent::Current => {
                            message("Você já está usando a versão mais recente do Pulso.")
                        }
                        UpdateEvent::Error(reason) => message(&reason),
                    }
                    updater = None;
                    panel.set_updating(false);
                }
            }

            if dependencies_missing {
                dependencies_missing = !presentmon.is_file() || !hardware_library.is_file();
            }
            let focused = foreground();
            let focused_pid = focused.map(|(_, pid)| pid);
            let requested = if let Some(pid) = selected_pid {
                if presentmon.is_file() {
                    let target = ProcessIdentity::read(pid);
                    league.select(pid, target.league());
                    enabled = true;
                    Some(target)
                } else {
                    message("Clique em Preparar no painel para instalar o PresentMon.");
                    None
                }
            } else {
                league
                    .check(focused_pid, capture.as_ref().map(|capture| capture.pid))
                    .map(ProcessIdentity::read)
                    .filter(|target| target.league() == LeagueProcess::Match)
            };
            if let Some(target) = requested {
                drop(capture.take());
                drop(hardware.take());
                if target.league() != LeagueProcess::Client {
                    let pid = target.pid;
                    match Capture::start(&presentmon, target) {
                        Ok(new_capture) => {
                            capture = Some(new_capture);
                            hardware = SensorProcess::start(&root, pid, &gpu_id);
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
            {
                let mut view = view.borrow_mut();
                if demo {
                    update_demo(&mut view, start.elapsed().as_secs_f64());
                } else if let Some(capture) = &capture {
                    if enabled {
                        system.refresh(Instant::now());
                    }
                    view.cpu_percent = system.cpu_percent;
                    view.ram_gib = system.ram_gib;
                    view.ram_total_gib = installed_ram.or(system.usable_ram_gib);
                    view.hardware = hardware
                        .as_ref()
                        .and_then(|process| sensors::snapshot(&process.feed))
                        .unwrap_or_default();
                    view.frames = if stopped {
                        None
                    } else {
                        capture.frames.lock().ok().and_then(|mut frames| {
                            frames.snapshot(Instant::now(), appearance.show_low)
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
                panel.set_gpus(
                    &view.hardware.gpu_choices,
                    &gpu_id,
                    &view.hardware.gpu_source,
                );
                update_panel(
                    &mut panel,
                    demo,
                    dependencies_missing,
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
            let profile = capture
                .as_ref()
                .and_then(|capture| capture.profile.as_deref());
            let corner = profiles.corner(profile, appearance.corner);
            panel.position_context(corner, profile.is_some());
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
            let mut dpi = appearance.scaled_dpi(if dpi == 0 { 96 } else { dpi as i32 });
            if appearance.layout != 0 {
                dpi = dpi
                    .min((area.right - area.left) * 96 / (logical_width + 2 * INSET))
                    .min((area.bottom - area.top) * 96 / (logical_height + 2 * INSET))
                    .max(1);
            }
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
    Ok(())
}

fn update_panel(
    panel: &mut Panel,
    demo: bool,
    dependencies_missing: bool,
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
        "Preparação inicial"
    } else if waiting_for_league {
        "Aguardando partida do LoL"
    } else if let Some(capture) = capture {
        &capture.name
    } else {
        "Aguardando seleção do jogo"
    };
    let detail = if dependencies_missing {
        "Clique em Preparar para instalar as dependências."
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
        dependencies_missing,
    );
}

fn cpu_status(view: &View, capturing: bool) -> &'static str {
    if view.demo {
        "Potência da CPU · simulada"
    } else {
        match view.hardware.cpu_power_state {
            CpuPowerState::Ready => "Potência da CPU · sensor ativo",
            CpuPowerState::DriverMissing => "Potência da CPU · requer PawnIO",
            CpuPowerState::NeedsAdministrator => "Potência da CPU · tente como administrador",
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
pub(crate) const MUTED: COLORREF = rgb(168, 184, 199);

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

fn memory_usage(used: Option<f64>, total: Option<f64>) -> String {
    format!("{}/{} GiB", metric(used, 1, ""), metric(total, 1, ""))
}

fn draw(dc: HDC, view: &View, fonts: &FontCache) {
    let canvas = Canvas {
        dc,
        dpi: view.dpi,
        fonts: Some(fonts),
    };
    let accent = view.appearance.accent();
    let theme = view.appearance.palette();
    let (width, height) = view.appearance.dimensions();
    let horizontal = view.appearance.layout != 0;
    canvas.fill(0, 0, width, height, theme.background);
    canvas.round((14, 17, 8, 8), 8, accent);
    canvas.text((29, 12, 100), 14, 700, theme.text, "Pulso");
    if view.appearance.show_low {
        let low = metric(view.frames.as_ref().and_then(|f| f.low_fps), 0, " FPS");
        canvas.text(
            (width - 142, 13, 128),
            12,
            600,
            theme.muted,
            &format!("1% low  {low}"),
        );
    }
    let status = if view.demo {
        "Demonstração · dados simulados"
    } else {
        &view.status
    };
    if horizontal {
        canvas.text((88, 14, width - 246), 11, 400, theme.muted, status);
        draw_horizontal(&canvas, view);
    } else {
        draw_vertical(&canvas, view);
        canvas.text((14, 314, 302), 11, 400, theme.muted, status);
    }
}

fn draw_vertical(canvas: &Canvas<'_>, view: &View) {
    let accent = view.appearance.accent();
    let theme = view.appearance.palette();
    let h = &view.hardware;
    let frames = view.frames.as_ref();
    canvas.round((14, 40, 146, 72), 14, theme.card);
    canvas.round((170, 40, 146, 72), 14, theme.card);
    canvas.text((26, 48, 123), 11, 600, theme.muted, "FPS");
    canvas.text((182, 48, 122), 11, 600, theme.muted, "TEMPO DO FRAME");
    canvas.text(
        (25, 62, 76),
        30,
        600,
        accent,
        &metric(frames.and_then(|f| f.fps), 0, ""),
    );
    canvas.round((104, 72, 45, 19), 8, theme.line);
    canvas.text(
        (110, 74, 36),
        11,
        600,
        theme.text,
        frames
            .and_then(|f| f.api)
            .map_or("API —", GraphicsApi::label),
    );
    canvas.text(
        (181, 65, 125),
        24,
        600,
        theme.text,
        &metric(frames.and_then(|f| f.frame_ms), 2, " ms"),
    );

    canvas.chart(
        (24, 120, 282, 25),
        frames.map_or(&[], |frames| &frames.history),
        accent,
        theme.line,
    );
    let gpu_name = if h.gpu_name.is_empty() {
        "GPU"
    } else {
        &h.gpu_name
    };
    for (y, label, load, watts) in [
        (
            156,
            view.cpu_name.as_deref().unwrap_or("CPU"),
            view.cpu_percent,
            h.cpu_watts,
        ),
        (206, gpu_name, h.gpu_percent, h.gpu_watts),
    ] {
        canvas.round((14, y, 302, 44), 12, theme.card);
        canvas.text((24, y + 3, 280), 13, 600, theme.muted, label);
        let value = format!("{}  ·  {}", metric(load, 0, "%"), metric(watts, 1, " W"));
        canvas.text((24, y + 20, 280), 14, 600, theme.text, &value);
    }
    for (x, label, value) in [
        (14, "RAM", memory_usage(view.ram_gib, view.ram_total_gib)),
        (170, "VRAM", memory_usage(h.vram_gib, h.vram_total_gib)),
    ] {
        canvas.round((x, 256, 146, 48), 12, theme.card);
        canvas.text((x + 10, 260, 130), 11, 600, theme.muted, label);
        canvas.text((x + 10, 276, 130), 14, 600, theme.text, &value);
    }
}

fn draw_horizontal(canvas: &Canvas<'_>, view: &View) {
    let accent = view.appearance.accent();
    let theme = view.appearance.palette();
    let h = &view.hardware;
    let frames = view.frames.as_ref();
    for (x, width) in [
        (14, 112),
        (134, 160),
        (302, 174),
        (484, 174),
        (666, 112),
        (786, 116),
    ] {
        canvas.round((x, 40, width, 86), 14, theme.card);
    }

    canvas.text((25, 50, 40), 11, 600, theme.muted, "FPS");
    canvas.round((69, 48, 46, 19), 8, theme.line);
    canvas.text(
        (74, 50, 37),
        11,
        600,
        theme.text,
        frames
            .and_then(|f| f.api)
            .map_or("API —", GraphicsApi::label),
    );
    canvas.text(
        (24, 72, 92),
        31,
        600,
        accent,
        &metric(frames.and_then(|f| f.fps), 0, ""),
    );

    canvas.text((145, 50, 138), 11, 600, theme.muted, "TEMPO DO FRAME");
    canvas.text(
        (145, 66, 138),
        22,
        600,
        theme.text,
        &metric(frames.and_then(|f| f.frame_ms), 2, " ms"),
    );
    canvas.chart(
        (145, 100, 138, 16),
        frames.map_or(&[], |f| &f.history),
        accent,
        theme.line,
    );

    let gpu_name = if h.gpu_name.is_empty() {
        "GPU"
    } else {
        &h.gpu_name
    };
    for (x, name, load, watts) in [
        (
            313,
            view.cpu_name.as_deref().unwrap_or("CPU"),
            view.cpu_percent,
            h.cpu_watts,
        ),
        (495, gpu_name, h.gpu_percent, h.gpu_watts),
    ] {
        canvas.text((x, 49, 151), 11, 600, theme.muted, name);
        canvas.text((x, 67, 151), 24, 600, theme.text, &metric(load, 0, "%"));
        canvas.text((x, 101, 151), 12, 500, theme.muted, &metric(watts, 1, " W"));
    }
    for (x, label, used, total) in [
        (677, "RAM", view.ram_gib, view.ram_total_gib),
        (797, "VRAM", h.vram_gib, h.vram_total_gib),
    ] {
        canvas.text((x, 49, 92), 11, 600, theme.muted, label);
        canvas.text((x, 70, 92), 18, 600, theme.text, &metric(used, 1, " GiB"));
        let capacity = format!("de {}", metric(total, 1, " GiB"));
        canvas.text((x, 101, 92), 12, 500, theme.muted, &capacity);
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
    view.hardware.cpu_watts = Some(46.2);
    view.hardware.gpu_percent = Some(92.0 + seconds.cos() * 4.0);
    view.hardware.gpu_watts = Some(175.1);
    view.hardware.vram_gib = Some(6.2);
    view.hardware.vram_total_gib = Some(12.0);
}
