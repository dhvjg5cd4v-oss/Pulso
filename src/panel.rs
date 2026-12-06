use crate::appearance::{Appearance, COLORS, FONTS, LAYOUTS, OPACITIES, SCALES, THEMES};
use crate::displays::{self, Display};
use crate::hotkeys::ACTIONS;
use crate::menu::Popup;
use crate::metrics::{METRICS, Metrics};
use crate::overlay::{BACK, CARD, Canvas, MUTED, WHITE, draw_preview, message, rgb, wide};
use crate::window_picker;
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
use windows_sys::Win32::UI::Controls::{
    DRAWITEMSTRUCT, MEASUREITEMSTRUCT, ODS_DISABLED, ODS_FOCUS, ODS_SELECTED, ODT_MENU,
};
use windows_sys::Win32::UI::HiDpi::*;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{EnableWindow, IsWindowEnabled};
use windows_sys::Win32::UI::Shell::*;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

pub const ACTION: u32 = WM_APP + 1;
pub const SELECT_WINDOW: u32 = WM_APP + 3;
pub const MONITOR_CHANGED: u32 = WM_APP + 4;
pub const TOGGLE: usize = 101;
pub const QUIT: usize = 102;
pub const PREPARE: usize = 103;
const HIDE: usize = 104;
const OPEN: usize = 105;
pub const CPU_HELP: usize = 106;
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
const LAYOUT_BASE: usize = 370;
pub const GPU_BASE: usize = 400;
const GPU_MENU: usize = 114;
const CHOOSE_WINDOW: usize = 115;
const MONITOR_MENU: usize = 116;
const NAV_OVERVIEW: usize = 120;
const NAV_APPEARANCE: usize = 121;
const NAV_SHORTCUTS: usize = 122;
const NAV_SYSTEM: usize = 123;
const NAV_METRICS: usize = 124;
const NAV_BENCHMARK: usize = 125;
pub const RESTORE_PROFILE: usize = 137;
pub const BENCHMARK: usize = 138;
pub const OPEN_BENCHMARKS: usize = 139;
const PROFILE_SCOPE: usize = 206;
const LARGER_PREVIEW: usize = 140;
const CLOSE_PREVIEW: usize = 141;
const BENCHMARK_STATUS: usize = 207;
const BENCHMARK_DETAIL: usize = 208;
const BENCHMARK_SUMMARY: usize = 209;
const METRIC_LABEL: usize = 5100;
const METRIC_BASE: usize = 5200;
const PICK_LAYOUT: usize = 130;
const PICK_POSITION: usize = 131;
const PICK_THEME: usize = 132;
const PICK_COLOR: usize = 133;
const PICK_FONT: usize = 134;
const PICK_SIZE: usize = 135;
const PICK_OPACITY: usize = 136;
const STATUS: usize = 201;
const DETAIL: usize = 202;
const CPU_DETAIL: usize = 203;
const TRAY_EVENT: u32 = WM_APP + 2;
const WIDTH: i32 = 664;
const HEIGHT: i32 = 416;
const SIDEBAR_WIDTH: i32 = 152;
const SIDEBAR: COLORREF = rgb(13, 17, 23);
const BUTTON: COLORREF = rgb(39, 50, 63);
const STYLE: u32 = WS_CAPTION | WS_SYSMENU | WS_MINIMIZEBOX | WS_CLIPCHILDREN;

#[derive(Clone, Copy, Default, PartialEq, Eq)]
enum Page {
    #[default]
    Overview,
    Appearance,
    Preview,
    Metrics,
    Benchmark,
    Shortcuts,
    System,
}

impl Page {
    fn for_navigation(id: usize) -> Option<Self> {
        match id {
            NAV_OVERVIEW => Some(Self::Overview),
            NAV_APPEARANCE => Some(Self::Appearance),
            NAV_METRICS => Some(Self::Metrics),
            NAV_BENCHMARK => Some(Self::Benchmark),
            NAV_SHORTCUTS => Some(Self::Shortcuts),
            NAV_SYSTEM => Some(Self::System),
            _ => None,
        }
    }

    fn cards(self) -> &'static [(i32, i32, i32, i32)] {
        match self {
            Self::Overview => &[(174, 75, 466, 159), (174, 249, 466, 101)],
            Self::Appearance | Self::Preview => &[(174, 75, 466, 315)],
            Self::Metrics => &[(174, 75, 466, 315)],
            Self::Benchmark => &[(174, 75, 466, 142), (174, 232, 466, 156)],
            Self::Shortcuts => &[(174, 75, 466, 297)],
            Self::System => &[(174, 75, 466, 132), (174, 222, 466, 150)],
        }
    }
}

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
        self.font == 4
    }

    fn in_sidebar(self) -> bool {
        self.bounds.0 < SIDEBAR_WIDTH
    }
}

const SHELL_ITEMS: &[Item] = &[
    Item::new(0, "Pulso", (54, 23, 82, 30), 2),
    Item::new(NAV_OVERVIEW, "Visão geral", (12, 76, 128, 37), 4),
    Item::new(NAV_APPEARANCE, "Aparência", (12, 119, 128, 37), 4),
    Item::new(NAV_METRICS, "Métricas", (12, 162, 128, 37), 4),
    Item::new(NAV_BENCHMARK, "Benchmark", (12, 205, 128, 37), 4),
    Item::new(NAV_SHORTCUTS, "Atalhos", (12, 248, 128, 37), 4),
    Item::new(NAV_SYSTEM, "Sistema", (12, 291, 128, 37), 4),
    Item::new(HIDE, "Recolher", (12, 340, 128, 36), 4),
    Item::new(
        0,
        concat!("v", env!("CARGO_PKG_VERSION")),
        (25, 383, 112, 18),
        1,
    ),
];

const OVERVIEW_ITEMS: &[Item] = &[
    Item::new(0, "Visão geral", (174, 18, 466, 42), 0),
    Item::new(0, "CAPTURA", (192, 88, 427, 20), 3),
    Item::new(STATUS, "", (192, 109, 428, 28), 2),
    Item::new(DETAIL, "", (192, 140, 428, 37), 1),
    Item::new(CHOOSE_WINDOW, "Escolher janela", (192, 182, 168, 35), 4),
    Item::new(PREPARE, "Preparar", (371, 182, 112, 35), 4),
    Item::new(0, "OVERLAY", (192, 263, 427, 20), 3),
    Item::new(
        MONITOR_MENU,
        "Monitor · janela do jogo",
        (192, 291, 251, 35),
        4,
    ),
    Item::new(TOGGLE, "Ocultar overlay", (454, 291, 167, 35), 4),
];

const APPEARANCE_ITEMS: &[Item] = &[
    Item::new(0, "Aparência", (174, 18, 466, 42), 0),
    Item::new(PICK_LAYOUT, "", (192, 93, 207, 30), 4),
    Item::new(PICK_POSITION, "", (192, 128, 207, 30), 4),
    Item::new(PICK_THEME, "", (192, 163, 207, 30), 4),
    Item::new(PICK_COLOR, "", (192, 198, 207, 30), 4),
    Item::new(PICK_FONT, "", (192, 233, 207, 30), 4),
    Item::new(PICK_SIZE, "", (192, 268, 207, 30), 4),
    Item::new(PICK_OPACITY, "", (192, 303, 207, 30), 4),
    Item::new(LOW, "", (192, 338, 207, 30), 4),
    Item::new(0, "PRÉVIA · DADOS SIMULADOS", (421, 93, 198, 20), 3),
    Item::new(LARGER_PREVIEW, "Ampliar prévia", (421, 280, 198, 27), 4),
    Item::new(PROFILE_SCOPE, "Perfil padrão", (421, 314, 198, 20), 1),
    Item::new(
        RESTORE_PROFILE,
        "Usar padrão neste jogo",
        (421, 344, 198, 24),
        4,
    ),
];

const METRIC_ROWS: [Item; 4 * METRICS.len()] = metric_rows();

const fn metric_rows() -> [Item; 4 * METRICS.len()] {
    let mut items = [Item::new(0, "", (0, 0, 0, 0), 1); 4 * METRICS.len()];
    let mut row = 0;
    while row < METRICS.len() {
        let y = 92 + row as i32 * 35;
        let base = METRIC_BASE + row * 3;
        items[row * 4] = Item::new(METRIC_LABEL + row, "", (192, y + 6, 206, 23), 1);
        items[row * 4 + 1] = Item::new(base, "Mostrar", (407, y, 98, 30), 4);
        items[row * 4 + 2] = Item::new(base + 1, "Subir", (515, y, 49, 30), 4);
        items[row * 4 + 3] = Item::new(base + 2, "Descer", (572, y, 49, 30), 4);
        row += 1;
    }
    items
}

const BENCHMARK_ITEMS: &[Item] = &[
    Item::new(0, "Benchmark", (174, 18, 466, 42), 0),
    Item::new(
        BENCHMARK_STATUS,
        "Pronto para gravar",
        (192, 91, 428, 28),
        2,
    ),
    Item::new(
        BENCHMARK_DETAIL,
        "Selecione um jogo para começar.",
        (192, 125, 428, 34),
        1,
    ),
    Item::new(BENCHMARK, "Iniciar gravação", (192, 169, 167, 32), 4),
    Item::new(
        OPEN_BENCHMARKS,
        "Abrir pasta dos CSVs",
        (370, 169, 175, 32),
        4,
    ),
    Item::new(0, "ÚLTIMA SESSÃO", (192, 249, 427, 20), 3),
    Item::new(
        BENCHMARK_SUMMARY,
        "Nenhuma sessão nesta execução.",
        (192, 280, 428, 83),
        1,
    ),
];

const SHORTCUT_ITEMS: &[Item] = &[
    Item::new(0, "Atalhos", (174, 18, 466, 42), 0),
    Item::new(0, "Selecionar o jogo em foco", (192, 104, 230, 22), 1),
    Item::new(SHORTCUT_BASE, "", (427, 96, 194, 32), 4),
    Item::new(0, "Mostrar ou ocultar o overlay", (192, 145, 230, 22), 1),
    Item::new(SHORTCUT_BASE + 1, "", (427, 137, 194, 32), 4),
    Item::new(0, "Encerrar o Pulso", (192, 186, 230, 22), 1),
    Item::new(SHORTCUT_BASE + 2, "", (427, 178, 194, 32), 4),
    Item::new(0, "Iniciar ou parar benchmark", (192, 227, 230, 22), 1),
    Item::new(SHORTCUT_BASE + 3, "", (427, 219, 194, 32), 4),
    Item::new(SHORTCUT_HINT, "", (192, 262, 419, 38), 1),
    Item::new(RESET_SHORTCUTS, "Restaurar padrões", (192, 317, 170, 35), 4),
];

const SYSTEM_ITEMS: &[Item] = &[
    Item::new(0, "Sistema", (174, 18, 466, 42), 0),
    Item::new(0, "HARDWARE", (192, 88, 427, 20), 3),
    Item::new(GPU_MENU, "GPU · automática", (192, 115, 240, 34), 4),
    Item::new(CPU_DETAIL, "", (192, 170, 283, 22), 1),
    Item::new(CPU_HELP, "Ajuda com a CPU", (482, 159, 139, 34), 4),
    Item::new(0, "INICIALIZAÇÃO E ATUALIZAÇÕES", (192, 235, 427, 20), 3),
    Item::new(STARTUP, "", (192, 264, 250, 34), 4),
    Item::new(UPDATE, "Buscar atualizações", (192, 314, 183, 34), 4),
    Item::new(QUIT, "Encerrar Pulso", (482, 314, 139, 34), 4),
];

const SECTIONS: &[(Option<Page>, &[Item])] = &[
    (None, SHELL_ITEMS),
    (Some(Page::Overview), OVERVIEW_ITEMS),
    (Some(Page::Appearance), APPEARANCE_ITEMS),
    (
        Some(Page::Preview),
        &[
            Item::new(0, "Prévia do overlay", (174, 18, 284, 42), 0),
            Item::new(CLOSE_PREVIEW, "Voltar aos ajustes", (464, 23, 176, 32), 4),
            Item::new(0, "DADOS SIMULADOS", (192, 92, 427, 20), 3),
        ],
    ),
    (
        Some(Page::Metrics),
        &[Item::new(0, "Métricas", (174, 18, 466, 42), 0)],
    ),
    (Some(Page::Metrics), &METRIC_ROWS),
    (Some(Page::Benchmark), BENCHMARK_ITEMS),
    (Some(Page::Shortcuts), SHORTCUT_ITEMS),
    (Some(Page::System), SYSTEM_ITEMS),
];

#[cfg(test)]
mod layout_tests {
    use super::*;

    #[test]
    fn controls_fit_without_overlapping_on_each_page() {
        for &(page, items) in SECTIONS {
            let (left, right) = if page.is_some() {
                (SIDEBAR_WIDTH, WIDTH)
            } else {
                (0, SIDEBAR_WIDTH)
            };
            for (index, item) in items.iter().enumerate() {
                let (x, y, width, height) = item.bounds;
                assert!(
                    x >= left && x + width <= right && y >= 0 && y + height <= HEIGHT,
                    "{}",
                    item.text
                );
                for other in &items[index + 1..] {
                    let (other_x, other_y, other_width, other_height) = other.bounds;
                    assert!(
                        x + width <= other_x
                            || other_x + other_width <= x
                            || y + height <= other_y
                            || other_y + other_height <= y,
                        "{} / {}",
                        item.text,
                        other.text,
                    );
                }
            }
        }
    }
}

struct State {
    taskbar_created: u32,
    icon: HICON,
    tray: Cell<bool>,
    appearance: Cell<Appearance>,
    corner: Cell<usize>,
    per_game: Cell<bool>,
    gpu_choices: RefCell<Vec<(String, String)>>,
    gpu_id: RefCell<String>,
    monitor_id: RefCell<String>,
    page: Cell<Page>,
    prepare: Cell<bool>,
    popup: RefCell<Option<Popup>>,
    background: HBRUSH,
    card: HBRUSH,
    sidebar: HBRUSH,
    controls: RefCell<Vec<(HWND, Item, Option<Page>)>>,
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
            [(30, 700), (14, 400), (21, 600), (11, 700), (13, 600)].map(|(size, weight)| unsafe {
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
        for &(control, item, _) in self.controls.borrow().iter() {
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

    fn show_page(&self, window: HWND, page: Page) {
        if self.page.replace(page) == page {
            return;
        }
        for &(control, item, owner) in self.controls.borrow().iter() {
            if let Some(owner) = owner {
                let show = page == owner && (item.id != PREPARE || self.prepare.get());
                unsafe { ShowWindow(control, if show { SW_SHOWNA } else { SW_HIDE }) };
            }
        }
        unsafe {
            RedrawWindow(
                window,
                null(),
                null_mut(),
                RDW_INVALIDATE | RDW_ERASE | RDW_ALLCHILDREN,
            )
        };
    }

    fn item_for(&self, control: HWND) -> Option<Item> {
        self.controls
            .borrow()
            .iter()
            .find(|entry| entry.0 == control)
            .map(|entry| entry.1)
    }

    fn background_for(&self, item: Option<Item>) -> HBRUSH {
        match item {
            Some(item) if item.in_sidebar() => self.sidebar,
            Some(item) if item.bounds.1 >= 75 => self.card,
            _ => self.background,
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
            if !self.sidebar.is_null() {
                DeleteObject(self.sidebar);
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
}

impl Panel {
    pub fn open(
        appearance: Appearance,
        start_hidden: bool,
        monitor_id: String,
    ) -> Result<Self, String> {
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
                monitor_id: RefCell::new(monitor_id),
                page: Cell::new(Page::Overview),
                prepare: Cell::new(false),
                popup: RefCell::new(None),
                background: CreateSolidBrush(BACK),
                card: CreateSolidBrush(CARD),
                sidebar: CreateSolidBrush(SIDEBAR),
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
            for (owner, item) in SECTIONS
                .iter()
                .flat_map(|(owner, items)| items.iter().map(move |item| (*owner, *item)))
            {
                let label = !item.is_button();
                let visible = item.id != PREPARE && owner.is_none_or(|page| page == Page::Overview);
                let label_style = if matches!(
                    item.id,
                    DETAIL | SHORTCUT_HINT | BENCHMARK_DETAIL | BENCHMARK_SUMMARY
                ) {
                    SS_NOPREFIX
                } else {
                    SS_NOPREFIX | SS_ENDELLIPSIS
                };
                let style = WS_CHILD
                    | if visible { WS_VISIBLE } else { 0 }
                    | if label {
                        label_style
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
                panel
                    .state
                    .controls
                    .borrow_mut()
                    .push((control, item, owner));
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
            panel.set_appearance(appearance);
            panel.set_profile(false, false);
            panel.refresh_startup();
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
        if self.state.prepare.replace(prepare) != prepare && self.state.page.get() == Page::Overview
        {
            let control = unsafe { GetDlgItem(self.window, PREPARE as i32) };
            unsafe { ShowWindow(control, if prepare { SW_SHOWNA } else { SW_HIDE }) };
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
                "Clique nas combinações acima para editar os atalhos."
            },
        );
    }

    pub fn position_context(&self, corner: usize, per_game: bool) {
        let old_corner = self.state.corner.replace(corner);
        let old_context = self.state.per_game.replace(per_game);
        if old_corner != corner || old_context != per_game {
            self.update_position();
        }
    }

    fn update_position(&self) {
        self.update_text(
            PICK_POSITION,
            &format!("Posição · {}", CORNERS[self.state.corner.get()]),
        );
    }

    pub fn shortcuts_visible(&self) -> bool {
        self.state.page.get() == Page::Shortcuts
    }

    pub fn refresh_startup(&self) {
        self.update_text(
            STARTUP,
            if startup::enabled() {
                "Iniciar com o Windows · sim"
            } else {
                "Iniciar com o Windows · não"
            },
        );
    }

    pub fn set_profile(&self, game: bool, custom: bool) {
        self.update_text(
            PROFILE_SCOPE,
            match (game, custom) {
                (true, true) => "Ajustes deste jogo",
                (true, false) => "Jogo usa o padrão",
                _ => "Editando o padrão",
            },
        );
        unsafe {
            EnableWindow(
                GetDlgItem(self.window, RESTORE_PROFILE as i32),
                i32::from(custom),
            )
        };
    }

    pub fn benchmark_visible(&self) -> bool {
        self.state.page.get() == Page::Benchmark
    }

    pub fn benchmark_status(&self, title: &str, detail: &str, button: &str, enabled: bool) {
        self.update_text_if_changed(BENCHMARK_STATUS, title);
        self.update_text_if_changed(BENCHMARK_DETAIL, detail);
        self.update_text_if_changed(BENCHMARK, button);
        unsafe {
            let control = GetDlgItem(self.window, BENCHMARK as i32);
            if (IsWindowEnabled(control) != 0) != enabled {
                EnableWindow(control, i32::from(enabled));
            }
        }
    }

    pub fn benchmark_summary(&self, text: &str) {
        self.update_text(BENCHMARK_SUMMARY, text);
    }

    pub fn set_monitor_id(&self, id: &str) {
        id.clone_into(&mut self.state.monitor_id.borrow_mut());
    }

    pub fn monitor_id(&self) -> String {
        self.state.monitor_id.borrow().clone()
    }

    pub fn set_monitor_label(&self, monitor: Option<&Display>) {
        let label = match monitor {
            Some(monitor) => format!("Monitor · {}", monitor.title()),
            None if self.state.monitor_id.borrow().is_empty() => "Monitor · janela do jogo".into(),
            None => "Monitor · tela indisponível".into(),
        };
        self.update_text(MONITOR_MENU, &label);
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
            "game" => "GPU · identificada pelo jogo",
            "manual" => "GPU · seleção manual",
            "activity" if !selected.is_empty() => "GPU · manual indisponível",
            "activity" if devices.is_empty() => "GPU · indisponível",
            "activity" => "GPU · por atividade",
            _ => "GPU · automática",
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
        for (id, field, value) in [
            (PICK_LAYOUT, "Layout", LAYOUTS[appearance.layout]),
            (PICK_THEME, "Tema", THEMES[appearance.theme].name),
            (PICK_COLOR, "Cor", COLORS[appearance.color].0),
            (PICK_FONT, "Fonte", FONTS[appearance.font]),
            (PICK_SIZE, "Tamanho", SCALES[appearance.size].0),
            (PICK_OPACITY, "Opacidade", OPACITIES[appearance.opacity].0),
            (
                LOW,
                "1% low",
                if appearance.show_low {
                    "visível"
                } else {
                    "oculto"
                },
            ),
        ] {
            self.update_text(id, &format!("{field} · {value}"));
        }
        self.update_position();
        for (index, field) in appearance.metrics.order.into_iter().enumerate() {
            let base = METRIC_BASE + index * 3;
            let visible = appearance.metrics.shows(field);
            self.update_text(METRIC_LABEL + index, field.label());
            self.update_text(base, if visible { "Ocultar" } else { "Mostrar" });
            unsafe {
                EnableWindow(
                    GetDlgItem(self.window, base as i32),
                    i32::from(!visible || appearance.metrics.count() > 1),
                );
                EnableWindow(
                    GetDlgItem(self.window, (base + 1) as i32),
                    i32::from(index > 0),
                );
                EnableWindow(
                    GetDlgItem(self.window, (base + 2) as i32),
                    i32::from(index + 1 < METRICS.len()),
                );
            }
        }
        unsafe {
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

    fn update_text_if_changed(&self, id: usize, value: &str) {
        let mut buffer = [0u16; 160];
        let length = unsafe {
            GetWindowTextW(
                GetDlgItem(self.window, id as i32),
                buffer.as_mut_ptr(),
                buffer.len() as i32,
            )
        };
        if !value
            .encode_utf16()
            .eq(buffer[..length as usize].iter().copied())
        {
            self.update_text(id, value);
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
                } else if id == LARGER_PREVIEW {
                    state.show_page(window, Page::Preview);
                } else if id == CLOSE_PREVIEW {
                    state.show_page(window, Page::Appearance);
                } else if let Some(page) = Page::for_navigation(id) {
                    state.show_page(window, page);
                } else if (PICK_LAYOUT..=PICK_OPACITY).contains(&id) {
                    appearance_menu(window, state, id);
                } else if id == GPU_MENU {
                    gpu_menu(window, state);
                } else if id == CHOOSE_WINDOW {
                    window_menu(window, state);
                } else if id == MONITOR_MENU {
                    monitor_menu(window, state);
                } else if shortcut_action(id).is_some()
                    || (METRIC_BASE..METRIC_BASE + METRICS.len() * 3).contains(&id)
                    || matches!(
                        id,
                        TOGGLE
                            | QUIT
                            | PREPARE
                            | CPU_HELP
                            | UPDATE
                            | RESET_SHORTCUTS
                            | STARTUP
                            | LOW
                            | RESTORE_PROFILE
                            | BENCHMARK
                            | OPEN_BENCHMARKS
                    )
                {
                    PostMessageW(window, ACTION, id, 0);
                }
                0
            }
            TRAY_EVENT => {
                match l as u32 {
                    WM_LBUTTONUP => restore(window),
                    WM_RBUTTONUP => tray_menu(window, state),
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
                    fonts: None,
                };
                canvas.fill(0, 0, WIDTH, HEIGHT, BACK);
                canvas.fill(0, 0, SIDEBAR_WIDTH, HEIGHT, SIDEBAR);
                canvas.fill(SIDEBAR_WIDTH - 1, 0, 1, HEIGHT, rgb(30, 39, 50));
                let s = |v| scale(v, canvas.dpi as u32);
                DrawIconEx(
                    dc,
                    s(23),
                    s(23),
                    state.icon,
                    s(24),
                    s(24),
                    0,
                    null_mut(),
                    DI_NORMAL,
                );
                for &(x, y, width, height) in state.page.get().cards() {
                    canvas.round((x, y, width, height), 18, rgb(39, 49, 61));
                    canvas.round((x + 1, y + 1, width - 2, height - 2), 17, CARD);
                }
                if state.page.get() == Page::Appearance {
                    canvas.round((413, 119, 207, 152), 14, SIDEBAR);
                    draw_preview(
                        dc,
                        RECT {
                            left: s(421),
                            top: s(127),
                            right: s(612),
                            bottom: s(263),
                        },
                        state.appearance.get(),
                    );
                } else if state.page.get() == Page::Preview {
                    canvas.round((188, 115, 438, 257), 14, SIDEBAR);
                    draw_preview(
                        dc,
                        RECT {
                            left: s(197),
                            top: s(124),
                            right: s(617),
                            bottom: s(363),
                        },
                        state.appearance.get(),
                    );
                }
                EndPaint(window, &paint);
                0
            }
            WM_CTLCOLORSTATIC => {
                let dc = w as HDC;
                let item = state.item_for(l as HWND);
                let ink = match item.map(|item| item.font) {
                    Some(0 | 2 | 4) => WHITE,
                    Some(3) => state.appearance.get().accent(),
                    _ => MUTED,
                };
                SetTextColor(dc, ink);
                let background = state.background_for(item);
                let color = if background == state.sidebar {
                    SIDEBAR
                } else if background == state.card {
                    CARD
                } else {
                    BACK
                };
                SetBkColor(dc, color);
                background as isize
            }
            WM_MEASUREITEM => {
                if let Some(item) = (l as *mut MEASUREITEMSTRUCT).as_mut() {
                    if item.CtlType == ODT_MENU
                        && state
                            .popup
                            .borrow()
                            .as_ref()
                            .is_some_and(|menu| menu.measure(item))
                    {
                        return 1;
                    }
                }
                DefWindowProcW(window, msg, w, l)
            }
            WM_DRAWITEM => {
                if let Some(item) = (l as *const DRAWITEMSTRUCT).as_ref() {
                    if item.CtlType == ODT_MENU {
                        return isize::from(
                            state
                                .popup
                                .borrow()
                                .as_ref()
                                .is_some_and(|menu| menu.draw(item)),
                        );
                    }
                    draw_button(window, item, state);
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

fn draw_button(window: HWND, item: &DRAWITEMSTRUCT, state: &State) {
    let dpi = unsafe { GetDpiForWindow(window) }.max(96);
    let s = |v| scale(v, dpi);
    let canvas = Canvas {
        dc: item.hDC,
        dpi: 96,
        fonts: None,
    };
    let rect = item.rcItem;
    let id = item.CtlID as usize;
    let nav = Page::for_navigation(id);
    let in_sidebar = nav.is_some() || id == HIDE;
    let active = nav.is_some_and(|page| {
        page == state.page.get() || (page == Page::Appearance && state.page.get() == Page::Preview)
    });
    let primary = matches!(id, CHOOSE_WINDOW | BENCHMARK);
    let pressed = item.itemState & ODS_SELECTED != 0;
    let accent = state.appearance.get().accent();
    let color = if primary {
        if pressed {
            blend_accent(accent)
        } else {
            accent
        }
    } else if pressed {
        rgb(55, 72, 87)
    } else if active {
        rgb(29, 42, 52)
    } else if in_sidebar {
        SIDEBAR
    } else {
        BUTTON
    };
    let ink = if item.itemState & ODS_DISABLED != 0 {
        rgb(125, 142, 158)
    } else if primary {
        BACK
    } else if active {
        accent
    } else if in_sidebar {
        MUTED
    } else {
        WHITE
    };
    unsafe {
        FillRect(
            item.hDC,
            &rect,
            state.background_for(state.item_for(item.hwndItem)),
        );
        canvas.round(
            (
                rect.left,
                rect.top,
                rect.right - rect.left,
                rect.bottom - rect.top,
            ),
            s(12),
            color,
        );
        if active {
            canvas.round(
                (rect.left + s(4), rect.top + s(9), s(3), s(19)),
                s(3),
                accent,
            );
        }

        let mut text = [0u16; 96];
        let text_len = GetWindowTextW(item.hwndItem, text.as_mut_ptr(), text.len() as i32);
        let font = SendMessageW(item.hwndItem, WM_GETFONT, 0, 0) as HFONT;
        let previous = if font.is_null() {
            null_mut()
        } else {
            SelectObject(item.hDC, font)
        };
        SetBkMode(item.hDC, TRANSPARENT as i32);
        SetTextColor(item.hDC, ink);
        let mut text_rect = rect;
        let field = (PICK_LAYOUT..=PICK_OPACITY).contains(&id);
        if in_sidebar || field || id == MONITOR_MENU {
            text_rect.left += s(14);
            text_rect.right -= s(12);
        }
        if field || id == MONITOR_MENU {
            let mut arrow = RECT {
                left: rect.right - s(26),
                right: rect.right - s(8),
                ..rect
            };
            let mark = wide("⌄");
            SetTextColor(item.hDC, MUTED);
            DrawTextW(
                item.hDC,
                mark.as_ptr(),
                1,
                &mut arrow,
                DT_CENTER | DT_VCENTER | DT_SINGLELINE,
            );
            SetTextColor(item.hDC, ink);
            text_rect.right -= s(18);
        }
        DrawTextW(
            item.hDC,
            text.as_ptr(),
            text_len,
            &mut text_rect,
            DT_VCENTER
                | DT_SINGLELINE
                | DT_NOPREFIX
                | DT_END_ELLIPSIS
                | if in_sidebar || field || id == MONITOR_MENU {
                    DT_LEFT
                } else {
                    DT_CENTER
                },
        );
        if item.itemState & ODS_FOCUS != 0 {
            let mut focus_rect = rect;
            InflateRect(&mut focus_rect, -s(4), -s(4));
            DrawFocusRect(item.hDC, &focus_rect);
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
        (LAYOUT_BASE, LAYOUTS.len(), &mut appearance.layout),
    ] {
        if (base..base + length).contains(&id) {
            *value = id - base;
            return true;
        }
    }
    if let Some(offset) = id
        .checked_sub(METRIC_BASE)
        .filter(|offset| *offset < METRICS.len() * 3)
    {
        return edit_metrics(&mut appearance.metrics, offset / 3, offset % 3);
    }
    if id == LOW {
        appearance.show_low = !appearance.show_low;
        return true;
    }
    false
}

fn edit_metrics(metrics: &mut Metrics, row: usize, action: usize) -> bool {
    let neighbor = match action {
        0 => return metrics.toggle(metrics.order[row]),
        1 if row > 0 => row - 1,
        2 if row + 1 < metrics.order.len() => row + 1,
        _ => return false,
    };
    metrics.order.swap(row, neighbor);
    true
}

fn appearance_menu(window: HWND, state: &State, button: usize) {
    let appearance = state.appearance.get();
    let (title, base, selected, choices): (_, _, _, Vec<_>) = match button {
        PICK_LAYOUT => (
            "LAYOUT",
            LAYOUT_BASE,
            appearance.layout,
            LAYOUTS.into_iter().map(|label| (label, None)).collect(),
        ),
        PICK_POSITION => (
            if state.per_game.get() {
                "POSIÇÃO NESTE JOGO"
            } else {
                "POSIÇÃO PADRÃO"
            },
            CORNER_BASE,
            state.corner.get(),
            CORNERS.into_iter().map(|label| (label, None)).collect(),
        ),
        PICK_THEME => (
            "TEMA DO OVERLAY",
            THEME_BASE,
            appearance.theme,
            THEMES
                .iter()
                .map(|theme| (theme.name, Some(theme.card)))
                .collect(),
        ),
        PICK_COLOR => (
            "COR DE DESTAQUE",
            COLOR_BASE,
            appearance.color,
            COLORS
                .iter()
                .map(|&(label, color)| (label, Some(color)))
                .collect(),
        ),
        PICK_FONT => (
            "FONTE",
            FONT_BASE,
            appearance.font,
            FONTS.into_iter().map(|label| (label, None)).collect(),
        ),
        PICK_SIZE => (
            "TAMANHO",
            SIZE_BASE,
            appearance.size,
            SCALES.iter().map(|(label, _)| (*label, None)).collect(),
        ),
        PICK_OPACITY => (
            "OPACIDADE",
            OPACITY_BASE,
            appearance.opacity,
            OPACITIES.iter().map(|(label, _)| (*label, None)).collect(),
        ),
        _ => return,
    };
    let Some(mut menu) = Popup::new(window, appearance) else {
        return;
    };
    menu.choices(title, base, choices, selected);
    show_button_menu(window, state, button, menu);
}

fn gpu_menu(window: HWND, state: &State) {
    let Some(mut menu) = Popup::new(window, state.appearance.get()) else {
        return;
    };
    menu.heading("ADAPTADOR GRÁFICO", 324);
    let selected = state.gpu_id.borrow();
    menu.option(
        GPU_BASE,
        "Automática",
        "GPU do jogo ou por atividade",
        324,
        selected.is_empty(),
    );
    let choices = state.gpu_choices.borrow();
    if choices.is_empty() {
        menu.option(0, "Selecione um jogo para listar as GPUs", "", 324, false);
    } else {
        for (index, (id, name)) in choices.iter().enumerate() {
            menu.option(GPU_BASE + 1 + index, name, "", 324, *selected == *id);
        }
    }
    drop(choices);
    drop(selected);
    show_button_menu(window, state, GPU_MENU, menu);
}

fn window_menu(window: HWND, state: &State) {
    let Some(mut menu) = Popup::new(window, state.appearance.get()) else {
        return;
    };
    let choices = window_picker::choices();
    menu.heading("ESCOLHER JANELA DO JOGO", 392);
    if choices.is_empty() {
        menu.option(
            0,
            "Nenhuma janela encontrada",
            "Abra a partida e tente novamente.",
            392,
            false,
        );
    } else {
        for (index, choice) in choices.iter().enumerate() {
            menu.option(index + 1, &choice.title, &choice.detail, 392, false);
        }
    }
    let selected = track_button_menu(window, state, CHOOSE_WINDOW, menu);
    if let Some(choice) = selected.checked_sub(1).and_then(|index| choices.get(index)) {
        unsafe {
            PostMessageW(
                window,
                SELECT_WINDOW,
                choice.pid as usize,
                choice.window as isize,
            );
        }
    }
}

fn monitor_menu(window: HWND, state: &State) {
    let Some(mut menu) = Popup::new(window, state.appearance.get()) else {
        return;
    };
    let displays = displays::active();
    let preferred = state.monitor_id.borrow().clone();
    let available = displays.iter().any(|display| display.id == preferred);
    menu.heading("MONITOR DO OVERLAY", 320);
    menu.option(
        1,
        "Janela do jogo",
        "Segue o jogo em foco",
        320,
        preferred.is_empty(),
    );
    for (index, display) in displays.iter().enumerate() {
        let detail = format!(
            "{} × {}{}",
            display.bounds.right - display.bounds.left,
            display.bounds.bottom - display.bounds.top,
            if display.primary { " · principal" } else { "" },
        );
        menu.option(
            index + 2,
            &display.title(),
            &detail,
            320,
            display.id == preferred,
        );
    }
    if !preferred.is_empty() && !available {
        menu.option(
            0,
            "Tela salva indisponível",
            "Usando a janela do jogo",
            320,
            false,
        );
    }
    let selected = track_button_menu(window, state, MONITOR_MENU, menu);
    let device = if selected == 1 {
        Some(String::new())
    } else {
        selected
            .checked_sub(2)
            .and_then(|index| displays.get(index))
            .map(|display| display.id.clone())
    };
    if let Some(device) = device {
        state.monitor_id.replace(device);
        unsafe { PostMessageW(window, MONITOR_CHANGED, 0, 0) };
    }
}

fn show_button_menu(window: HWND, state: &State, button: usize, menu: Popup) {
    let selected = track_button_menu(window, state, button, menu);
    if selected != 0 {
        unsafe { PostMessageW(window, ACTION, selected, 0) };
    }
}

fn track_button_menu(window: HWND, state: &State, button: usize, menu: Popup) -> usize {
    let mut anchor: RECT = unsafe { zeroed() };
    if unsafe { GetWindowRect(GetDlgItem(window, button as i32), &mut anchor) } == 0 {
        return 0;
    }
    track_menu(window, state, menu, anchor.left, anchor.bottom, 0)
}

fn track_menu(window: HWND, state: &State, menu: Popup, x: i32, y: i32, flags: u32) -> usize {
    if state.popup.borrow().is_some() {
        return 0;
    }
    let handle = menu.root;
    state.popup.replace(Some(menu));
    // TrackPopupMenu dispatches owner-draw messages while the popup is open.
    let selected =
        unsafe { TrackPopupMenu(handle, TPM_RETURNCMD | flags, x, y, 0, window, null()) };
    state.popup.take();
    selected as usize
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

fn tray_menu(window: HWND, state: &State) {
    let Some(mut menu) = Popup::new(window, state.appearance.get()) else {
        return;
    };
    menu.heading("PULSO", 276);
    menu.option(OPEN, "Abrir painel", "", 276, false);
    menu.option(TOGGLE, "Mostrar ou ocultar overlay", "", 276, false);
    menu.option(QUIT, "Encerrar Pulso", "", 276, false);
    unsafe {
        let mut point: POINT = zeroed();
        GetCursorPos(&mut point);
        SetForegroundWindow(window);
        let action = track_menu(window, state, menu, point.x, point.y, TPM_RIGHTBUTTON);
        PostMessageW(window, WM_NULL, 0, 0);
        match action {
            OPEN => restore(window),
            id @ (TOGGLE | QUIT) => {
                PostMessageW(window, ACTION, id, 0);
            }
            _ => {}
        }
    }
}
