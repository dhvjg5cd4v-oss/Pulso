use crate::frames::{FrameStats, Frames, read_capture};
use crate::panel::{self, Panel};
use crate::sensors::{self, HardwareFeed, HardwareSensors, SystemSensors};
use std::cell::RefCell;
use std::io::{BufRead, BufReader, Error};
use std::mem::{size_of, zeroed};
use std::os::windows::ffi::OsStrExt;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::ptr::{null, null_mut};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Instant;
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::Threading::*;
use windows_sys::Win32::UI::HiDpi::*;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::*;
use windows_sys::Win32::UI::Shell::ShellExecuteW;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

const WIDTH: i32 = 320;
const HEIGHT: i32 = 240;
const CORNER: i32 = 18;
const SELECT: usize = 1;
const TOGGLE: usize = 2;
const EXIT: usize = 3;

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
}

impl Capture {
    fn start(executable: &Path, pid: u32) -> Result<Self, String> {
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
            let _ = read_capture(output, |chain, time, interval| {
                if let Ok(mut frames) = sink.lock() {
                    frames.push(chain, time, interval, Instant::now());
                }
            });
        });
        Ok(Self {
            child,
            frames,
            session,
            executable: executable.to_owned(),
            pid,
            name: process_name(pid),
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
    fn start(root: &Path) -> Option<Self> {
        let library = root.join("dependencias/LibreHardwareMonitor/LibreHardwareMonitorLib.dll");
        let script = root.join("Sensores.ps1");
        if !library.is_file() || !script.is_file() {
            return None;
        }
        let powershell = PathBuf::from(std::env::var_os("SystemRoot")?)
            .join("System32/WindowsPowerShell/v1.0/powershell.exe");
        let mut child = quiet_command(powershell)
            .args([
                "-NoProfile",
                "-NonInteractive",
                "-ExecutionPolicy",
                "Bypass",
                "-File",
            ])
            .arg(script)
            .arg(library)
            .stdout(Stdio::piped())
            .spawn()
            .ok()?;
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
    dpi: i32,
    frames: Option<FrameStats>,
    cpu_percent: Option<f64>,
    ram_gib: Option<f64>,
    hardware: HardwareSensors,
    status: String,
    demo: bool,
}

fn foreground() -> Option<(HWND, u32)> {
    unsafe {
        let window = GetForegroundWindow();
        let mut pid = 0;
        GetWindowThreadProcessId(window, &mut pid);
        (pid != 0 && pid != std::process::id()).then_some((window, pid))
    }
}

fn process_name(pid: u32) -> String {
    unsafe {
        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if !process.is_null() {
            let mut path = [0u16; 1024];
            let mut len = path.len() as u32;
            let ok = QueryFullProcessImageNameW(process, 0, path.as_mut_ptr(), &mut len) != 0;
            CloseHandle(process);
            if ok {
                let name = String::from_utf16_lossy(&path[..len as usize]);
                return name.rsplit('\\').next().unwrap_or(&name).to_owned();
            }
        }
        format!("Processo {pid}")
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
    let demo = std::env::args_os().any(|arg| arg == "--demo");
    let root = std::env::current_exe()
        .map_err(|e| e.to_string())?
        .parent()
        .ok_or("Pasta do Pulso indisponível.")?
        .to_owned();
    let presentmon = root.join("dependencias/PresentMon.exe");
    unsafe { SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) };
    let view = RefCell::new(View {
        dpi: 96,
        demo,
        ..View::default()
    });
    let window = create_window(&view)?;
    let _window_guard = WindowGuard(window);
    let mut panel = Panel::open()?;
    let mut capture = None::<Capture>;
    let mut system = SystemSensors::default();
    let mut hardware = None;
    let mut enabled = true;
    let mut location = None;
    let start = Instant::now();

    let hardware_library =
        root.join("dependencias/LibreHardwareMonitor/LibreHardwareMonitorLib.dll");
    let mut dependencies_missing = !demo && (!presentmon.is_file() || !hardware_library.is_file());
    update_panel(&mut panel, demo, dependencies_missing, None, false, enabled);

    unsafe {
        if SetTimer(window, 1, 250, None) == 0 {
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
            match event.message {
                WM_HOTKEY if event.wParam == EXIT => break,
                panel::ACTION if event.wParam == panel::QUIT => break,
                WM_HOTKEY if event.wParam == TOGGLE => enabled = !enabled,
                panel::ACTION if event.wParam == panel::TOGGLE => enabled = !enabled,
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
                WM_HOTKEY if event.wParam == SELECT && !demo && presentmon.is_file() => {
                    if let Some((_, pid)) = foreground() {
                        capture = None;
                        match Capture::start(&presentmon, pid) {
                            Ok(new_capture) => {
                                capture = Some(new_capture);
                                enabled = true;
                                if hardware.is_none() {
                                    hardware = SensorProcess::start(&root);
                                }
                            }
                            Err(error) => message(&error),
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

            if dependencies_missing {
                dependencies_missing = !presentmon.is_file() || !hardware_library.is_file();
            }
            let stopped = capture
                .as_mut()
                .is_some_and(|capture| !matches!(capture.child.try_wait(), Ok(None)));
            update_panel(
                &mut panel,
                demo,
                dependencies_missing,
                capture.as_ref(),
                stopped,
                enabled,
            );
            let target =
                foreground().filter(|(_, pid)| capture.as_ref().is_some_and(|c| c.pid == *pid));
            let position = if demo {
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
            let dpi = if dpi == 0 { 96 } else { dpi as i32 };
            view.borrow_mut().dpi = dpi;
            let width = scale(WIDTH, dpi);
            let height = scale(HEIGHT, dpi);
            let inset = scale(14, dpi);
            let left = (area.right - width - inset).max(area.left);
            let top = area.top + inset;
            let next = (left, top, width, height);
            if location != Some(next) {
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
                }
            }

            let mut view = view.borrow_mut();
            if demo {
                update_demo(&mut view, start.elapsed().as_secs_f64());
            } else if let Some(capture) = &mut capture {
                system.refresh();
                view.cpu_percent = system.cpu_percent;
                view.ram_gib = system.ram_gib;
                view.hardware = hardware
                    .as_ref()
                    .and_then(|process| sensors::snapshot(&process.feed))
                    .unwrap_or_default();
                view.frames = if stopped {
                    None
                } else {
                    capture
                        .frames
                        .lock()
                        .ok()
                        .and_then(|frames| frames.snapshot(Instant::now()))
                };
                view.status = if stopped {
                    "Captura parada · tente como administrador".into()
                } else if view.frames.is_none() {
                    "Aguardando frames do jogo…".into()
                } else if view.hardware.gpu_name.is_empty() {
                    "Sensores de GPU indisponíveis".into()
                } else {
                    view.hardware.gpu_name.clone()
                };
            }
            drop(view);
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
    enabled: bool,
) {
    let status = if demo {
        "Demonstração com dados simulados"
    } else if dependencies_missing {
        "Preparação inicial"
    } else if stopped {
        "Captura encerrada"
    } else if let Some(capture) = capture {
        &capture.name
    } else {
        "Aguardando seleção do jogo"
    };
    let detail = if dependencies_missing {
        "Clique em Preparar para instalar as dependências."
    } else if stopped {
        "Com o jogo aberto, selecione-o novamente."
    } else if !demo && capture.is_none() {
        "Abra o jogo em janela ou tela cheia sem bordas."
    } else if enabled {
        "Overlay habilitado · recolha o painel para a bandeja."
    } else {
        "Overlay oculto."
    };
    panel.sync(status, detail, enabled, dependencies_missing);
}

struct WindowGuard(HWND);

impl Drop for WindowGuard {
    fn drop(&mut self) {
        unsafe {
            KillTimer(self.0, 1);
            for id in [SELECT, TOGGLE, EXIT] {
                UnregisterHotKey(self.0, id as i32);
            }
            DestroyWindow(self.0);
        }
    }
}

fn create_window(view: &RefCell<View>) -> Result<HWND, String> {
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
            WIDTH,
            HEIGHT,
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
        for (id, key) in [(SELECT, VK_F8), (TOGGLE, VK_F10), (EXIT, VK_F11)] {
            if RegisterHotKey(
                window,
                id as i32,
                MOD_CONTROL | MOD_SHIFT | MOD_NOREPEAT,
                u32::from(key),
            ) == 0
            {
                return Err("Ctrl + Shift + F8, F10 ou F11 já está em uso. Feche o outro aplicativo e reabra o Pulso.".into());
            }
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
            WM_CLOSE => {
                PostQuitMessage(0);
                0
            }
            WM_PAINT => {
                let mut paint: PAINTSTRUCT = zeroed();
                let dc = BeginPaint(window, &mut paint);
                let view = GetWindowLongPtrW(window, GWLP_USERDATA) as *const RefCell<View>;
                if let Some(view) = view.as_ref().and_then(|view| view.try_borrow().ok()) {
                    let width = scale(WIDTH, view.dpi);
                    let height = scale(HEIGHT, view.dpi);
                    let buffer = CreateCompatibleDC(dc);
                    let bitmap = CreateCompatibleBitmap(dc, width, height);
                    if !buffer.is_null() && !bitmap.is_null() {
                        let previous = SelectObject(buffer, bitmap);
                        draw(buffer, &view);
                        BitBlt(dc, 0, 0, width, height, buffer, 0, 0, SRCCOPY);
                        SelectObject(buffer, previous);
                    } else {
                        draw(dc, &view);
                    }
                    if !bitmap.is_null() {
                        DeleteObject(bitmap);
                    }
                    if !buffer.is_null() {
                        DeleteDC(buffer);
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

const fn rgb(r: u8, g: u8, b: u8) -> COLORREF {
    r as u32 | (g as u32) << 8 | (b as u32) << 16
}

const BACK: COLORREF = rgb(20, 19, 29);
const WHITE: COLORREF = rgb(249, 246, 255);
const MUTED: COLORREF = rgb(181, 176, 200);
const ACCENT: COLORREF = rgb(201, 181, 255);
const LINE: COLORREF = rgb(62, 54, 82);

struct Canvas {
    dc: HDC,
    dpi: i32,
}

impl Canvas {
    fn fill(&self, x: i32, y: i32, width: i32, height: i32, color: COLORREF) {
        let s = |v| scale(v, self.dpi);
        let rect = RECT {
            left: s(x),
            top: s(y),
            right: s(x + width),
            bottom: s(y + height),
        };
        unsafe {
            let brush = CreateSolidBrush(color);
            if !brush.is_null() {
                FillRect(self.dc, &rect, brush);
                DeleteObject(brush);
            }
        }
    }

    fn text(&self, bounds: (i32, i32, i32), size: i32, weight: i32, color: COLORREF, value: &str) {
        let (x, y, width) = bounds;
        let s = |v| scale(v, self.dpi);
        let font = unsafe {
            CreateFontW(
                -s(size),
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
                wide("Segoe UI").as_ptr(),
            )
        };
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
                DeleteObject(font);
            }
        }
    }

    fn chart(&self, history: &[f64]) {
        self.fill(16, 116, 288, 1, LINE);
        if history.len() < 2 {
            return;
        }
        let peak = history.iter().copied().fold(25.0, f64::max);
        let points: Vec<_> = history
            .iter()
            .enumerate()
            .map(|(index, value)| {
                let x = 16 + index as i32 * 287 / (history.len() as i32 - 1);
                let y = 115 - (value / peak * 22.0).round() as i32;
                POINT {
                    x: scale(x, self.dpi),
                    y: scale(y, self.dpi),
                }
            })
            .collect();
        unsafe {
            let pen = CreatePen(PS_SOLID, scale(1, self.dpi), ACCENT);
            if !pen.is_null() {
                let previous = SelectObject(self.dc, pen);
                Polyline(self.dc, points.as_ptr(), points.len() as i32);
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

fn draw(dc: HDC, view: &View) {
    let canvas = Canvas { dc, dpi: view.dpi };
    let h = &view.hardware;
    let frames = view.frames.as_ref();
    canvas.fill(0, 0, WIDTH, HEIGHT, BACK);
    canvas.fill(16, 17, 3, 12, ACCENT);
    canvas.text((25, 14, 125), 13, 700, WHITE, "PULSO");
    canvas.text(
        (172, 15, 131),
        12,
        400,
        MUTED,
        &frames
            .map(|f| format!("{} frames capturados", f.count))
            .unwrap_or_else(|| "0 frames capturados".into()),
    );

    canvas.text(
        (16, 39, 142),
        33,
        600,
        ACCENT,
        &metric(frames.and_then(|f| f.fps), 0, ""),
    );
    canvas.text(
        (172, 45, 133),
        23,
        600,
        WHITE,
        &metric(frames.and_then(|f| f.frame_ms), 2, " ms"),
    );
    canvas.text((18, 78, 136), 11, 600, MUTED, "FPS APRESENTADO");
    canvas.text((173, 78, 132), 11, 600, MUTED, "TEMPO DO FRAME");
    canvas.chart(frames.map_or(&[], |frames| &frames.history));

    for (y, label, value, paired) in [
        (
            128,
            "CPU",
            metric(view.cpu_percent, 0, "%"),
            metric(h.cpu_watts, 1, " W"),
        ),
        (
            153,
            "GPU",
            metric(h.gpu_percent, 0, "%"),
            metric(h.gpu_watts, 1, " W"),
        ),
        (
            178,
            "RAM / VRAM",
            metric(view.ram_gib, 1, " GiB"),
            metric(h.vram_gib, 1, " GiB"),
        ),
    ] {
        canvas.text((16, y + 1, 93), 12, 600, MUTED, label);
        canvas.text((114, y, 78), 14, 600, WHITE, &value);
        canvas.text((211, y, 92), 14, 500, WHITE, &paired);
    }
    canvas.fill(16, 205, 288, 1, LINE);
    canvas.text(
        (16, 214, 287),
        11,
        400,
        MUTED,
        if view.demo {
            "Demonstração · dados simulados"
        } else {
            &view.status
        },
    );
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
        count: (seconds * 118.0) as u64,
        history,
    });
    view.cpu_percent = Some(38.0 + seconds.sin() * 6.0);
    view.ram_gib = Some(11.2);
    view.hardware.cpu_watts = Some(46.2);
    view.hardware.gpu_percent = Some(92.0 + seconds.cos() * 4.0);
    view.hardware.gpu_watts = Some(175.1);
    view.hardware.vram_gib = Some(6.2);
}
