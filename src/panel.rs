use crate::appearance::{Appearance, COLORS, FONTS, OPACITIES, SCALES, THEMES};
use crate::hotkeys::ACTIONS;
use crate::overlay::{BACK, CARD, Canvas, LINE, MUTED, WHITE, message, rgb, wide};
use crate::{preferences::CORNERS, startup};
use std::cell::{Cell, RefCell};
use std::io::Error;
use std::mem::{size_of, zeroed};
use std::ptr::{null, null_mut};
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::Graphics::Dwm::{DWMWA_USE_IMMERSIVE_DARK_MODE, DwmSetWindowAttribute};
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::SystemServices::{SS_ENDELLIPSIS, SS_NOPREFIX};
use windows_sys::Win32::UI::Controls::{DRAWITEMSTRUCT, ODS_FOCUS, ODS_SELECTED};
use windows_sys::Win32::UI::HiDpi::*;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::EnableWindow;
use windows_sys::Win32::UI::Shell::*;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

pub const ACTION: u32 = WM_APP + 1;
pub const TOGGLE: usize = 101;
pub const QUIT: usize = 102;
pub const PREPARE: usize = 103;
const HIDE: usize = 104;
const OPEN: usize = 105;
pub const CPU_HELP: usize = 106;
const APPEARANCE: usize = 107;
pub const UPDATE: usize = 108;
pub const RESET_SHORTCUTS: usize = 109;
pub const SHORTCUT_BASE: usize = 110;
const SHORTCUT_HINT: usize = 204;
const COLOR_BASE: usize = 300;
const FONT_BASE: usize = 310;
const THEME_BASE: usize = 320;
const SIZE_BASE: usize = 330;
const OPACITY_BASE: usize = 340;
pub const CORNER_BASE: usize = 350;
const LOW: usize = 360;
pub const STARTUP: usize = 361;
pub const GPU_BASE: usize = 400;
const GPU_MENU: usize = 114;
const STATUS: usize = 201;
const DETAIL: usize = 202;
const CPU_DETAIL: usize = 203;
const TRAY_EVENT: u32 = WM_APP + 2;
const WIDTH: i32 = 584;
const HEIGHT: i32 = 510;
const STYLE: u32 = WS_CAPTION | WS_SYSMENU | WS_MINIMIZEBOX | WS_CLIPCHILDREN;

#[derive(Clone, Copy)]
struct Item {
    id: usize,
    text: &'static str,
    bounds: (i32, i32, i32, i32),
    font: usize,
}

impl Item {
    const fn new(id: usize, text: &'static str, bounds: (i32, i32, i32, i32), font: usize) -> Self {
        Self {
            id,
            text,
            bounds,
            font,
        }
    }

    fn is_button(self) -> bool {
        shortcut_action(self.id).is_some()
            || matches!(
                self.id,
                PREPARE
                    | TOGGLE
                    | CPU_HELP
                    | APPEARANCE
                    | UPDATE
                    | HIDE
                    | QUIT
                    | RESET_SHORTCUTS
                    | GPU_MENU
            )
    }

    fn on_card(self) -> bool {
        (105..343).contains(&self.bounds.1)
    }
}

const ITEMS: &[Item] = &[
    Item::new(0, "Pulso", (24, 18, 536, 43), 0),
    Item::new(0, "Monitor de desempenho para jogos", (26, 65, 530, 22), 1),
    Item::new(0, "CAPTURA", (42, 108, 483, 20), 3),
    Item::new(STATUS, "", (42, 130, 498, 27), 2),
    Item::new(DETAIL, "", (42, 158, 487, 19), 1),
    Item::new(CPU_DETAIL, "", (42, 182, 361, 21), 1),
    Item::new(CPU_HELP, "Ajuda com a CPU", (413, 175, 130, 27), 4),
    Item::new(SHORTCUT_BASE + 0, "", (42, 234, 205, 26), 4),
    Item::new(0, "Selecionar o jogo em foco", (263, 237, 280, 21), 1),
    Item::new(SHORTCUT_BASE + 1, "", (42, 264, 205, 26), 4),
    Item::new(0, "Mostrar ou ocultar o overlay", (263, 267, 280, 21), 1),
    Item::new(SHORTCUT_BASE + 2, "", (42, 294, 205, 26), 4),
    Item::new(0, "Encerrar o Pulso", (263, 297, 280, 21), 1),
    Item::new(SHORTCUT_HINT, "", (42, 324, 501, 18), 3),
    Item::new(RESET_SHORTCUTS, "Restaurar atalhos", (376, 349, 184, 36), 4),
    Item::new(APPEARANCE, "Aparência", (24, 349, 131, 36), 4),
    Item::new(UPDATE, "Buscar atualizações", (167, 349, 197, 36), 4),
    Item::new(GPU_MENU, "GPU: automática", (24, 398, 238, 32), 4),
    Item::new(PREPARE, "Preparar", (24, 450, 100, 37), 4),
    Item::new(TOGGLE, "Ocultar overlay", (144, 450, 143, 37), 4),
    Item::new(HIDE, "Recolher", (299, 450, 135, 37), 4),
    Item::new(QUIT, "Encerrar", (446, 450, 114, 37), 4),
];

struct State {
    taskbar_created: u32,
    icon: HICON,
    tray: Cell<bool>,
    appearance: Cell<Appearance>,
    corner: Cell<usize>,
    per_game: Cell<bool>,
    gpu_choices: RefCell<Vec<(String, String)>>,
    gpu_id: RefCell<String>,
    background: HBRUSH,
    card: HBRUSH,
    controls: RefCell<Vec<(HWND, Item)>>,
    fonts: RefCell<[HFONT; 5]>,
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
        let fonts =
            [(36, 700), (15, 400), (20, 600), (12, 700), (14, 600)].map(|(size, weight)| unsafe {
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
                    wide(self.appearance.get().family()).as_ptr(),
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
            if !self.card.is_null() {
                DeleteObject(self.card);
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
    last_cpu: String,
    last_enabled: Option<bool>,
    last_prepare: Option<bool>,
}

impl Panel {
    pub fn open(appearance: Appearance, start_hidden: bool) -> Result<Self, String> {
        unsafe {
            let instance = GetModuleHandleW(null());
            let name = wide("PulsoControlPanel");
            let icon = LoadIconW(instance, 1usize as *const u16);
            let state = Box::new(State {
                taskbar_created: RegisterWindowMessageW(wide("TaskbarCreated").as_ptr()),
                icon: if icon.is_null() {
                    LoadIconW(null_mut(), IDI_APPLICATION)
                } else {
                    icon
                },
                tray: Cell::new(false),
                appearance: Cell::new(appearance),
                corner: Cell::new(appearance.corner),
                per_game: Cell::new(false),
                gpu_choices: RefCell::new(Vec::new()),
                gpu_id: RefCell::new(String::new()),
                background: CreateSolidBrush(BACK),
                card: CreateSolidBrush(CARD),
                controls: RefCell::new(Vec::new()),
                fonts: RefCell::new([null_mut(); 5]),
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
                last_cpu: String::new(),
                last_enabled: None,
                last_prepare: None,
            };
            SetWindowLongPtrW(
                window,
                GWLP_USERDATA,
                (&*panel.state as *const State) as isize,
            );
            let dark = 1i32;
            DwmSetWindowAttribute(
                window,
                DWMWA_USE_IMMERSIVE_DARK_MODE as u32,
                (&dark as *const i32).cast(),
                size_of::<i32>() as u32,
            );
            for &item in ITEMS {
                let label = !item.is_button();
                let style = WS_CHILD
                    | WS_VISIBLE
                    | if label {
                        SS_NOPREFIX | SS_ENDELLIPSIS
                    } else {
                        WS_TABSTOP | BS_OWNERDRAW as u32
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
            let in_tray = panel.state.add_to_tray(window);
            if !start_hidden || !in_tray {
                ShowWindow(window, SW_SHOWNORMAL);
            }
            Ok(panel)
        }
    }

    pub fn sync(&mut self, status: &str, detail: &str, cpu: &str, enabled: bool, prepare: bool) {
        if self.last_status != status {
            self.update_text(STATUS, status);
            status.clone_into(&mut self.last_status);
        }
        if self.last_detail != detail {
            self.update_text(DETAIL, detail);
            detail.clone_into(&mut self.last_detail);
        }
        if self.last_cpu != cpu {
            self.update_text(CPU_DETAIL, cpu);
            cpu.clone_into(&mut self.last_cpu);
        }
        if self.last_enabled != Some(enabled) {
            self.update_text(
                TOGGLE,
                if enabled {
                    "Ocultar overlay"
                } else {
                    "Mostrar overlay"
                },
            );
            self.last_enabled = Some(enabled);
        }
        if self.last_prepare != Some(prepare) {
            let control = unsafe { GetDlgItem(self.window, PREPARE as i32) };
            unsafe { ShowWindow(control, if prepare { SW_SHOWNA } else { SW_HIDE }) };
            self.last_prepare = Some(prepare);
        }
    }

    pub fn set_shortcuts(&self, labels: &[String; ACTIONS], editing: Option<usize>) {
        for (action, label) in labels.iter().enumerate() {
            self.update_text(
                SHORTCUT_BASE + action,
                if editing == Some(action) {
                    "Pressione o atalho…"
                } else {
                    label
                },
            );
        }
        self.update_text(
            SHORTCUT_HINT,
            if editing.is_some() {
                "Ctrl, Alt ou Shift + letra, número ou F1–F24 (exceto F12). Esc cancela."
            } else {
                "Clique em um atalho para alterá-lo."
            },
        );
    }

    pub fn position_context(&self, corner: usize, per_game: bool) {
        self.state.corner.set(corner);
        self.state.per_game.set(per_game);
    }

    pub fn set_gpus(&self, devices: &[(String, String)], selected: &str, source: &str) {
        let mut choices = self.state.gpu_choices.borrow_mut();
        if !source.is_empty() && choices.as_slice() != devices {
            choices.clear();
            choices.extend_from_slice(devices);
        }
        let mut previous = self.state.gpu_id.borrow_mut();
        if previous.as_str() != selected {
            selected.clone_into(&mut previous);
        }
        let label = match source {
            "game" => "GPU: identificada pelo jogo",
            "manual" => "GPU: seleção manual",
            "activity" if !selected.is_empty() => "GPU: manual indisponível",
            "activity" if devices.is_empty() => "GPU: indisponível",
            "activity" => "GPU: por atividade",
            _ => "GPU: automática",
        };
        let button = unsafe { GetDlgItem(self.window, GPU_MENU as i32) };
        let mut existing = [0u16; 64];
        let len = unsafe { GetWindowTextW(button, existing.as_mut_ptr(), existing.len() as i32) };
        if !label
            .encode_utf16()
            .eq(existing[..len.max(0) as usize].iter().copied())
        {
            self.update_text(GPU_MENU, label);
        }
    }

    pub fn gpu_choice(&self, id: usize) -> Option<String> {
        if id == GPU_BASE {
            return Some(String::new());
        }
        let index = id.checked_sub(GPU_BASE + 1)?;
        self.state
            .gpu_choices
            .borrow()
            .get(index)
            .map(|(id, _)| id.clone())
    }

    pub fn set_appearance(&self, appearance: Appearance) {
        self.state.appearance.set(appearance);
        unsafe {
            self.state.layout(GetDpiForWindow(self.window).max(96));
            RedrawWindow(
                self.window,
                null(),
                null_mut(),
                RDW_INVALIDATE | RDW_ERASE | RDW_ALLCHILDREN,
            );
        }
    }

    pub fn set_updating(&self, updating: bool) {
        self.update_text(
            UPDATE,
            if updating {
                "Buscando…"
            } else {
                "Buscar atualizações"
            },
        );
        unsafe {
            EnableWindow(GetDlgItem(self.window, UPDATE as i32), i32::from(!updating));
        }
    }

    fn update_text(&self, id: usize, value: &str) {
        unsafe { SetDlgItemTextW(self.window, id as i32, wide(value).as_ptr()) };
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
                } else if id == APPEARANCE {
                    appearance_menu(window, state);
                } else if id == GPU_MENU {
                    gpu_menu(window, state);
                } else if shortcut_action(id).is_some()
                    || matches!(
                        id,
                        TOGGLE | QUIT | PREPARE | CPU_HELP | UPDATE | RESET_SHORTCUTS
                    )
                {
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
            WM_PAINT => {
                let mut paint: PAINTSTRUCT = zeroed();
                let dc = BeginPaint(window, &mut paint);
                let canvas = Canvas {
                    dc,
                    dpi: GetDpiForWindow(window).max(96) as i32,
                    font: state.appearance.get().family(),
                };
                canvas.round((24, 98, 536, 116), 18, CARD);
                canvas.round((24, 225, 536, 120), 18, CARD);
                EndPaint(window, &paint);
                0
            }
            WM_CTLCOLORSTATIC => {
                let dc = w as HDC;
                let item = state
                    .controls
                    .borrow()
                    .iter()
                    .find(|(control, _)| *control == l as HWND)
                    .map(|(_, item)| *item);
                let on_card = item.is_some_and(Item::on_card);
                let ink = match item.map(|item| item.font) {
                    Some(0 | 2 | 4) => WHITE,
                    Some(3) => state.appearance.get().accent(),
                    _ => MUTED,
                };
                SetTextColor(dc, ink);
                SetBkColor(dc, if on_card { CARD } else { BACK });
                if on_card {
                    state.card as isize
                } else {
                    state.background as isize
                }
            }
            WM_DRAWITEM => {
                if let Some(item) = (l as *const DRAWITEMSTRUCT).as_ref() {
                    draw_button(window, item, state.appearance.get());
                }
                1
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

pub fn shortcut_action(id: usize) -> Option<usize> {
    (SHORTCUT_BASE..SHORTCUT_BASE + ACTIONS)
        .contains(&id)
        .then(|| id - SHORTCUT_BASE)
}

fn draw_button(window: HWND, item: &DRAWITEMSTRUCT, appearance: Appearance) {
    let dpi = unsafe { GetDpiForWindow(window) }.max(96) as i32;
    let canvas = Canvas {
        dc: item.hDC,
        dpi: 96,
        font: appearance.family(),
    };
    let rect = item.rcItem;
    let bounds = (
        rect.left,
        rect.top,
        rect.right - rect.left,
        rect.bottom - rect.top,
    );
    let on_card = item.CtlID as usize == CPU_HELP || shortcut_action(item.CtlID as usize).is_some();
    let primary = matches!(item.CtlID as usize, HIDE | PREPARE);
    let pressed = item.itemState & ODS_SELECTED != 0;
    let color = match (primary, pressed) {
        (true, true) => blend_accent(appearance.accent()),
        (true, false) => appearance.accent(),
        (false, true) => rgb(61, 80, 95),
        (false, false) => LINE,
    };
    let radius = (12 * dpi + 48) / 96;
    unsafe {
        let background = CreateSolidBrush(if on_card { CARD } else { BACK });
        if !background.is_null() {
            FillRect(item.hDC, &rect, background);
            DeleteObject(background);
        }
        canvas.round(bounds, radius, color);
        let mut text = [0u16; 96];
        let text_len = GetWindowTextW(item.hwndItem, text.as_mut_ptr(), text.len() as i32);
        let font = SendMessageW(item.hwndItem, WM_GETFONT, 0, 0) as HFONT;
        let previous = if font.is_null() {
            null_mut()
        } else {
            SelectObject(item.hDC, font)
        };
        SetBkMode(item.hDC, TRANSPARENT as i32);
        SetTextColor(item.hDC, if primary { BACK } else { WHITE });
        let mut text_rect = rect;
        DrawTextW(
            item.hDC,
            text.as_ptr(),
            text_len,
            &mut text_rect,
            DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
        );
        if item.itemState & ODS_FOCUS != 0 {
            InflateRect(&mut text_rect, -4, -4);
            DrawFocusRect(item.hDC, &text_rect);
        }
        if !previous.is_null() {
            SelectObject(item.hDC, previous);
        }
    }
}

fn blend_accent(accent: COLORREF) -> COLORREF {
    let channel = |shift: u32| (((accent >> shift) & 255u32) * 4u32 / 5u32) as u8;
    rgb(channel(0), channel(8), channel(16))
}

pub fn apply_appearance_choice(appearance: &mut Appearance, id: usize) -> bool {
    for (base, length, value) in [
        (COLOR_BASE, COLORS.len(), &mut appearance.color),
        (FONT_BASE, FONTS.len(), &mut appearance.font),
        (THEME_BASE, THEMES.len(), &mut appearance.theme),
        (SIZE_BASE, SCALES.len(), &mut appearance.size),
        (OPACITY_BASE, OPACITIES.len(), &mut appearance.opacity),
    ] {
        if (base..base + length).contains(&id) {
            *value = id - base;
            return true;
        }
    }
    if id == LOW {
        appearance.show_low = !appearance.show_low;
        return true;
    }
    false
}

fn checked(selected: bool) -> u32 {
    if selected { MF_CHECKED } else { MF_UNCHECKED }
}

fn options(
    menu: HMENU,
    title: &str,
    base: usize,
    labels: impl IntoIterator<Item = &'static str>,
    selected: usize,
) {
    unsafe {
        let submenu = CreatePopupMenu();
        if submenu.is_null() {
            return;
        }
        for (index, label) in labels.into_iter().enumerate() {
            AppendMenuW(
                submenu,
                MF_STRING | checked(selected == index),
                base + index,
                wide(label).as_ptr(),
            );
        }
        if AppendMenuW(
            menu,
            MF_POPUP | MF_STRING,
            submenu as usize,
            wide(title).as_ptr(),
        ) == 0
        {
            DestroyMenu(submenu);
        }
    }
}

fn appearance_menu(window: HWND, state: &State) {
    unsafe {
        let menu = CreatePopupMenu();
        if menu.is_null() {
            return;
        }
        let appearance = state.appearance.get();
        options(
            menu,
            "Tema do overlay",
            THEME_BASE,
            THEMES.iter().map(|theme| theme.name),
            appearance.theme,
        );
        options(
            menu,
            "Cor de destaque",
            COLOR_BASE,
            COLORS.iter().map(|(name, _)| *name),
            appearance.color,
        );
        options(menu, "Fonte", FONT_BASE, FONTS, appearance.font);
        options(
            menu,
            "Tamanho do overlay",
            SIZE_BASE,
            SCALES.iter().map(|(name, _)| *name),
            appearance.size,
        );
        options(
            menu,
            "Opacidade do overlay",
            OPACITY_BASE,
            OPACITIES.iter().map(|(name, _)| *name),
            appearance.opacity,
        );
        let position_label = if state.per_game.get() {
            "Posição neste jogo"
        } else {
            "Posição padrão"
        };
        options(
            menu,
            position_label,
            CORNER_BASE,
            CORNERS,
            state.corner.get(),
        );
        AppendMenuW(
            menu,
            MF_STRING | checked(appearance.show_low),
            LOW,
            wide("Mostrar 1% low").as_ptr(),
        );
        AppendMenuW(menu, MF_SEPARATOR, 0, null());
        AppendMenuW(
            menu,
            MF_STRING | checked(startup::enabled()),
            STARTUP,
            wide("Iniciar com o Windows").as_ptr(),
        );
        show_button_menu(window, APPEARANCE, menu);
    }
}

fn gpu_menu(window: HWND, state: &State) {
    unsafe {
        let menu = CreatePopupMenu();
        if menu.is_null() {
            return;
        }
        let selected = state.gpu_id.borrow();
        AppendMenuW(
            menu,
            MF_STRING | checked(selected.is_empty()),
            GPU_BASE,
            wide("Automática").as_ptr(),
        );
        let choices = state.gpu_choices.borrow();
        if choices.is_empty() {
            AppendMenuW(
                menu,
                MF_DISABLED | MF_STRING,
                0,
                wide("Selecione um jogo para listar as GPUs").as_ptr(),
            );
        }
        for (index, (id, name)) in choices.iter().enumerate() {
            AppendMenuW(
                menu,
                MF_STRING | checked(*selected == *id),
                GPU_BASE + 1 + index,
                wide(&name.replace('&', "&&")).as_ptr(),
            );
        }
        drop(choices);
        drop(selected);
        show_button_menu(window, GPU_MENU, menu);
    }
}

fn show_button_menu(window: HWND, button: usize, menu: HMENU) {
    unsafe {
        let mut anchor: RECT = zeroed();
        GetWindowRect(GetDlgItem(window, button as i32), &mut anchor);
        let selected = TrackPopupMenu(
            menu,
            TPM_RETURNCMD,
            anchor.left,
            anchor.bottom,
            0,
            window,
            null(),
        );
        DestroyMenu(menu);
        if selected != 0 {
            PostMessageW(window, ACTION, selected as usize, 0);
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
