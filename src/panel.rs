use crate::overlay::{message, wide};
use std::cell::{Cell, RefCell};
use std::io::Error;
use std::mem::{size_of, zeroed};
use std::ptr::{null, null_mut};
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::SystemServices::SS_NOPREFIX;
use windows_sys::Win32::UI::HiDpi::*;
use windows_sys::Win32::UI::Shell::*;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

pub const ACTION: u32 = WM_APP + 1;
pub const TOGGLE: usize = 101;
pub const QUIT: usize = 102;
pub const PREPARE: usize = 103;
const HIDE: usize = 104;
const OPEN: usize = 105;
const TRAY_EVENT: u32 = WM_APP + 2;
const WIDTH: i32 = 488;
const HEIGHT: i32 = 315;
const STYLE: u32 = WS_CAPTION | WS_SYSMENU | WS_MINIMIZEBOX | WS_CLIPCHILDREN;

#[derive(Clone, Copy)]
struct Item {
    id: usize,
    text: &'static str,
    bounds: (i32, i32, i32, i32),
    font: usize,
}

const ITEMS: &[Item] = &[
    Item {
        id: 0,
        text: "Pulso",
        bounds: (22, 16, 444, 42),
        font: 0,
    },
    Item {
        id: 0,
        text: "Monitor de desempenho para jogos",
        bounds: (24, 63, 440, 23),
        font: 1,
    },
    Item {
        id: 0,
        text: "",
        bounds: (24, 101, 440, 23),
        font: 2,
    },
    Item {
        id: 0,
        text: "",
        bounds: (24, 128, 440, 23),
        font: 1,
    },
    Item {
        id: 0,
        text: "Ctrl + Shift + F8     Selecionar o jogo em foco",
        bounds: (24, 167, 440, 22),
        font: 1,
    },
    Item {
        id: 0,
        text: "Ctrl + Shift + F10   Mostrar ou ocultar o overlay",
        bounds: (24, 191, 440, 22),
        font: 1,
    },
    Item {
        id: 0,
        text: "Ctrl + Shift + F11   Encerrar o Pulso",
        bounds: (24, 215, 440, 22),
        font: 1,
    },
    Item {
        id: PREPARE,
        text: "Preparar",
        bounds: (24, 265, 92, 30),
        font: 1,
    },
    Item {
        id: TOGGLE,
        text: "Ocultar overlay",
        bounds: (126, 265, 118, 30),
        font: 1,
    },
    Item {
        id: HIDE,
        text: "Recolher",
        bounds: (254, 265, 111, 30),
        font: 1,
    },
    Item {
        id: QUIT,
        text: "Encerrar",
        bounds: (375, 265, 89, 30),
        font: 1,
    },
];

struct State {
    taskbar_created: u32,
    icon: HICON,
    icon_owned: bool,
    tray: Cell<bool>,
    background: HBRUSH,
    controls: RefCell<Vec<(HWND, Item)>>,
    fonts: RefCell<[HFONT; 3]>,
}

impl State {
    fn add_to_tray(&self, window: HWND) -> bool {
        let mut data = self.tray_data(window);
        data.uFlags = NIF_MESSAGE | NIF_ICON | NIF_TIP;
        data.uCallbackMessage = TRAY_EVENT;
        data.hIcon = self.icon;
        let tip = wide("Pulso — Monitor de desempenho");
        data.szTip[..tip.len()].copy_from_slice(&tip);
        let added = unsafe { Shell_NotifyIconW(NIM_ADD, &data) != 0 };
        self.tray.set(added);
        added
    }

    fn tray_data(&self, window: HWND) -> NOTIFYICONDATAW {
        NOTIFYICONDATAW {
            cbSize: size_of::<NOTIFYICONDATAW>() as u32,
            hWnd: window,
            uID: 1,
            ..Default::default()
        }
    }

    fn layout(&self, dpi: u32) {
        let s = |v| scale(v, dpi);
        let fonts = [(32, 650), (15, 400), (16, 600)].map(|(size, weight)| unsafe {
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
                CLEARTYPE_QUALITY.into(),
                0,
                wide("Segoe UI").as_ptr(),
            )
        });
        let previous = self.fonts.replace(fonts);
        for &(control, item) in self.controls.borrow().iter() {
            let (x, y, width, height) = item.bounds;
            unsafe {
                SetWindowPos(
                    control,
                    null_mut(),
                    s(x),
                    s(y),
                    s(width),
                    s(height),
                    SWP_NOZORDER | SWP_NOACTIVATE,
                );
                SendMessageW(control, WM_SETFONT, fonts[item.font] as usize, 1);
            }
        }
        for font in previous.into_iter().filter(|font| !font.is_null()) {
            unsafe { DeleteObject(font) };
        }
    }
}

impl Drop for State {
    fn drop(&mut self) {
        unsafe {
            for font in self
                .fonts
                .get_mut()
                .iter()
                .copied()
                .filter(|font| !font.is_null())
            {
                DeleteObject(font);
            }
            if !self.background.is_null() {
                DeleteObject(self.background);
            }
            if self.icon_owned {
                DestroyIcon(self.icon);
            }
        }
    }
}

fn scale(value: i32, dpi: u32) -> i32 {
    (value * dpi as i32 + 48) / 96
}

pub struct Panel {
    pub window: HWND,
    state: Box<State>,
    last_status: String,
    last_detail: String,
    last_enabled: Option<bool>,
    last_prepare: Option<bool>,
}

impl Panel {
    pub fn open() -> Result<Self, String> {
        unsafe {
            let instance = GetModuleHandleW(null());
            let name = wide("PulsoControlPanel");
            let icon = make_icon(instance);
            let state = Box::new(State {
                taskbar_created: RegisterWindowMessageW(wide("TaskbarCreated").as_ptr()),
                icon: if icon.is_null() {
                    LoadIconW(null_mut(), IDI_APPLICATION)
                } else {
                    icon
                },
                icon_owned: !icon.is_null(),
                tray: Cell::new(false),
                background: CreateSolidBrush(0xFBF8F7),
                controls: RefCell::new(Vec::new()),
                fonts: RefCell::new([null_mut(); 3]),
            });
            let class = WNDCLASSEXW {
                cbSize: size_of::<WNDCLASSEXW>() as u32,
                lpfnWndProc: Some(panel_proc),
                hInstance: instance,
                hIcon: state.icon,
                hIconSm: state.icon,
                hCursor: LoadCursorW(null_mut(), IDC_ARROW),
                hbrBackground: state.background,
                lpszClassName: name.as_ptr(),
                ..zeroed()
            };
            if RegisterClassExW(&class) == 0 {
                return Err(Error::last_os_error().to_string());
            }
            let window = CreateWindowExW(
                0,
                name.as_ptr(),
                wide("Pulso").as_ptr(),
                STYLE,
                CW_USEDEFAULT,
                CW_USEDEFAULT,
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
            let panel = Self {
                window,
                state,
                last_status: String::new(),
                last_detail: String::new(),
                last_enabled: None,
                last_prepare: None,
            };
            SetWindowLongPtrW(
                window,
                GWLP_USERDATA,
                (&*panel.state as *const State) as isize,
            );
            for &item in ITEMS {
                let label = item.id == 0;
                let style = WS_CHILD
                    | WS_VISIBLE
                    | if label {
                        SS_NOPREFIX
                    } else {
                        WS_TABSTOP | BS_PUSHBUTTON as u32
                    };
                let control = CreateWindowExW(
                    0,
                    wide(if label { "STATIC" } else { "BUTTON" }).as_ptr(),
                    wide(item.text).as_ptr(),
                    style,
                    0,
                    0,
                    0,
                    0,
                    window,
                    item.id as HMENU,
                    instance,
                    null(),
                );
                if control.is_null() {
                    return Err(Error::last_os_error().to_string());
                }
                panel.state.controls.borrow_mut().push((control, item));
            }
            let dpi = GetDpiForWindow(window).max(96);
            let mut bounds = RECT {
                left: 0,
                top: 0,
                right: scale(WIDTH, dpi),
                bottom: scale(HEIGHT, dpi),
            };
            AdjustWindowRectExForDpi(&mut bounds, STYLE, 0, 0, dpi);
            SetWindowPos(
                window,
                null_mut(),
                0,
                0,
                bounds.right - bounds.left,
                bounds.bottom - bounds.top,
                SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE,
            );
            panel.state.layout(dpi);
            panel.state.add_to_tray(window);
            ShowWindow(window, SW_SHOWNORMAL);
            Ok(panel)
        }
    }

    pub fn sync(&mut self, status: &str, detail: &str, enabled: bool, prepare: bool) {
        if self.last_status != status {
            self.update_text(2, status);
            status.clone_into(&mut self.last_status);
        }
        if self.last_detail != detail {
            self.update_text(3, detail);
            detail.clone_into(&mut self.last_detail);
        }
        if self.last_enabled != Some(enabled) {
            self.update_text(
                8,
                if enabled {
                    "Ocultar overlay"
                } else {
                    "Mostrar overlay"
                },
            );
            self.last_enabled = Some(enabled);
        }
        if self.last_prepare != Some(prepare) {
            let control = self.state.controls.borrow()[7].0;
            unsafe { ShowWindow(control, if prepare { SW_SHOWNA } else { SW_HIDE }) };
            self.last_prepare = Some(prepare);
        }
    }

    fn update_text(&self, index: usize, value: &str) {
        let control = self.state.controls.borrow()[index].0;
        unsafe { SetWindowTextW(control, wide(value).as_ptr()) };
    }
}

impl Drop for Panel {
    fn drop(&mut self) {
        unsafe {
            Shell_NotifyIconW(NIM_DELETE, &self.state.tray_data(self.window));
            DestroyWindow(self.window);
        }
    }
}

unsafe extern "system" fn panel_proc(window: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    unsafe {
        let state = GetWindowLongPtrW(window, GWLP_USERDATA) as *const State;
        let Some(state) = state.as_ref() else {
            return DefWindowProcW(window, msg, w, l);
        };
        match msg {
            WM_CLOSE | WM_SYSCOMMAND if msg == WM_CLOSE || (w as u32 & 0xfff0) == SC_MINIMIZE => {
                hide_to_tray(window, state);
                0
            }
            WM_COMMAND => {
                let id = w & 0xffff;
                if id == HIDE {
                    hide_to_tray(window, state);
                } else if matches!(id, TOGGLE | QUIT | PREPARE) {
                    PostMessageW(window, ACTION, id, 0);
                }
                0
            }
            TRAY_EVENT => {
                match l as u32 {
                    WM_LBUTTONUP => restore(window),
                    WM_RBUTTONUP => tray_menu(window),
                    _ => {}
                }
                0
            }
            WM_CTLCOLORSTATIC => {
                let dc = w as HDC;
                SetTextColor(dc, 0x32241F);
                SetBkMode(dc, TRANSPARENT as i32);
                state.background as isize
            }
            WM_DPICHANGED => {
                if let Some(rect) = (l as *const RECT).as_ref() {
                    SetWindowPos(
                        window,
                        null_mut(),
                        rect.left,
                        rect.top,
                        rect.right - rect.left,
                        rect.bottom - rect.top,
                        SWP_NOZORDER | SWP_NOACTIVATE,
                    );
                    state.layout((w & 0xffff) as u32);
                }
                0
            }
            _ if msg == state.taskbar_created && msg != 0 => {
                if !state.add_to_tray(window) {
                    restore(window);
                }
                0
            }
            _ => DefWindowProcW(window, msg, w, l),
        }
    }
}

fn hide_to_tray(window: HWND, state: &State) {
    if state.tray.get() || state.add_to_tray(window) {
        unsafe { ShowWindow(window, SW_HIDE) };
    } else {
        message("O Windows não disponibilizou a área de notificação. A janela continuará aberta.");
    }
}

fn restore(window: HWND) {
    unsafe {
        ShowWindow(window, SW_RESTORE);
        SetForegroundWindow(window);
    }
}

fn tray_menu(window: HWND) {
    unsafe {
        let menu = CreatePopupMenu();
        if menu.is_null() {
            return;
        }
        AppendMenuW(menu, MF_STRING, OPEN, wide("Abrir Pulso").as_ptr());
        AppendMenuW(
            menu,
            MF_STRING,
            TOGGLE,
            wide("Mostrar ou ocultar overlay").as_ptr(),
        );
        AppendMenuW(menu, MF_SEPARATOR, 0, null());
        AppendMenuW(menu, MF_STRING, QUIT, wide("Encerrar Pulso").as_ptr());
        let mut point: POINT = zeroed();
        GetCursorPos(&mut point);
        SetForegroundWindow(window);
        let action = TrackPopupMenu(
            menu,
            TPM_RETURNCMD | TPM_RIGHTBUTTON,
            point.x,
            point.y,
            0,
            window,
            null(),
        );
        DestroyMenu(menu);
        PostMessageW(window, WM_NULL, 0, 0);
        match action as usize {
            OPEN => restore(window),
            id @ (TOGGLE | QUIT) => {
                PostMessageW(window, ACTION, id, 0);
            }
            _ => {}
        }
    }
}

fn make_icon(instance: HINSTANCE) -> HICON {
    let mut pixels = [0u32; 1024];
    let mut mask = [0xffu8; 128];
    for y in 0usize..32 {
        for x in 0usize..32 {
            let dx = x.abs_diff(x.clamp(8, 23));
            let dy = y.abs_diff(y.clamp(8, 23));
            if dx * dx + dy * dy <= 36 {
                let beat = match x {
                    10..=12 => 13,
                    13..=15 => 20,
                    16..=18 => 9,
                    19..=21 => 17,
                    _ => 15,
                };
                let waveform = (6..=25).contains(&x) && y.abs_diff(beat) <= 1;
                pixels[(31 - y) * 32 + x] = if waveform { 0xfff8f2ff } else { 0xff5f469a };
                mask[(31 - y) * 4 + x / 8] &= !(1 << (7 - x % 8));
            }
        }
    }
    unsafe {
        CreateIcon(
            instance,
            32,
            32,
            1,
            32,
            mask.as_ptr(),
            pixels.as_ptr().cast(),
        )
    }
}
