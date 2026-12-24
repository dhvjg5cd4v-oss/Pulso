use crate::appearance::{Appearance, COLORS, FONTS, GROUP_PALETTES, LAYOUTS, THEMES};
use crate::benchmark::DURATION_OPTIONS;
use crate::displays::{self, Display};
use crate::hotkeys::ACTIONS;
use crate::menu::Popup;
use crate::metrics::{METRICS, Metrics};
use crate::overlay::{BACK, CARD, WHITE, message, rgb, wide};
use crate::sensors::FanSensor;
use crate::ui_paint::{GdiPlus, Paint, mix};
use crate::window_picker;
use crate::{preferences::CORNERS, startup};
use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::io::Error;
use std::mem::{size_of, zeroed};
use std::ptr::{null, null_mut};
use std::time::{Duration, Instant};
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::Graphics::Dwm::{DWMWA_USE_IMMERSIVE_DARK_MODE, DwmSetWindowAttribute};
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::SystemServices::{SS_CENTERIMAGE, SS_ENDELLIPSIS, SS_NOPREFIX};
use windows_sys::Win32::UI::Controls::WM_MOUSELEAVE;
use windows_sys::Win32::UI::Controls::{
    DRAWITEMSTRUCT, EM_SETLIMITTEXT, MEASUREITEMSTRUCT, ODS_DISABLED, ODS_FOCUS, ODS_NOFOCUSRECT,
    ODS_SELECTED, ODT_MENU,
};
use windows_sys::Win32::UI::HiDpi::*;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    EnableWindow, GetFocus, IsWindowEnabled, TME_LEAVE, TRACKMOUSEEVENT, TrackMouseEvent, VK_RETURN,
};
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
const BENCHMARK_LIMIT_MENU: usize = 142;
pub const BENCHMARK_LIMIT_BASE: usize = 5300;
pub const CPU_HELP: usize = 106;
pub const UPDATE: usize = 108;
const UPDATE_OVERVIEW: usize = 143;
const UPDATE_NOTICE: usize = 210;
const UPDATE_SYSTEM_NOTICE: usize = 211;
pub const RESET_SHORTCUTS: usize = 109;
pub const SHORTCUT_BASE: usize = 110;
const SHORTCUT_HINT: usize = 204;
const COLOR_BASE: usize = 5500;
const FONT_BASE: usize = 310;
const THEME_BASE: usize = 320;
pub const CORNER_BASE: usize = 350;
const LOW: usize = 360;
pub const STARTUP: usize = 361;
pub const AUTO_CAPTURE: usize = 362;
pub const START_MINIMIZED: usize = 363;
const LAYOUT_BASE: usize = 370;
const GROUP_PALETTE_BASE: usize = 380;
pub const GPU_BASE: usize = 400;
const GPU_MENU: usize = 114;
const COOLER_MENU: usize = 145;
const COOLER_BASE: usize = 5400;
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
const COMPARE_FRAMEGEN: usize = 147;
pub const PICK_NATIVE_RUN: usize = 148;
pub const PICK_FRAMEGEN_RUN: usize = 149;
const BACK_TO_BENCHMARK: usize = 150;
const PROFILE_SCOPE: usize = 206;
const BENCHMARK_STATUS: usize = 207;
const BENCHMARK_DETAIL: usize = 208;
const BENCHMARK_SUMMARY: usize = 209;
const NATIVE_RUN: usize = 212;
const FRAMEGEN_RUN: usize = 213;
const FPS_VARIATION: usize = 214;
const METRIC_LABEL: usize = 5100;
const METRIC_PAGE_LABEL: usize = 5110;
pub const METRIC_PREVIOUS: usize = 5111;
pub const METRIC_NEXT: usize = 5112;
const GRAPH_METRICS: usize = 5114;
pub const THERMAL_LIMITS: usize = 146;
pub const IGNORED_APPS: usize = 151;
const METRIC_BASE: usize = 5200;
const METRICS_PER_PAGE: usize = 8;
const METRIC_PAGES: usize = METRICS.len().div_ceil(METRICS_PER_PAGE);
const PICK_LAYOUT: usize = 130;
const PICK_POSITION: usize = 131;
const PICK_THEME: usize = 132;
const PICK_COLOR: usize = 133;
const PICK_FONT: usize = 134;
pub const SIZE_INPUT: usize = 135;
pub const OPACITY_INPUT: usize = 136;
const STATUS: usize = 201;
const DETAIL: usize = 202;
const CPU_DETAIL: usize = 203;
const SIZE_LABEL: usize = 215;
const OPACITY_LABEL: usize = 216;
const SIZE_ROW: i32 = 268;
const OPACITY_ROW: i32 = 303;
const TRAY_EVENT: u32 = WM_APP + 2;
const WIDTH: i32 = 664;
const HEIGHT: i32 = 416;
const SIDEBAR_WIDTH: i32 = 152;
const SIDEBAR: COLORREF = rgb(13, 17, 23);
const PANEL_TEXT: COLORREF = rgb(210, 221, 232);
const DISABLED_TEXT: COLORREF = rgb(156, 172, 190);
const PANEL_FONTS: [(i32, i32); 6] = [
    (30, 700),
    (16, 500),
    (21, 600),
    (13, 700),
    (14, 600),
    (12, 600),
];
const ACTION_LEFT: i32 = 192;
const ACTION_RIGHT: i32 = 413;
const ACTION_WIDTH: i32 = 209;
const BUTTON_HEIGHT: i32 = 36;
const COMPACT_HEIGHT: i32 = 32;
const BUTTON_RADIUS: i32 = 7;
const CARD_RADIUS: i32 = 11;
const BRAND_TOP: i32 = 20;
const BRAND_HEIGHT: i32 = 36;
const LOGO_SIZE: i32 = 24;
const BORDER: COLORREF = rgb(46, 58, 73);
const BUTTON: COLORREF = rgb(39, 50, 63);
const STYLE: u32 = WS_OVERLAPPEDWINDOW | WS_CLIPCHILDREN;
const CONTENT_LEFT: i32 = 174;
const CONTENT_WIDTH: i32 = 466;
const MAX_CONTENT_WIDTH: i32 = 1120;
const MAX_CONTENT_HEIGHT: i32 = 680;
const BUTTON_PADDING: i32 = 10;
const MENU_ARROW_PADDING: i32 = 25;
const METRIC_LEFT: i32 = 186;
const METRIC_CONTENT_WIDTH: i32 = 442;
const METRIC_LABEL_GAP: i32 = 8;
const METRIC_BUTTON_WIDTH: i32 = 76;
const METRIC_BUTTON_GAP: i32 = 6;

#[derive(Clone, Copy, Default, PartialEq, Eq)]
enum Page {
    #[default]
    Overview,
    Appearance,
    Metrics,
    Benchmark,
    FrameGen,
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
            Self::Appearance => &[(174, 75, 466, 330)],
            Self::Metrics => &[(174, 75, 466, 303)],
            Self::Benchmark => &[(174, 75, 466, 142), (174, 232, 466, 156)],
            Self::FrameGen => &[
                (174, 75, 466, 96),
                (174, 183, 466, 96),
                (174, 291, 466, 104),
            ],
            Self::Shortcuts => &[(174, 75, 466, 297)],
            Self::System => &[(174, 75, 466, 131), (174, 222, 466, 138)],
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

    const fn action(id: usize, text: &'static str, x: i32, y: i32) -> Self {
        Self::new(id, text, (x, y, ACTION_WIDTH, BUTTON_HEIGHT), 4)
    }

    fn is_button(self) -> bool {
        self.font == 4 && self.percentage_row().is_none()
    }

    fn is_edit(self) -> bool {
        matches!(self.id, SIZE_INPUT | OPACITY_INPUT)
    }

    fn percentage_row(self) -> Option<i32> {
        match self.id {
            SIZE_LABEL | SIZE_INPUT => Some(SIZE_ROW),
            OPACITY_LABEL | OPACITY_INPUT => Some(OPACITY_ROW),
            _ => None,
        }
    }

    fn in_sidebar(self) -> bool {
        self.bounds.0 < SIDEBAR_WIDTH
    }

    fn metric_row(self) -> Option<usize> {
        if (METRIC_BASE..METRIC_BASE + METRICS_PER_PAGE * 3).contains(&self.id) {
            Some((self.id - METRIC_BASE) / 3)
        } else {
            self.id
                .checked_sub(METRIC_LABEL)
                .filter(|&row| row < METRICS_PER_PAGE)
        }
    }
}

const SHELL_ITEMS: &[Item] = &[
    Item::new(NAV_OVERVIEW, "Visão geral", (12, 76, 128, BUTTON_HEIGHT), 4),
    Item::new(
        NAV_APPEARANCE,
        "Aparência",
        (12, 119, 128, BUTTON_HEIGHT),
        4,
    ),
    Item::new(NAV_METRICS, "Métricas", (12, 162, 128, BUTTON_HEIGHT), 4),
    Item::new(NAV_BENCHMARK, "Benchmark", (12, 205, 128, BUTTON_HEIGHT), 4),
    Item::new(NAV_SHORTCUTS, "Atalhos", (12, 248, 128, BUTTON_HEIGHT), 4),
    Item::new(NAV_SYSTEM, "Sistema", (12, 291, 128, BUTTON_HEIGHT), 4),
    Item::new(HIDE, "Recolher", (12, 340, 128, BUTTON_HEIGHT), 4),
    Item::new(
        0,
        concat!("v", env!("CARGO_PKG_VERSION")),
        (25, 383, 112, 23),
        1,
    ),
];

const OVERVIEW_ITEMS: &[Item] = &[
    Item::new(0, "Visão geral", (174, 18, 466, 42), 0),
    Item::new(0, "CAPTURA", (192, 88, 427, 20), 3),
    Item::new(STATUS, "", (192, 109, 428, 28), 2),
    Item::new(DETAIL, "", (192, 140, 428, 37), 1),
    Item::action(CHOOSE_WINDOW, "Escolher janela", ACTION_LEFT, 182),
    Item::action(PREPARE, "Preparar", ACTION_RIGHT, 182),
    Item::new(0, "OVERLAY", (192, 263, 427, 20), 3),
    Item::action(MONITOR_MENU, "Monitor · jogo em foco", ACTION_LEFT, 291),
    Item::action(TOGGLE, "Ocultar overlay", ACTION_RIGHT, 291),
    Item::new(UPDATE_NOTICE, "", (ACTION_LEFT, 373, 209, 23), 1),
    Item::action(UPDATE_OVERVIEW, "Atualizar Pulso", ACTION_RIGHT, 365),
];

const APPEARANCE_ITEMS: &[Item] = &[
    Item::new(0, "Aparência", (174, 18, 466, 42), 0),
    Item::new(PICK_LAYOUT, "", (192, 93, ACTION_WIDTH, COMPACT_HEIGHT), 4),
    Item::new(
        PICK_POSITION,
        "",
        (192, 128, ACTION_WIDTH, COMPACT_HEIGHT),
        4,
    ),
    Item::new(PICK_THEME, "", (192, 163, ACTION_WIDTH, COMPACT_HEIGHT), 4),
    Item::new(PICK_COLOR, "", (192, 198, ACTION_WIDTH, COMPACT_HEIGHT), 4),
    Item::new(PICK_FONT, "", (192, 233, ACTION_WIDTH, COMPACT_HEIGHT), 4),
    Item::new(
        SIZE_LABEL,
        "Tamanho 50–150%",
        (202, SIZE_ROW + 6, 127, 20),
        5,
    ),
    Item::new(SIZE_INPUT, "", (341, SIZE_ROW + 8, 33, 17), 4),
    Item::new(
        OPACITY_LABEL,
        "Opacidade 50–100%",
        (202, OPACITY_ROW + 6, 127, 20),
        5,
    ),
    Item::new(OPACITY_INPUT, "", (341, OPACITY_ROW + 8, 33, 17), 4),
    Item::new(LOW, "", (192, 342, ACTION_WIDTH, COMPACT_HEIGHT), 4),
    Item::new(
        0,
        "PALETAS CPU / GPU",
        (ACTION_RIGHT, 93, ACTION_WIDTH, 20),
        3,
    ),
    Item::new(
        PROFILE_SCOPE,
        "Perfil padrão",
        (ACTION_RIGHT, 341, ACTION_WIDTH, 20),
        1,
    ),
    Item::new(
        RESTORE_PROFILE,
        "Usar padrão neste jogo",
        (ACTION_RIGHT, 367, ACTION_WIDTH, COMPACT_HEIGHT),
        4,
    ),
];

const PALETTE_ITEMS: [Item; GROUP_PALETTES.len()] = palette_items();

const fn palette_items() -> [Item; GROUP_PALETTES.len()] {
    let mut items = [Item::new(0, "", (0, 0, 0, 0), 4); GROUP_PALETTES.len()];
    let mut index = 0;
    while index < items.len() {
        items[index] = Item::new(
            GROUP_PALETTE_BASE + index,
            GROUP_PALETTES[index].0,
            (ACTION_RIGHT, 117 + index as i32 * 27, ACTION_WIDTH, 25),
            4,
        );
        index += 1;
    }
    items
}

const METRIC_ROWS: [Item; 4 * METRICS_PER_PAGE] = metric_rows();

const fn metric_rows() -> [Item; 4 * METRICS_PER_PAGE] {
    let mut items = [Item::new(0, "", (0, 0, 0, 0), 1); 4 * METRICS_PER_PAGE];
    let mut row = 0;
    while row < METRICS_PER_PAGE {
        let y = 92 + row as i32 * 35;
        let base = METRIC_BASE + row * 3;
        let actions =
            METRIC_LEFT + METRIC_CONTENT_WIDTH - 3 * METRIC_BUTTON_WIDTH - 2 * METRIC_BUTTON_GAP;
        let step = METRIC_BUTTON_WIDTH + METRIC_BUTTON_GAP;
        items[row * 4] = Item::new(
            METRIC_LABEL + row,
            "",
            (
                METRIC_LEFT,
                y + 6,
                actions - METRIC_LEFT - METRIC_LABEL_GAP,
                23,
            ),
            1,
        );
        items[row * 4 + 1] = Item::new(
            base,
            "Mostrar",
            (actions, y, METRIC_BUTTON_WIDTH, COMPACT_HEIGHT),
            4,
        );
        items[row * 4 + 2] = Item::new(
            base + 1,
            "Subir",
            (actions + step, y, METRIC_BUTTON_WIDTH, COMPACT_HEIGHT),
            4,
        );
        items[row * 4 + 3] = Item::new(
            base + 2,
            "Descer",
            (actions + 2 * step, y, METRIC_BUTTON_WIDTH, COMPACT_HEIGHT),
            4,
        );
        row += 1;
    }
    items
}

const BENCHMARK_ITEMS: &[Item] = &[
    Item::new(0, "Benchmark", (174, 18, 238, 42), 0),
    Item::new(BENCHMARK_LIMIT_MENU, "", (432, 21, 208, BUTTON_HEIGHT), 4),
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
    Item::action(BENCHMARK, "Iniciar gravação", ACTION_LEFT, 168),
    Item::action(OPEN_BENCHMARKS, "Abrir pasta dos CSVs", ACTION_RIGHT, 168),
    Item::new(0, "ÚLTIMA SESSÃO", (192, 251, 210, 20), 3),
    Item::action(COMPARE_FRAMEGEN, "Comparar FrameGen", ACTION_RIGHT, 243),
    Item::new(
        BENCHMARK_SUMMARY,
        "Nenhuma sessão nesta execução.",
        (192, 287, 428, 83),
        1,
    ),
];

const FRAMEGEN_ITEMS: &[Item] = &[
    Item::new(0, "FrameGen", (174, 18, 238, 42), 0),
    Item::action(BACK_TO_BENCHMARK, "Voltar ao benchmark", ACTION_RIGHT, 21),
    Item::new(0, "Sem FrameGen", (192, 87, 200, 28), 2),
    Item::action(PICK_NATIVE_RUN, "Escolher CSV", ACTION_RIGHT, 84),
    Item::new(
        NATIVE_RUN,
        "Selecione o CSV da captura.",
        (192, 125, 428, 43),
        1,
    ),
    Item::new(0, "Com FrameGen", (192, 195, 200, 28), 2),
    Item::action(PICK_FRAMEGEN_RUN, "Escolher CSV", ACTION_RIGHT, 192),
    Item::new(
        FRAMEGEN_RUN,
        "Selecione o CSV da captura.",
        (192, 233, 428, 43),
        1,
    ),
    Item::new(
        FPS_VARIATION,
        "Variação do FPS medido · —",
        (192, 302, 428, 27),
        2,
    ),
    Item::new(
        0,
        "Grave a mesma cena com o FrameGen desligado e ligado. O PresentMon mede as apresentações do jogo.",
        (192, 338, 428, 48),
        1,
    ),
];

const SHORTCUT_ITEMS: &[Item] = &[
    Item::new(0, "Atalhos", (174, 18, 466, 42), 0),
    Item::new(
        0,
        "Selecionar jogo em foco",
        (192, 104, ACTION_WIDTH, 22),
        1,
    ),
    Item::new(
        SHORTCUT_BASE,
        "",
        (ACTION_RIGHT, 96, ACTION_WIDTH, COMPACT_HEIGHT),
        4,
    ),
    Item::new(0, "Alternar overlay", (192, 145, ACTION_WIDTH, 22), 1),
    Item::new(
        SHORTCUT_BASE + 1,
        "",
        (ACTION_RIGHT, 137, ACTION_WIDTH, COMPACT_HEIGHT),
        4,
    ),
    Item::new(0, "Encerrar o Pulso", (192, 186, ACTION_WIDTH, 22), 1),
    Item::new(
        SHORTCUT_BASE + 2,
        "",
        (ACTION_RIGHT, 178, ACTION_WIDTH, COMPACT_HEIGHT),
        4,
    ),
    Item::new(0, "Gravar benchmark", (192, 227, ACTION_WIDTH, 22), 1),
    Item::new(
        SHORTCUT_BASE + 3,
        "",
        (ACTION_RIGHT, 219, ACTION_WIDTH, COMPACT_HEIGHT),
        4,
    ),
    Item::new(SHORTCUT_HINT, "", (192, 262, 419, 38), 1),
    Item::action(RESET_SHORTCUTS, "Restaurar padrões", ACTION_LEFT, 317),
];

const SYSTEM_ITEMS: &[Item] = &[
    Item::new(0, "Sistema", (174, 18, 466, 42), 0),
    Item::new(0, "HARDWARE", (ACTION_LEFT, 90, 110, 20), 3),
    Item::new(CPU_DETAIL, "", (312, 88, 310, 23), 1),
    Item::action(GPU_MENU, "GPU · automática", ACTION_LEFT, 120),
    Item::action(CPU_HELP, "Ajuda com a CPU", ACTION_RIGHT, 120),
    Item::action(COOLER_MENU, "Cooler · automático", ACTION_LEFT, 161),
    Item::action(THERMAL_LIMITS, "Limites térmicos", ACTION_RIGHT, 161),
    Item::new(0, "APLICATIVO", (ACTION_LEFT, 237, 209, 20), 3),
    Item::action(STARTUP, "", ACTION_LEFT, 269),
    Item::action(UPDATE, "Buscar atualizações", ACTION_RIGHT, 269),
    Item::action(AUTO_CAPTURE, "", ACTION_LEFT, 311),
    Item::action(START_MINIMIZED, "", ACTION_RIGHT, 311),
    Item::new(UPDATE_SYSTEM_NOTICE, "", (ACTION_RIGHT, 237, 209, 23), 1),
    Item::action(IGNORED_APPS, "Aplicativos ignorados", ACTION_LEFT, 371),
    Item::action(QUIT, "Encerrar Pulso", ACTION_RIGHT, 371),
];

const SECTIONS: &[(Option<Page>, &[Item])] = &[
    (None, SHELL_ITEMS),
    (Some(Page::Overview), OVERVIEW_ITEMS),
    (Some(Page::Appearance), APPEARANCE_ITEMS),
    (Some(Page::Appearance), &PALETTE_ITEMS),
    (
        Some(Page::Metrics),
        &[
            Item::new(0, "Métricas", (174, 18, 156, 42), 0),
            Item::new(GRAPH_METRICS, "", (471, 21, 169, BUTTON_HEIGHT), 4),
            Item::new(
                METRIC_PREVIOUS,
                "Anterior",
                (360, 382, 91, COMPACT_HEIGHT),
                4,
            ),
            Item::new(METRIC_PAGE_LABEL, "", (467, 389, 56, 23), 1),
            Item::new(METRIC_NEXT, "Próxima", (537, 382, 91, COMPACT_HEIGHT), 4),
        ],
    ),
    (Some(Page::Metrics), &METRIC_ROWS),
    (Some(Page::Benchmark), BENCHMARK_ITEMS),
    (Some(Page::FrameGen), FRAMEGEN_ITEMS),
    (Some(Page::Shortcuts), SHORTCUT_ITEMS),
    (Some(Page::System), SYSTEM_ITEMS),
];

#[cfg(test)]
mod layout_tests {
    use super::*;
    use crate::metrics::Metric;

    #[test]
    fn system_actions_share_a_grid_at_supported_display_scales() {
        for dpi in [96, 120, 144, 168, 192] {
            for item in SYSTEM_ITEMS.iter().filter(|item| item.is_button()) {
                let (x, y, width, height) = item.bounds;
                let rect = pixels(item.bounds, dpi);
                assert!(matches!(x, ACTION_LEFT | ACTION_RIGHT));
                assert_eq!((width, height), (ACTION_WIDTH, BUTTON_HEIGHT));
                assert_eq!(rect.top, scale(y, dpi));
                assert!((rect.right - rect.left - scale(ACTION_WIDTH, dpi)).abs() <= 1);
                assert_eq!(rect.bottom - rect.top, scale(BUTTON_HEIGHT, dpi));
            }
        }
        for item in SHELL_ITEMS.iter().filter(|item| item.is_button()) {
            assert_eq!((item.bounds.2, item.bounds.3), (128, BUTTON_HEIGHT));
        }
    }

    #[test]
    fn every_accent_option_maps_to_its_own_color() {
        let mut appearance = Appearance::default();
        for (index, (_, color)) in COLORS.into_iter().enumerate() {
            assert!(apply_appearance_choice(&mut appearance, COLOR_BASE + index));
            assert_eq!(appearance.accent(), color);
        }
        assert!(apply_appearance_choice(&mut appearance, FONT_BASE + 1));
        assert_eq!(appearance.font, 1);
        assert_eq!(appearance.color, COLORS.len() - 1);
    }

    #[test]
    fn switch_animation_starts_at_the_previous_position_and_settles() {
        let start = Instant::now();
        let motion = SwitchMotion {
            enabled: true,
            from: 0.0,
            started: start,
        };
        assert_eq!(motion.position(start), 0.0);
        assert!((0.0..1.0).contains(&motion.position(start + SWITCH_DURATION / 2)));
        assert_eq!(motion.position(start + SWITCH_DURATION), 1.0);
    }

    #[test]
    fn switch_thumb_has_contrast_even_with_white_accent() {
        fn luminance(color: COLORREF) -> f64 {
            let channel = |shift| {
                let value = f64::from((color >> shift) & 255u32) / 255.0;
                if value <= 0.04045 {
                    value / 12.92
                } else {
                    ((value + 0.055) / 1.055).powf(2.4)
                }
            };
            0.2126 * channel(0) + 0.7152 * channel(8) + 0.0722 * channel(16)
        }
        for (name, accent) in COLORS {
            for step in 0..=10 {
                let track = switch_track_color(accent, f32::from(step as u8) / 10.0);
                assert!(
                    (luminance(WHITE) + 0.05) / (luminance(track) + 0.05) >= 3.0,
                    "{name}"
                );
            }
        }
    }

    #[test]
    fn percentage_rows_align_with_the_appearance_controls_at_each_size() {
        for (width, height, dpi) in [
            (664, 416, 96),
            (1820, 970, 96),
            (1440, 860, 144),
            (1024, 550, 192),
        ] {
            let layout = PanelLayout::fit(width, height, dpi);
            let standard = layout.item(APPEARANCE_ITEMS[1], Some(Page::Appearance));
            for top in [SIZE_ROW, OPACITY_ROW] {
                let row = layout.percentage_row(top);
                assert_eq!(
                    (row.container.left, row.container.right),
                    (standard.left, standard.right)
                );
                assert!(row.label.right < row.field.left);
                assert!(row.field.left < row.input.left && row.input.right < row.field.right);
                assert!(row.field.top < row.input.top && row.input.bottom < row.field.bottom);
                assert!(
                    row.container.top < row.field.top && row.field.bottom < row.container.bottom
                );
            }
        }
    }

    #[test]
    fn resizable_content_grows_and_stays_inside_the_client() {
        let cases = [
            (664, 416, 96),
            (960, 580, 96),
            (1820, 970, 96),
            (1366, 684, 144),
            (1024, 550, 192),
        ];
        for (width, height, dpi) in cases {
            let layout = PanelLayout::fit(width, height, dpi);
            for &(page, items) in SECTIONS {
                for &item in items {
                    let rect = layout.item(item, page);
                    assert!(
                        rect.left >= 0
                            && rect.top >= 0
                            && rect.right <= width
                            && rect.bottom <= height,
                        "{width}×{height} at {dpi} DPI, label {:?}",
                        item.text
                    );
                    for &(other_page, others) in SECTIONS {
                        if other_page != page {
                            continue;
                        }
                        for other in others.iter().filter(|other| item.bounds != other.bounds) {
                            let other = layout.item(*other, page);
                            assert!(
                                rect.right <= other.left
                                    || other.right <= rect.left
                                    || rect.bottom <= other.top
                                    || other.bottom <= rect.top,
                                "{width}×{height} at {dpi} DPI, label {:?}",
                                item.text
                            );
                        }
                    }
                }
            }
        }
        let compact = PanelLayout::fit(664, 416, 96);
        let maximized = PanelLayout::fit(1820, 970, 96);
        assert!(maximized.content_width > compact.content_width);
        assert!(maximized.content_height > compact.content_height);
    }

    #[test]
    fn menu_labels_fit_the_actual_windows_fonts() {
        fn assert_width(dc: HDC, label: &str, available: i32, dpi: u32) {
            let text = wide(label);
            let mut size = SIZE::default();
            assert_ne!(
                unsafe {
                    GetTextExtentPoint32W(dc, text.as_ptr(), text.len() as i32 - 1, &mut size)
                },
                0
            );
            assert!(
                available >= size.cx,
                "{label}: {} pixels for {available} at {dpi} DPI",
                size.cx
            );
        }

        let dc = unsafe { CreateCompatibleDC(null_mut()) };
        assert!(!dc.is_null());
        for dpi in [96, 120, 144, 168, 192] {
            let smaller = PanelLayout::fit(scale(WIDTH, dpi), scale(HEIGHT, dpi), dpi);
            let expanded = PanelLayout::fit(scale(1260, dpi), scale(680, dpi), dpi);
            let (size, weight) = PANEL_FONTS[4];
            let font = panel_font(dpi, size, weight);
            assert!(!font.is_null());
            let previous = unsafe { SelectObject(dc, font) };
            for layout in [smaller, expanded] {
                for (offset, label) in [(1, "Ocultar"), (2, "Subir"), (3, "Descer"), (1, "Mostrar")]
                {
                    let button = layout.item(METRIC_ROWS[offset], Some(Page::Metrics));
                    let available =
                        button.right - button.left - 2 * scale(BUTTON_PADDING, layout.dpi);
                    assert_width(dc, label, available, dpi);
                }
            }
            for label in [
                "Iniciar no Windows · não",
                "Captura automática · não",
                "Abrir recolhido · não",
            ] {
                assert_width(
                    dc,
                    label,
                    scale(ACTION_WIDTH - 2 * BUTTON_PADDING, dpi),
                    dpi,
                );
            }
            for label in CORNERS.into_iter().chain([
                "GPU · manual ausente",
                "Cooler · sensor ausente",
                "Monitor · jogo em foco",
                "Monitor · tela ausente",
                "Coluna horizontal",
                "Coluna vertical",
            ]) {
                assert_width(
                    dc,
                    label,
                    scale(ACTION_WIDTH - BUTTON_PADDING - MENU_ARROW_PADDING, dpi),
                    dpi,
                );
            }
            unsafe {
                SelectObject(dc, previous);
                DeleteObject(font);
            }
            let (size, weight) = PANEL_FONTS[5];
            let font = panel_font(dpi, size, weight);
            let previous = unsafe { SelectObject(dc, font) };
            for &item in APPEARANCE_ITEMS
                .iter()
                .filter(|item| matches!(item.id, SIZE_LABEL | OPACITY_LABEL))
            {
                let rect = smaller.item(item, Some(Page::Appearance));
                assert_width(dc, item.text, rect.right - rect.left, dpi);
            }
            unsafe {
                SelectObject(dc, previous);
                DeleteObject(font);
            }
            let (size, weight) = PANEL_FONTS[1];
            let font = panel_font(dpi, size, weight);
            assert!(!font.is_null());
            let previous = unsafe { SelectObject(dc, font) };
            assert_width(
                dc,
                "Potência da CPU · requer administrador",
                scale(310, dpi),
                dpi,
            );
            for layout in [smaller, expanded] {
                for (row, metric) in METRICS.into_iter().enumerate() {
                    let rect =
                        layout.item(METRIC_ROWS[row % METRICS_PER_PAGE * 4], Some(Page::Metrics));
                    assert_width(dc, metric.label(), rect.right - rect.left, dpi);
                }
                for &item in SHORTCUT_ITEMS
                    .iter()
                    .filter(|item| item.font == 1 && !item.text.is_empty())
                {
                    let rect = layout.item(item, Some(Page::Shortcuts));
                    assert_width(dc, item.text, rect.right - rect.left, dpi);
                }
            }
            unsafe {
                SelectObject(dc, previous);
                DeleteObject(font);
            }
        }
        unsafe { DeleteDC(dc) };
    }

    #[test]
    fn win32_panel_opens_maximized_then_reflows_when_restored() {
        if std::env::var_os("CI").is_none() {
            return;
        }

        let panel = Panel::open(Appearance::default(), false, String::new()).expect("native panel");
        let window = panel.window;
        assert_ne!(unsafe { IsZoomed(window) }, 0);
        let mut before = RECT::default();
        let mut after = RECT::default();
        unsafe {
            GetClientRect(window, &mut before);
            ShowWindow(window, SW_RESTORE);
            GetClientRect(window, &mut after);
            assert_eq!(IsZoomed(window), 0);
            assert!(after.right <= before.right && after.bottom <= before.bottom);
            let expected = PanelLayout::fit(after.right, after.bottom, window_dpi(window));
            assert_eq!(panel.state.layout.get(), expected);
            SendMessageW(window, WM_COMMAND, NAV_METRICS, 0);
            let control = GetDlgItem(window, (METRIC_BASE + 2) as i32);
            assert_ne!(IsWindowVisible(control), 0);
            let mut bounds = RECT::default();
            GetClientRect(control, &mut bounds);
            let expected = expected.item(METRIC_ROWS[3], Some(Page::Metrics));
            assert_eq!(bounds.right, expected.right - expected.left);
        }
        maximize(window);
        check_composited_page_switches(&panel);
        check_metric_toggle_paints_immediately(&panel);
        check_second_metric_page(&panel);
        check_appearance_controls(&panel);
        check_update_notice(&panel);
        unsafe {
            SendMessageW(window, WM_COMMAND, NAV_BENCHMARK, 0);
            SendMessageW(window, WM_COMMAND, COMPARE_FRAMEGEN, 0);
            assert_ne!(
                IsWindowVisible(GetDlgItem(window, PICK_NATIVE_RUN as i32)),
                0
            );
            assert_ne!(
                IsWindowVisible(GetDlgItem(window, PICK_FRAMEGEN_RUN as i32)),
                0
            );
            assert_eq!(IsWindowVisible(GetDlgItem(window, BENCHMARK as i32)), 0);
            SendMessageW(window, WM_COMMAND, BACK_TO_BENCHMARK, 0);
            assert_ne!(IsWindowVisible(GetDlgItem(window, BENCHMARK as i32)), 0);
        }
        if panel.state.tray.get() {
            hide_to_tray(window, &panel.state);
            assert_eq!(unsafe { IsWindowVisible(window) }, 0);
            restore(window, &panel.state);
            assert_ne!(unsafe { IsZoomed(window) }, 0);
        }
    }

    fn check_appearance_controls(panel: &Panel) {
        let window = panel.window;
        unsafe {
            SendMessageW(window, WM_COMMAND, NAV_APPEARANCE, 0);
            for (id, text, value) in [(SIZE_INPUT, "149", 149), (OPACITY_INPUT, "20", 50)] {
                let control = GetDlgItem(window, id as i32);
                assert_ne!(IsWindowVisible(control), 0);
                SetWindowTextW(control, wide(text).as_ptr());
                SendMessageW(control, WM_KEYDOWN, usize::from(VK_RETURN), 0);
                let mut event = MSG::default();
                assert_ne!(
                    PeekMessageW(&mut event, window, ACTION, ACTION, PM_REMOVE),
                    0
                );
                assert_eq!((event.wParam, event.lParam), (id, value));
                let mut appearance = panel.state.appearance.get();
                assert!(set_percentage(&mut appearance, id, value));
                panel.set_appearance(appearance);
            }
            let choice = GROUP_PALETTE_BASE + GROUP_PALETTES.len() - 1;
            SendMessageW(GetDlgItem(window, choice as i32), BM_CLICK, 0, 0);
            let mut event = MSG::default();
            assert_ne!(
                PeekMessageW(&mut event, window, ACTION, ACTION, PM_REMOVE),
                0
            );
            assert_eq!(event.wParam, choice);
            let mut appearance = panel.state.appearance.get();
            assert!(apply_appearance_choice(&mut appearance, choice));
            assert_eq!(appearance.group_palette, GROUP_PALETTES.len() - 1);
        }
    }

    fn check_update_notice(panel: &Panel) {
        let window = panel.window;
        unsafe {
            SendMessageW(window, WM_COMMAND, NAV_OVERVIEW, 0);
            let notice = GetDlgItem(window, UPDATE_NOTICE as i32);
            let button = GetDlgItem(window, UPDATE_OVERVIEW as i32);
            assert_eq!(IsWindowVisible(notice), 0);
            panel.set_update(Some("99.0.0"), false);
            assert_ne!(IsWindowVisible(notice), 0);
            assert_ne!(IsWindowVisible(button), 0);
            SendMessageW(window, WM_COMMAND, NAV_SYSTEM, 0);
            assert_eq!(IsWindowVisible(notice), 0);
            assert_ne!(
                IsWindowVisible(GetDlgItem(window, UPDATE_SYSTEM_NOTICE as i32)),
                0
            );
            SendMessageW(window, WM_COMMAND, NAV_OVERVIEW, 0);
            SendMessageW(button, BM_CLICK, 0, 0);
            let mut event = MSG::default();
            assert_ne!(
                PeekMessageW(&mut event, window, ACTION, ACTION, PM_REMOVE),
                0
            );
            assert_eq!(event.wParam, UPDATE);
            panel.set_update(None, false);
            assert_eq!(IsWindowVisible(notice), 0);
            assert_eq!(IsWindowVisible(button), 0);
        }
    }

    fn check_second_metric_page(panel: &Panel) {
        let window = panel.window;
        panel.change_metric_page(true);
        unsafe {
            let mut label = [0u16; 32];
            let length = GetDlgItemTextW(
                window,
                METRIC_LABEL as i32,
                label.as_mut_ptr(),
                label.len() as i32,
            );
            assert_eq!(
                String::from_utf16_lossy(&label[..length as usize]),
                Metric::GpuHotspot.label()
            );
            let last = GetDlgItem(window, (METRIC_LABEL + METRICS_PER_PAGE - 1) as i32);
            assert_ne!(IsWindowVisible(last), 0);
            let length = GetWindowTextW(last, label.as_mut_ptr(), label.len() as i32);
            assert_eq!(
                String::from_utf16_lossy(&label[..length as usize]),
                Metric::GameRam.label()
            );
            SendMessageW(GetDlgItem(window, METRIC_BASE as i32), BM_CLICK, 0, 0);
            let mut event = MSG::default();
            assert_ne!(
                PeekMessageW(&mut event, window, ACTION, ACTION, PM_REMOVE),
                0
            );
            assert_eq!(event.wParam, METRIC_BASE + METRICS_PER_PAGE * 3);
            let mut appearance = panel.state.appearance.get();
            assert!(apply_appearance_choice(&mut appearance, event.wParam));
            assert!(appearance.metrics.shows(Metric::GpuHotspot));
        }
        panel.change_metric_page(false);
        assert_ne!(
            unsafe {
                IsWindowVisible(GetDlgItem(
                    window,
                    (METRIC_LABEL + METRICS_PER_PAGE - 1) as i32,
                ))
            },
            0
        );
    }

    fn check_metric_toggle_paints_immediately(panel: &Panel) {
        let window = panel.window;
        let mut appearance = Appearance::default();
        let button = unsafe { GetDlgItem(window, METRIC_BASE as i32) };
        assert_ne!(unsafe { IsWindowVisible(button) }, 0);
        for label in ["Mostrar", "Ocultar", "Mostrar", "Ocultar"] {
            unsafe {
                SendMessageW(button, BM_CLICK, 0, 0);
                let mut event = MSG::default();
                assert_ne!(
                    PeekMessageW(&mut event, window, ACTION, ACTION, PM_REMOVE),
                    0
                );
                assert_eq!(event.wParam, METRIC_BASE);
                assert!(apply_appearance_choice(&mut appearance, event.wParam));
                panel.set_appearance(appearance);

                let mut actual = [0u16; 24];
                let size = GetWindowTextW(button, actual.as_mut_ptr(), actual.len() as i32);
                assert_eq!(String::from_utf16_lossy(&actual[..size as usize]), label);
                assert!(panel.state.page.get() == Page::Metrics);
                assert_eq!(GetUpdateRect(window, null_mut(), 0), 0);
                assert_eq!(GetUpdateRect(button, null_mut(), 0), 0);
            }
        }
    }

    fn check_composited_page_switches(panel: &Panel) {
        let window = panel.window;
        unsafe {
            assert_ne!(
                GetWindowLongW(window, GWL_EXSTYLE) as u32 & WS_EX_COMPOSITED,
                0
            );
            for _ in 0..3 {
                for page in [
                    NAV_OVERVIEW,
                    NAV_APPEARANCE,
                    NAV_SHORTCUTS,
                    NAV_BENCHMARK,
                    NAV_SYSTEM,
                    NAV_METRICS,
                ] {
                    SendMessageW(window, WM_COMMAND, page, 0);
                    let active = Page::for_navigation(page);
                    for &(control, item, owner) in panel.state.controls.borrow().iter() {
                        let visible =
                            owner.is_none() || (owner == active && panel.state.has_item(item));
                        assert_eq!(
                            IsWindowVisible(control) != 0,
                            visible,
                            "control {}",
                            item.id
                        );
                    }
                }
            }

            let dc = CreateCompatibleDC(null_mut());
            assert!(!dc.is_null());
            let info = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER {
                    biSize: size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: 4,
                    biHeight: -4,
                    biPlanes: 1,
                    biBitCount: 32,
                    biCompression: BI_RGB,
                    ..Default::default()
                },
                ..Default::default()
            };
            let mut bits = null_mut();
            let bitmap = CreateDIBSection(dc, &info, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
            assert!(!bitmap.is_null());
            let previous = SelectObject(dc, bitmap);
            // Exercise the erasure of both a label and an owner-drawn button
            // using the same native messages that can expose a light background.
            let mut colors = [0; 2];
            for (color, id) in colors.iter_mut().zip([METRIC_LABEL, METRIC_BASE]) {
                let child = GetDlgItem(window, id as i32);
                SetPixelV(dc, 1, 1, rgb(255, 255, 255));
                SendMessageW(child, WM_ERASEBKGND, dc as usize, 0);
                *color = GetPixel(dc, 1, 1);
            }
            SelectObject(dc, previous);
            DeleteObject(bitmap);
            DeleteDC(dc);
            assert_eq!(colors, [CARD, CARD]);
        }
    }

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

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct PanelLayout {
    dpi: u32,
    sidebar: i32,
    height: i32,
    content_left: i32,
    content_width: i32,
    content_height: i32,
}

struct PercentageRow {
    container: RECT,
    field: RECT,
    label: RECT,
    input: RECT,
}

impl PanelLayout {
    fn fit(width: i32, height: i32, window_dpi: u32) -> Self {
        // A constrained work area (such as a laptop at high scaling) still fits
        // the full panel. Otherwise the layout uses the display's actual DPI.
        let dpi = (window_dpi as i32)
            .min(width * 96 / WIDTH)
            .min(height * 96 / HEIGHT)
            .max(1);
        let width = width * 96 / dpi;
        let height = height * 96 / dpi;
        let growth = width.saturating_sub(WIDTH).max(0);
        let sidebar = SIDEBAR_WIDTH + (growth / 6).min(60);
        let gutter = 23 + (growth / 24).min(24);
        let content_width = (width - sidebar - 2 * gutter).clamp(CONTENT_WIDTH, MAX_CONTENT_WIDTH);
        Self {
            dpi: dpi as u32,
            sidebar,
            height,
            content_left: sidebar + (width - sidebar - content_width) / 2,
            content_width,
            content_height: height.min(MAX_CONTENT_HEIGHT),
        }
    }

    fn content(self, (x, y, width, height): (i32, i32, i32, i32)) -> (i32, i32, i32, i32) {
        let scale_x = |value: i32| {
            self.content_left + (value - CONTENT_LEFT) * self.content_width / CONTENT_WIDTH
        };
        let scale_y = |value: i32| value * self.content_height / HEIGHT;
        let left = scale_x(x);
        let top = scale_y(y);
        (
            left,
            top,
            scale_x(x + width) - left,
            scale_y(y + height) - top,
        )
    }

    fn item(self, item: Item, page: Option<Page>) -> RECT {
        if page.is_none() {
            let (x, y, width, height) = item.bounds;
            let footer = if y >= 340 { self.height - HEIGHT } else { 0 };
            return pixels(
                (x, y + footer, width + self.sidebar - SIDEBAR_WIDTH, height),
                self.dpi,
            );
        }

        if let Some(y) = item.percentage_row() {
            let row = self.percentage_row(y);
            return if item.is_edit() { row.input } else { row.label };
        }

        let (mut x, y, mut width, height) = self.content(item.bounds);
        if item.metric_row().is_some() {
            let (left, _, body_width, _) = self.content((METRIC_LEFT, 0, METRIC_CONTENT_WIDTH, 0));
            let extra = self.content_width - CONTENT_WIDTH;
            let button = METRIC_BUTTON_WIDTH + (extra / 8).min(50);
            let gap = METRIC_BUTTON_GAP + (extra / 90).min(6);
            let start = left + body_width - 3 * button - 2 * gap;
            if let Some(index) = item.id.checked_sub(METRIC_BASE) {
                x = start + (index % 3) as i32 * (button + gap);
                width = button;
            } else {
                x = left;
                width = start - left - METRIC_LABEL_GAP;
            }
        } else if item.is_button() {
            let right = x + width;
            width = width.min(item.bounds.2 + 80);
            if item.id == QUIT {
                x = right - width;
            }
        }
        pixels((x, y, width, height), self.dpi)
    }

    fn content_pixels(self, bounds: (i32, i32, i32, i32)) -> RECT {
        pixels(self.content(bounds), self.dpi)
    }

    fn percentage_row(self, y: i32) -> PercentageRow {
        let (x, y, width, height) = self.content((ACTION_LEFT, y, ACTION_WIDTH, COMPACT_HEIGHT));
        let s = |value| scale(value, self.dpi);
        let container = pixels((x, y, width.min(ACTION_WIDTH + 80), height), self.dpi);
        let right = container.right - s(6);
        let field_height = s(23);
        let center = (container.top + container.bottom) / 2;
        let top = center - field_height / 2;
        let field = RECT {
            left: right - s(58),
            top,
            right,
            bottom: top + field_height,
        };
        let input_height = s(19);
        let input_top = center - input_height / 2;
        PercentageRow {
            container,
            field,
            label: RECT {
                left: container.left + s(BUTTON_PADDING),
                right: field.left - s(4),
                top: container.top + s(4),
                bottom: container.bottom - s(4),
            },
            input: RECT {
                left: field.left + s(4),
                right: field.right - s(20),
                top: input_top,
                bottom: input_top + input_height,
            },
        }
    }
}

const SWITCH_TIMER: usize = 2;
const SWITCH_DURATION: Duration = Duration::from_millis(160);

#[derive(Clone, Copy)]
struct SwitchMotion {
    enabled: bool,
    from: f32,
    started: Instant,
}

impl SwitchMotion {
    fn target(self) -> f32 {
        f32::from(u8::from(self.enabled))
    }

    fn position(self, now: Instant) -> f32 {
        let t = (now.saturating_duration_since(self.started).as_secs_f32()
            / SWITCH_DURATION.as_secs_f32())
        .min(1.0);
        self.from + (self.target() - self.from) * (1.0 - (1.0 - t).powi(3))
    }
}

fn switch_label(id: usize) -> Option<&'static str> {
    match id {
        TOGGLE => Some("Mostrar overlay"),
        STARTUP => Some("Iniciar no Windows"),
        AUTO_CAPTURE => Some("Captura automática"),
        START_MINIMIZED => Some("Abrir recolhido"),
        GRAPH_METRICS => Some("Gráficos"),
        LOW => Some("1% low"),
        _ => None,
    }
}

fn switch_track_color(accent: COLORREF, position: f32) -> COLORREF {
    let enabled = mix(SIDEBAR, accent, 43);
    mix(rgb(65, 77, 92), enabled, (position * 100.0).round() as u32)
}

struct State {
    taskbar_created: u32,
    icon: HICON,
    logo: Cell<HICON>,
    layout: Cell<PanelLayout>,
    maximized_before_tray: Cell<bool>,
    hovered: Cell<HWND>,
    _graphics: Option<GdiPlus>,
    tray: Cell<bool>,
    startup_managed: Cell<bool>,
    appearance: Cell<Appearance>,
    corner: Cell<usize>,
    per_game: Cell<bool>,
    gpu_choices: RefCell<Vec<(String, String)>>,
    gpu_id: RefCell<String>,
    cooler_choices: RefCell<Vec<FanSensor>>,
    cooler_id: RefCell<String>,
    cooler_enabled: Cell<bool>,
    cooler_selection: RefCell<Option<String>>,
    monitor_id: RefCell<String>,
    page: Cell<Page>,
    metric_page: Cell<usize>,
    prepare: Cell<bool>,
    update_available: Cell<bool>,
    benchmark_minutes: Cell<u64>,
    popup: RefCell<Option<Popup>>,
    background: HBRUSH,
    card: HBRUSH,
    sidebar: HBRUSH,
    button: HBRUSH,
    controls: RefCell<Vec<(HWND, Item, Option<Page>)>>,
    switches: RefCell<BTreeMap<usize, SwitchMotion>>,
    fonts: RefCell<[HFONT; PANEL_FONTS.len()]>,
}

impl State {
    fn set_switch(&self, window: HWND, id: usize, enabled: bool) {
        let now = Instant::now();
        let control = unsafe { GetDlgItem(window, id as i32) };
        let target = f32::from(u8::from(enabled));
        let animate = unsafe { IsWindowVisible(control) != 0 };
        let mut switches = self.switches.borrow_mut();
        let previous = switches.get(&id).copied();
        if previous.is_some_and(|motion| motion.enabled == enabled) {
            return;
        }
        let from = if animate {
            previous.map_or(target, |motion| motion.position(now))
        } else {
            target
        };
        switches.insert(
            id,
            SwitchMotion {
                enabled,
                from,
                started: now,
            },
        );
        drop(switches);
        unsafe {
            InvalidateRect(control, null(), 0);
            if from != target {
                SetTimer(window, SWITCH_TIMER, 16, None);
            }
        }
    }

    fn tick_switches(&self, window: HWND) {
        let now = Instant::now();
        let mut animating = false;
        for (&id, motion) in self.switches.borrow_mut().iter_mut() {
            if motion.from == motion.target() {
                continue;
            }
            if now.saturating_duration_since(motion.started) >= SWITCH_DURATION {
                motion.from = motion.target();
            } else {
                animating = true;
            }
            unsafe { InvalidateRect(GetDlgItem(window, id as i32), null(), 0) };
        }
        if !animating {
            unsafe { KillTimer(window, SWITCH_TIMER) };
        }
    }

    fn has_item(&self, item: Item) -> bool {
        (item.id != PREPARE || self.prepare.get())
            && (!matches!(item.id, UPDATE_NOTICE | UPDATE_OVERVIEW) || self.update_available.get())
            && item
                .metric_row()
                .is_none_or(|row| self.metric_page.get() * METRICS_PER_PAGE + row < METRICS.len())
    }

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

    fn layout_window(&self, window: HWND) {
        let mut client = RECT::default();
        if unsafe { GetClientRect(window, &mut client) } == 0
            || client.right == 0
            || client.bottom == 0
        {
            return;
        }
        let layout = PanelLayout::fit(client.right, client.bottom, window_dpi(window));
        let previous_layout = self.layout.replace(layout);
        let update_fonts = previous_layout.dpi != layout.dpi || self.fonts.borrow()[0].is_null();
        let previous_fonts = update_fonts.then(|| self.update_fonts(layout.dpi));
        let controls = self.controls.borrow();
        let place = |control, item, page| {
            let rect = layout.item(item, page);
            unsafe {
                SetWindowPos(
                    control,
                    null_mut(),
                    rect.left,
                    rect.top,
                    rect.right - rect.left,
                    rect.bottom - rect.top,
                    SWP_NOZORDER | SWP_NOACTIVATE,
                );
            }
        };
        unsafe {
            let mut batch = BeginDeferWindowPos(controls.len() as i32);
            for &(control, item, owner) in controls.iter() {
                if batch.is_null() {
                    break;
                }
                let rect = layout.item(item, owner);
                batch = DeferWindowPos(
                    batch,
                    control,
                    null_mut(),
                    rect.left,
                    rect.top,
                    rect.right - rect.left,
                    rect.bottom - rect.top,
                    SWP_NOZORDER | SWP_NOACTIVATE,
                );
            }
            if batch.is_null() || EndDeferWindowPos(batch) == 0 {
                for &(control, item, owner) in controls.iter() {
                    place(control, item, owner);
                }
            }
        }
        if let Some(previous) = previous_fonts {
            let fonts = *self.fonts.borrow();
            for &(control, item, _) in controls.iter() {
                unsafe { SendMessageW(control, WM_SETFONT, fonts[item.font] as usize, 1) };
            }
            for font in previous.into_iter().filter(|font| !font.is_null()) {
                unsafe { DeleteObject(font) };
            }
        }
        unsafe { RedrawWindow(window, null(), null_mut(), RDW_INVALIDATE | RDW_ALLCHILDREN) };
    }

    fn update_fonts(&self, dpi: u32) -> [HFONT; PANEL_FONTS.len()] {
        let fonts = PANEL_FONTS.map(|(size, weight)| panel_font(dpi, size, weight));
        let logo = unsafe {
            LoadImageW(
                GetModuleHandleW(null()),
                1usize as *const u16,
                IMAGE_ICON,
                scale(LOGO_SIZE, dpi),
                scale(LOGO_SIZE, dpi),
                LR_DEFAULTCOLOR,
            ) as HICON
        };
        let previous_logo = self.logo.replace(logo);
        if !previous_logo.is_null() {
            unsafe { DestroyIcon(previous_logo) };
        }
        self.fonts.replace(fonts)
    }

    fn show_page(&self, window: HWND, page: Page) {
        let previous = self.page.replace(page);
        if previous == page {
            return;
        }

        let controls = self.controls.borrow();
        let affected = controls.iter().filter_map(|&(control, item, owner)| {
            let owner = owner.filter(|&owner| owner == previous || owner == page)?;
            let show = owner == page && self.has_item(item);
            if show == (unsafe { GetWindowLongW(control, GWL_STYLE) } as u32 & WS_VISIBLE != 0) {
                return None;
            }
            let flags = SWP_NOMOVE
                | SWP_NOSIZE
                | SWP_NOZORDER
                | SWP_NOACTIVATE
                | SWP_NOREDRAW
                | if show { SWP_SHOWWINDOW } else { SWP_HIDEWINDOW };
            Some((control, flags))
        });
        unsafe {
            let mut batch = BeginDeferWindowPos(controls.len() as i32);
            for (control, flags) in affected.clone() {
                if batch.is_null() {
                    break;
                }
                batch = DeferWindowPos(batch, control, null_mut(), 0, 0, 0, 0, flags);
            }
            if batch.is_null() || EndDeferWindowPos(batch) == 0 {
                for (control, flags) in affected {
                    SetWindowPos(control, null_mut(), 0, 0, 0, 0, flags);
                }
            }
        }
        drop(controls);
        redraw_panel(window);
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
            Some(item) if item.is_edit() => self.sidebar,
            Some(item) if item.percentage_row().is_some() => self.button,
            Some(item) if item.in_sidebar() => self.sidebar,
            Some(item)
                if self
                    .page
                    .get()
                    .cards()
                    .iter()
                    .any(|&bounds| contains(bounds, item.bounds)) =>
            {
                self.card
            }
            _ => self.background,
        }
    }
}

impl Drop for State {
    fn drop(&mut self) {
        unsafe {
            let logo = self.logo.get();
            if !logo.is_null() {
                DestroyIcon(logo);
            }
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
            if !self.button.is_null() {
                DeleteObject(self.button);
            }
        }
    }
}

fn contains(outer: (i32, i32, i32, i32), inner: (i32, i32, i32, i32)) -> bool {
    let (left, top, width, height) = outer;
    let (x, y, item_width, item_height) = inner;
    x >= left && y >= top && x + item_width <= left + width && y + item_height <= top + height
}

fn pixels((x, y, width, height): (i32, i32, i32, i32), dpi: u32) -> RECT {
    RECT {
        left: scale(x, dpi),
        top: scale(y, dpi),
        right: scale(x + width, dpi),
        bottom: scale(y + height, dpi),
    }
}

fn scale(value: i32, dpi: u32) -> i32 {
    (value * dpi as i32 + 48) / 96
}

fn redraw_panel(window: HWND) {
    // With WS_EX_COMPOSITED, complete the dark paint before returning to the
    // message loop so changed labels do not wait for a subsequent page switch.
    unsafe {
        RedrawWindow(
            window,
            null(),
            null_mut(),
            RDW_INVALIDATE | RDW_NOERASE | RDW_ALLCHILDREN | RDW_UPDATENOW,
        );
    }
}

fn window_dpi(window: HWND) -> u32 {
    unsafe { GetDpiForWindow(window).max(96) }
}

fn panel_font(dpi: u32, size: i32, weight: i32) -> HFONT {
    unsafe {
        CreateFontW(
            -scale(size, dpi),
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
    }
}

fn outer_size(width: i32, height: i32, dpi: u32) -> (i32, i32) {
    let mut bounds = pixels((0, 0, width, height), dpi);
    unsafe { AdjustWindowRectExForDpi(&mut bounds, STYLE, 0, 0, dpi) };
    (bounds.right - bounds.left, bounds.bottom - bounds.top)
}

fn work_area(window: HWND) -> Option<RECT> {
    let mut info = MONITORINFO {
        cbSize: size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    let monitor = unsafe { MonitorFromWindow(window, MONITOR_DEFAULTTONEAREST) };
    (unsafe { GetMonitorInfoW(monitor, &mut info) } != 0).then_some(info.rcWork)
}

fn maximize(window: HWND) {
    unsafe {
        ShowWindow(window, SW_SHOWMAXIMIZED);
        // Launchers can override the first ShowWindow call via STARTUPINFO.
        if IsZoomed(window) == 0 {
            ShowWindow(window, SW_SHOWMAXIMIZED);
        }
    }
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
                logo: Cell::new(null_mut()),
                layout: Cell::new(PanelLayout::fit(WIDTH, HEIGHT, 96)),
                maximized_before_tray: Cell::new(true),
                hovered: Cell::new(null_mut()),
                _graphics: GdiPlus::start(),
                tray: Cell::new(false),
                startup_managed: Cell::new(false),
                appearance: Cell::new(appearance),
                corner: Cell::new(appearance.corner),
                per_game: Cell::new(false),
                gpu_choices: RefCell::new(Vec::new()),
                gpu_id: RefCell::new(String::new()),
                cooler_choices: RefCell::new(Vec::new()),
                cooler_id: RefCell::new(String::new()),
                cooler_enabled: Cell::new(false),
                cooler_selection: RefCell::new(None),
                monitor_id: RefCell::new(monitor_id),
                page: Cell::new(Page::Overview),
                metric_page: Cell::new(0),
                prepare: Cell::new(false),
                update_available: Cell::new(false),
                benchmark_minutes: Cell::new(15),
                popup: RefCell::new(None),
                background: CreateSolidBrush(BACK),
                card: CreateSolidBrush(CARD),
                sidebar: CreateSolidBrush(SIDEBAR),
                button: CreateSolidBrush(BUTTON),
                controls: RefCell::new(Vec::new()),
                switches: RefCell::new(BTreeMap::new()),
                fonts: RefCell::new([null_mut(); PANEL_FONTS.len()]),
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
                WS_EX_COMPOSITED,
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
                let label = !item.is_button() && !item.is_edit();
                let visible =
                    panel.state.has_item(item) && owner.is_none_or(|page| page == Page::Overview);
                let label_style = if item.percentage_row().is_some() {
                    SS_CENTERIMAGE | SS_NOPREFIX | SS_ENDELLIPSIS
                } else if matches!(
                    item.id,
                    DETAIL | SHORTCUT_HINT | BENCHMARK_DETAIL | BENCHMARK_SUMMARY
                ) {
                    SS_NOPREFIX
                } else {
                    SS_NOPREFIX | SS_ENDELLIPSIS
                };
                let style = WS_CHILD
                    | if visible { WS_VISIBLE } else { 0 }
                    | if item.is_edit() {
                        WS_TABSTOP | (ES_NUMBER | ES_CENTER | ES_AUTOHSCROLL) as u32
                    } else if label {
                        label_style
                    } else {
                        WS_TABSTOP | BS_OWNERDRAW as u32
                    };
                let control = CreateWindowExW(
                    0,
                    wide(if item.is_edit() {
                        "EDIT"
                    } else if label {
                        "STATIC"
                    } else {
                        "BUTTON"
                    })
                    .as_ptr(),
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
                if item.is_edit() {
                    SendMessageW(control, EM_SETLIMITTEXT, 3, 0);
                }
                SetWindowSubclass(
                    control,
                    Some(control_proc),
                    0,
                    (&*panel.state as *const State) as usize,
                );
                panel
                    .state
                    .controls
                    .borrow_mut()
                    .push((control, item, owner));
                let font = panel.state.fonts.borrow()[item.font];
                if !font.is_null() {
                    SendMessageW(control, WM_SETFONT, font as usize, 1);
                }
            }
            let dpi = window_dpi(window);
            let (mut width, mut height) = outer_size(960, 580, dpi);
            let mut left = 0;
            let mut top = 0;
            let mut flags = SWP_NOZORDER | SWP_NOACTIVATE;
            if let Some(area) = work_area(window) {
                width = width.min(area.right - area.left);
                height = height.min(area.bottom - area.top);
                left = area.left + (area.right - area.left - width) / 2;
                top = area.top + (area.bottom - area.top - height) / 2;
            } else {
                flags |= SWP_NOMOVE;
            }
            SetWindowPos(window, null_mut(), left, top, width, height, flags);
            panel.state.layout_window(window);
            panel.set_appearance(appearance);
            panel.set_profile(false, false);
            panel.set_benchmark_limit(15);
            panel.refresh_startup();
            let in_tray = panel.state.add_to_tray(window);
            if !start_hidden || !in_tray {
                maximize(window);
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
            self.state.set_switch(self.window, TOGGLE, enabled);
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
        self.update_text_if_changed(PICK_POSITION, CORNERS[self.state.corner.get()]);
    }

    pub fn shortcuts_visible(&self) -> bool {
        self.state.page.get() == Page::Shortcuts
    }

    pub fn refresh_startup(&self) {
        let managed = startup::managed();
        self.state.startup_managed.set(managed);
        let enabled = managed || startup::enabled();
        self.state.set_switch(self.window, STARTUP, enabled);
        self.update_text(
            STARTUP,
            if managed {
                "Iniciar no Windows · tarefa"
            } else if enabled {
                "Iniciar no Windows · sim"
            } else {
                "Iniciar no Windows · não"
            },
        );
    }

    pub fn set_auto_capture(&self, enabled: bool) {
        self.state.set_switch(self.window, AUTO_CAPTURE, enabled);
        self.update_text(
            AUTO_CAPTURE,
            if enabled {
                "Captura automática · sim"
            } else {
                "Captura automática · não"
            },
        );
    }

    pub fn set_start_minimized(&self, enabled: bool) {
        self.state.set_switch(self.window, START_MINIMIZED, enabled);
        self.update_text_if_changed(
            START_MINIMIZED,
            if enabled {
                "Abrir recolhido · sim"
            } else {
                "Abrir recolhido · não"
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

    pub fn set_benchmark_limit(&self, minutes: u64) {
        self.state.benchmark_minutes.set(minutes);
        self.update_text(BENCHMARK_LIMIT_MENU, &format!("Limite · {minutes} min"));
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

    pub fn notify_benchmark_limit(&self, reason: &str) {
        if !self.state.tray.get() {
            return;
        }
        let mut data = self.state.tray_data(self.window);
        data.uFlags = NIF_INFO;
        data.dwInfoFlags = NIIF_INFO | NIIF_NOSOUND;
        for (unit, value) in data
            .szInfoTitle
            .iter_mut()
            .zip("Benchmark do Pulso".encode_utf16())
        {
            *unit = value;
        }
        for (unit, value) in data.szInfo.iter_mut().take(255).zip(reason.encode_utf16()) {
            *unit = value;
        }
        unsafe { Shell_NotifyIconW(NIM_MODIFY, &data) };
    }

    pub fn benchmark_summary(&self, text: &str) {
        self.update_text(BENCHMARK_SUMMARY, text);
    }

    pub fn framegen_comparison(&self, native: &str, framegen: &str, variation: &str) {
        self.update_text(NATIVE_RUN, native);
        self.update_text(FRAMEGEN_RUN, framegen);
        self.update_text(FPS_VARIATION, variation);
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
            None if self.state.monitor_id.borrow().is_empty() => "Monitor · jogo em foco".into(),
            None => "Monitor · tela ausente".into(),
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
            "game" => "GPU · pelo jogo",
            "manual" => "GPU · seleção manual",
            "activity" if !selected.is_empty() => "GPU · manual ausente",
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

    pub fn set_coolers(&self, devices: &[FanSensor], selected: &str, enabled: bool) {
        self.state.cooler_enabled.set(enabled);
        let mut choices = self.state.cooler_choices.borrow_mut();
        if choices.as_slice() != devices {
            choices.clear();
            choices.extend_from_slice(devices);
        }
        let mut previous = self.state.cooler_id.borrow_mut();
        if previous.as_str() != selected {
            selected.clone_into(&mut previous);
        }
        let label = if selected.is_empty() {
            "Cooler · automático"
        } else if enabled && !devices.is_empty() && !devices.iter().any(|fan| fan.id == selected) {
            "Cooler · sensor ausente"
        } else {
            "Cooler · manual"
        };
        self.update_text_if_changed(COOLER_MENU, label);
    }

    pub fn cooler_choice(&self, id: usize) -> Option<String> {
        (id == COOLER_MENU)
            .then(|| self.state.cooler_selection.borrow_mut().take())
            .flatten()
    }

    pub fn set_appearance(&self, appearance: Appearance) {
        self.state.appearance.set(appearance);
        self.state
            .set_switch(self.window, GRAPH_METRICS, appearance.show_graphs);
        self.state.set_switch(self.window, LOW, appearance.show_low);
        self.update_text_if_changed(
            GRAPH_METRICS,
            if appearance.show_graphs {
                "Gráficos · sim"
            } else {
                "Gráficos · não"
            },
        );
        self.update_text_if_changed(PICK_LAYOUT, LAYOUTS[appearance.layout]);
        for (id, field, value) in [
            (PICK_THEME, "Tema", THEMES[appearance.theme].name),
            (PICK_COLOR, "Cor", COLORS[appearance.color].0),
            (PICK_FONT, "Fonte", FONTS[appearance.font]),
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
            self.update_text_if_changed(id, &format!("{field} · {value}"));
        }
        self.update_text_if_changed(SIZE_INPUT, &appearance.size.to_string());
        self.update_text_if_changed(OPACITY_INPUT, &appearance.opacity.to_string());
        self.update_position();
        self.refresh_metrics();
        redraw_panel(self.window);
    }

    pub fn change_metric_page(&self, forward: bool) {
        let current = self.state.metric_page.get();
        let page = if forward {
            (current + 1).min(METRIC_PAGES - 1)
        } else {
            current.saturating_sub(1)
        };
        if page != current {
            self.state.metric_page.set(page);
            self.state
                .switches
                .borrow_mut()
                .retain(|id, _| *id < METRIC_BASE);
            self.refresh_metrics();
            redraw_panel(self.window);
        }
    }

    fn refresh_metrics(&self) {
        let metrics = self.state.appearance.get().metrics;
        let page = self.state.metric_page.get();
        let offset = page * METRICS_PER_PAGE;
        self.update_text_if_changed(
            METRIC_PAGE_LABEL,
            &format!("{} de {METRIC_PAGES}", page + 1),
        );
        self.enable_if_changed(METRIC_PREVIOUS, page > 0);
        self.enable_if_changed(METRIC_NEXT, page + 1 < METRIC_PAGES);
        for (row, &field) in metrics.order[offset..]
            .iter()
            .take(METRICS_PER_PAGE)
            .enumerate()
        {
            let index = offset + row;
            let base = METRIC_BASE + row * 3;
            let visible = metrics.shows(field);
            self.state.set_switch(self.window, base, visible);
            self.update_text_if_changed(METRIC_LABEL + row, field.label());
            self.update_text_if_changed(base, if visible { "Ocultar" } else { "Mostrar" });
            self.enable_if_changed(base, !visible || metrics.count() > 1);
            self.enable_if_changed(base + 1, index > 0);
            self.enable_if_changed(base + 2, index + 1 < METRICS.len());
        }
        if self.state.page.get() == Page::Metrics {
            for &(control, item, _) in self.state.controls.borrow().iter() {
                if item.metric_row().is_none() {
                    continue;
                }
                let show = self.state.has_item(item);
                unsafe {
                    if (GetWindowLongW(control, GWL_STYLE) as u32 & WS_VISIBLE != 0) != show {
                        SetWindowPos(
                            control,
                            null_mut(),
                            0,
                            0,
                            0,
                            0,
                            SWP_NOMOVE
                                | SWP_NOSIZE
                                | SWP_NOACTIVATE
                                | SWP_NOZORDER
                                | SWP_NOREDRAW
                                | if show { SWP_SHOWWINDOW } else { SWP_HIDEWINDOW },
                        );
                    }
                }
            }
        }
    }

    fn enable_if_changed(&self, id: usize, enabled: bool) {
        unsafe {
            let button = GetDlgItem(self.window, id as i32);
            if (IsWindowEnabled(button) != 0) != enabled {
                EnableWindow(button, i32::from(enabled));
            }
        }
    }

    pub fn set_update(&self, version: Option<&str>, updating: bool) {
        let available = version.is_some();
        let changed = self.state.update_available.replace(available) != available;
        let notice = version.map_or_else(String::new, |version| {
            format!("Versão {version} disponível")
        });
        self.update_text_if_changed(UPDATE_NOTICE, &notice);
        self.update_text_if_changed(UPDATE_SYSTEM_NOTICE, &notice);
        let label = if updating {
            "Buscando…"
        } else if available {
            "Atualizar Pulso"
        } else {
            "Buscar atualizações"
        };
        for button in [UPDATE, UPDATE_OVERVIEW] {
            self.update_text_if_changed(button, label);
            self.enable_if_changed(button, !updating);
        }
        if changed && self.state.page.get() == Page::Overview {
            for id in [UPDATE_NOTICE, UPDATE_OVERVIEW] {
                unsafe {
                    SetWindowPos(
                        GetDlgItem(self.window, id as i32),
                        null_mut(),
                        0,
                        0,
                        0,
                        0,
                        SWP_NOMOVE
                            | SWP_NOSIZE
                            | SWP_NOACTIVATE
                            | SWP_NOZORDER
                            | SWP_NOREDRAW
                            | if available {
                                SWP_SHOWWINDOW
                            } else {
                                SWP_HIDEWINDOW
                            },
                    );
                }
            }
        }
        redraw_panel(self.window);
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
                } else if id == COMPARE_FRAMEGEN {
                    state.show_page(window, Page::FrameGen);
                } else if id == BACK_TO_BENCHMARK {
                    state.show_page(window, Page::Benchmark);
                } else if let Some(page) = Page::for_navigation(id) {
                    state.show_page(window, page);
                } else if (PICK_LAYOUT..=PICK_FONT).contains(&id) {
                    appearance_menu(window, state, id);
                } else if id == UPDATE_OVERVIEW {
                    PostMessageW(window, ACTION, UPDATE, 0);
                } else if id == GPU_MENU {
                    gpu_menu(window, state);
                } else if id == COOLER_MENU {
                    cooler_menu(window, state);
                } else if id == CHOOSE_WINDOW {
                    window_menu(window, state);
                } else if id == BENCHMARK_LIMIT_MENU {
                    benchmark_limit_menu(window, state);
                } else if id == MONITOR_MENU {
                    monitor_menu(window, state);
                } else if (METRIC_BASE..METRIC_BASE + METRICS_PER_PAGE * 3).contains(&id) {
                    let action = id + state.metric_page.get() * METRICS_PER_PAGE * 3;
                    if action < METRIC_BASE + METRICS.len() * 3 {
                        PostMessageW(window, ACTION, action, 0);
                    }
                } else if (GROUP_PALETTE_BASE..GROUP_PALETTE_BASE + GROUP_PALETTES.len())
                    .contains(&id)
                    || shortcut_action(id).is_some()
                    || matches!(
                        id,
                        TOGGLE
                            | QUIT
                            | PREPARE
                            | CPU_HELP
                            | UPDATE
                            | RESET_SHORTCUTS
                            | STARTUP
                            | AUTO_CAPTURE
                            | START_MINIMIZED
                            | LOW
                            | RESTORE_PROFILE
                            | BENCHMARK
                            | OPEN_BENCHMARKS
                            | PICK_NATIVE_RUN
                            | PICK_FRAMEGEN_RUN
                            | METRIC_PREVIOUS
                            | METRIC_NEXT
                            | GRAPH_METRICS
                            | THERMAL_LIMITS
                            | IGNORED_APPS
                    )
                {
                    PostMessageW(window, ACTION, id, 0);
                }
                0
            }
            TRAY_EVENT => {
                match l as u32 {
                    WM_LBUTTONUP => restore(window, state),
                    WM_RBUTTONUP => tray_menu(window, state),
                    _ => {}
                }
                0
            }
            // WM_PAINT fills the full client area, including the sidebar and cards.
            WM_ERASEBKGND => 1,
            WM_PAINT => {
                let mut paint: PAINTSTRUCT = zeroed();
                let dc = BeginPaint(window, &mut paint);
                let layout = state.layout.get();
                let dpi = layout.dpi;
                let s = |value| scale(value, dpi);
                let mut client = RECT::default();
                GetClientRect(window, &mut client);
                FillRect(dc, &client, state.background);
                let edge = s(layout.sidebar);
                let sidebar = RECT {
                    right: edge,
                    ..client
                };
                FillRect(dc, &sidebar, state.sidebar);
                let separator = RECT {
                    left: edge - s(1),
                    right: edge,
                    ..client
                };
                SetDCBrushColor(dc, rgb(30, 39, 50));
                FillRect(dc, &separator, GetStockObject(DC_BRUSH));
                let page = state.page.get();
                let shapes = Paint::new(dc);
                for &bounds in page.cards() {
                    shapes.rounded(
                        layout.content_pixels(bounds),
                        s(CARD_RADIUS),
                        CARD,
                        Some((BORDER, s(1))),
                    );
                }
                drop(shapes);
                if page == Page::Appearance {
                    draw_percentage_rows(window, dc, state, layout);
                }
                draw_brand(dc, state, dpi);
                EndPaint(window, &paint);
                0
            }
            WM_CTLCOLORSTATIC | WM_CTLCOLORBTN | WM_CTLCOLOREDIT => {
                let dc = w as HDC;
                let item = state.item_for(l as HWND);
                let ink = match item.map(|item| item.font) {
                    Some(0 | 2 | 4 | 5) => WHITE,
                    Some(3) => state.appearance.get().accent(),
                    _ => PANEL_TEXT,
                };
                SetTextColor(dc, ink);
                let background = state.background_for(item);
                let color = if background == state.sidebar {
                    SIDEBAR
                } else if background == state.card {
                    CARD
                } else if background == state.button {
                    BUTTON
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
                    draw_button(item, state);
                }
                1
            }
            WM_GETMINMAXINFO => {
                let result = DefWindowProcW(window, msg, w, l);
                if let Some(info) = (l as *mut MINMAXINFO).as_mut() {
                    let (width, height) = outer_size(WIDTH, HEIGHT, window_dpi(window));
                    let (width, height) = work_area(window).map_or((width, height), |area| {
                        (
                            width.min(area.right - area.left),
                            height.min(area.bottom - area.top),
                        )
                    });
                    info.ptMinTrackSize = POINT {
                        x: width,
                        y: height,
                    };
                }
                result
            }
            WM_TIMER if w == SWITCH_TIMER => {
                state.tick_switches(window);
                0
            }
            WM_SIZE if w != SIZE_MINIMIZED as usize => {
                state.layout_window(window);
                0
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
                    state.layout_window(window);
                }
                0
            }
            _ if msg == state.taskbar_created && msg != 0 => {
                if !state.add_to_tray(window) {
                    restore(window, state);
                }
                0
            }
            _ => DefWindowProcW(window, msg, w, l),
        }
    }
}

fn draw_percentage_rows(window: HWND, dc: HDC, state: &State, layout: PanelLayout) {
    let s = |value| scale(value, layout.dpi);
    let rows = [
        (SIZE_INPUT, layout.percentage_row(SIZE_ROW)),
        (OPACITY_INPUT, layout.percentage_row(OPACITY_ROW)),
    ];
    {
        let shapes = Paint::new(dc);
        for (id, row) in &rows {
            let focused = unsafe { GetFocus() == GetDlgItem(window, *id as i32) };
            let edge = if focused {
                state.appearance.get().accent()
            } else {
                BORDER
            };
            shapes.rounded(
                row.container,
                s(BUTTON_RADIUS),
                BUTTON,
                Some((BORDER, s(1))),
            );
            shapes.rounded(row.field, s(5), SIDEBAR, Some((edge, s(1))));
        }
    }
    unsafe {
        let font = state.fonts.borrow()[4];
        let previous = SelectObject(dc, font);
        SetBkMode(dc, TRANSPARENT as i32);
        SetTextColor(dc, PANEL_TEXT);
        for (_, row) in rows {
            let mut unit = RECT {
                left: row.input.right,
                right: row.field.right - s(4),
                ..row.field
            };
            DrawTextW(
                dc,
                wide("%").as_ptr(),
                1,
                &mut unit,
                DT_CENTER | DT_VCENTER | DT_SINGLELINE,
            );
        }
        if !previous.is_null() {
            SelectObject(dc, previous);
        }
    }
}

pub fn shortcut_action(id: usize) -> Option<usize> {
    (SHORTCUT_BASE..SHORTCUT_BASE + ACTIONS)
        .contains(&id)
        .then(|| id - SHORTCUT_BASE)
}

fn draw_brand(dc: HDC, state: &State, dpi: u32) {
    let row = pixels((23, BRAND_TOP, 112, BRAND_HEIGHT), dpi);
    let logo_size = scale(LOGO_SIZE, dpi);
    let logo_y = row.top + (row.bottom - row.top - logo_size) / 2;
    let logo = state.logo.get();
    unsafe {
        DrawIconEx(
            dc,
            row.left,
            logo_y,
            if logo.is_null() { state.icon } else { logo },
            logo_size,
            logo_size,
            0,
            null_mut(),
            DI_NORMAL,
        );
        let font = state.fonts.borrow()[2];
        let previous = if font.is_null() {
            null_mut()
        } else {
            SelectObject(dc, font)
        };
        let mut name = RECT {
            left: scale(56, dpi),
            ..row
        };
        let title = wide("Pulso");
        let chars = &title[..title.len() - 1];
        let transform = MAT2 {
            eM11: FIXED { fract: 0, value: 1 },
            eM22: FIXED { fract: 0, value: 1 },
            ..zeroed()
        };
        let mut top = i32::MIN;
        let mut bottom = i32::MAX;
        for &character in chars {
            let mut glyph = GLYPHMETRICS::default();
            let result = GetGlyphOutlineW(
                dc,
                u32::from(character),
                GGO_METRICS,
                &mut glyph,
                0,
                null_mut(),
                &transform,
            );
            if result != GDI_ERROR as u32 && glyph.gmBlackBoxY > 0 {
                top = top.max(glyph.gmptGlyphOrigin.y);
                bottom = bottom.min(glyph.gmptGlyphOrigin.y - glyph.gmBlackBoxY as i32);
            }
        }
        SetBkMode(dc, TRANSPARENT as i32);
        SetTextColor(dc, WHITE);
        if top >= bottom {
            // Center the visible letters on the icon instead of centering the font's line box.
            let baseline = (2 * logo_y + logo_size + top + bottom + 1) / 2;
            let align = SetTextAlign(dc, TA_LEFT | TA_BASELINE);
            TextOutW(dc, name.left, baseline, chars.as_ptr(), chars.len() as i32);
            SetTextAlign(dc, align);
        } else {
            DrawTextW(
                dc,
                chars.as_ptr(),
                chars.len() as i32,
                &mut name,
                DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
            );
        }
        if !previous.is_null() {
            SelectObject(dc, previous);
        }
    }
}

pub fn set_percentage(appearance: &mut Appearance, id: usize, value: isize) -> bool {
    let setting = match id {
        SIZE_INPUT if (50..=150).contains(&value) => &mut appearance.size,
        OPACITY_INPUT if (50..=100).contains(&value) => &mut appearance.opacity,
        _ => return false,
    };
    if isize::from(*setting) == value {
        return false;
    }
    *setting = value as u8;
    true
}

fn commit_percentage(window: HWND, id: usize, state: &State) {
    let appearance = state.appearance.get();
    let (previous, max) = if id == SIZE_INPUT {
        (appearance.size, 150)
    } else {
        (appearance.opacity, 100)
    };
    let mut buffer = [0u16; 8];
    let len = unsafe { GetWindowTextW(window, buffer.as_mut_ptr(), buffer.len() as i32) };
    let value = String::from_utf16_lossy(&buffer[..len as usize]).parse::<u16>();
    let value = value.map_or(previous, |value| value.clamp(50, max) as u8);
    unsafe {
        if value != previous {
            PostMessageW(GetParent(window), ACTION, id, isize::from(value));
        }
        if String::from_utf16_lossy(&buffer[..len as usize]) != value.to_string() {
            SetWindowTextW(window, wide(&value.to_string()).as_ptr());
        }
    }
}

unsafe extern "system" fn control_proc(
    window: HWND,
    message: u32,
    w: WPARAM,
    l: LPARAM,
    subclass: usize,
    data: usize,
) -> LRESULT {
    let state = unsafe { &*(data as *const State) };
    unsafe {
        let id = GetDlgCtrlID(window) as usize;
        if matches!(id, SIZE_INPUT | OPACITY_INPUT) {
            match message {
                WM_GETDLGCODE if w == usize::from(VK_RETURN) => {
                    return DefSubclassProc(window, message, w, l) | DLGC_WANTALLKEYS as isize;
                }
                WM_KEYDOWN if w == usize::from(VK_RETURN) => {
                    commit_percentage(window, id, state);
                    return 0;
                }
                WM_CHAR if w == usize::from(VK_RETURN) => return 0,
                WM_SETFOCUS | WM_KILLFOCUS => {
                    let row = state.layout.get().percentage_row(if id == SIZE_INPUT {
                        SIZE_ROW
                    } else {
                        OPACITY_ROW
                    });
                    InvalidateRect(GetParent(window), &row.field, 0);
                    if message == WM_KILLFOCUS {
                        commit_percentage(window, id, state);
                    }
                }
                _ => {}
            }
        }
        match message {
            WM_ERASEBKGND => {
                let mut rect = RECT::default();
                GetClientRect(window, &mut rect);
                FillRect(
                    w as HDC,
                    &rect,
                    state.background_for(state.item_for(window)),
                );
                return 1;
            }
            WM_MOUSEMOVE
                if state.hovered.get() != window
                    && IsWindowEnabled(window) != 0
                    && state.item_for(window).is_some_and(Item::is_button) =>
            {
                let mut track = TRACKMOUSEEVENT {
                    cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
                    dwFlags: TME_LEAVE,
                    hwndTrack: window,
                    dwHoverTime: 0,
                };
                if TrackMouseEvent(&mut track) != 0 {
                    let previous = state.hovered.replace(window);
                    if !previous.is_null() {
                        InvalidateRect(previous, null(), 0);
                    }
                    InvalidateRect(window, null(), 0);
                }
            }
            WM_MOUSELEAVE | WM_ENABLE | WM_SHOWWINDOW | WM_NCDESTROY => {
                if state.hovered.get() == window {
                    state.hovered.set(null_mut());
                    InvalidateRect(window, null(), 0);
                }
                if message == WM_NCDESTROY {
                    RemoveWindowSubclass(window, Some(control_proc), subclass);
                }
            }
            _ => {}
        }
        DefSubclassProc(window, message, w, l)
    }
}

fn draw_button(item: &DRAWITEMSTRUCT, state: &State) {
    let dpi = state.layout.get().dpi;
    let s = |value| scale(value, dpi);
    let rect = item.rcItem;
    let id = item.CtlID as usize;
    let page = state.page.get();
    let nav = Page::for_navigation(id);
    let in_sidebar = nav.is_some() || id == HIDE;
    let palette = id
        .checked_sub(GROUP_PALETTE_BASE)
        .and_then(|index| GROUP_PALETTES.get(index));
    let selected_palette =
        palette.is_some() && id - GROUP_PALETTE_BASE == state.appearance.get().group_palette;
    let motion = state.switches.borrow().get(&id).copied();
    let active = selected_palette
        || nav.is_some_and(|section| {
            section == page || (section == Page::Benchmark && page == Page::FrameGen)
        });
    let primary = matches!(id, CHOOSE_WINDOW | BENCHMARK | UPDATE_OVERVIEW)
        || id == UPDATE && state.update_available.get();
    let quiet = id == QUIT;
    let disabled = item.itemState & ODS_DISABLED != 0;
    let pressed = item.itemState & ODS_SELECTED != 0 && !disabled;
    let focused = item.itemState & (ODS_FOCUS | ODS_NOFOCUSRECT) == ODS_FOCUS && !disabled;
    let hovered = state.hovered.get() == item.hwndItem && !disabled;
    let accent = state.appearance.get().accent();

    let color = if disabled {
        rgb(32, 40, 51)
    } else if primary {
        if pressed {
            mix(accent, BACK, 18)
        } else if hovered {
            mix(accent, WHITE, 17)
        } else {
            accent
        }
    } else if active {
        mix(
            SIDEBAR,
            accent,
            if pressed {
                26
            } else if hovered {
                22
            } else {
                15
            },
        )
    } else if pressed {
        rgb(49, 63, 79)
    } else if hovered {
        rgb(46, 58, 73)
    } else if in_sidebar {
        SIDEBAR
    } else if quiet {
        BACK
    } else {
        BUTTON
    };
    let border = if focused {
        Some((if primary { BACK } else { accent }, s(2)))
    } else if active {
        Some((mix(SIDEBAR, accent, 29), s(1)))
    } else if !in_sidebar && !primary && !disabled {
        Some((if hovered { rgb(70, 87, 102) } else { BORDER }, s(1)))
    } else {
        None
    };
    let ink = if disabled {
        DISABLED_TEXT
    } else if primary {
        BACK
    } else if active {
        accent
    } else if (in_sidebar || quiet) && !hovered && !focused {
        PANEL_TEXT
    } else {
        WHITE
    };

    unsafe {
        FillRect(
            item.hDC,
            &rect,
            state.background_for(state.item_for(item.hwndItem)),
        )
    };
    {
        let shapes = Paint::new(item.hDC);
        shapes.rounded(rect, s(BUTTON_RADIUS), color, border);
        if active && in_sidebar {
            let top = rect.top + (rect.bottom - rect.top - s(16)) / 2;
            shapes.rounded(
                RECT {
                    left: rect.left + s(5),
                    top,
                    right: rect.left + s(8),
                    bottom: top + s(16),
                },
                s(2),
                accent,
                None,
            );
        }
        let y = rect.top + (rect.bottom - rect.top - s(8)) / 2;
        if id == NAV_SYSTEM && state.update_available.get() {
            shapes.rounded(
                RECT {
                    left: rect.right - s(18),
                    top: y,
                    right: rect.right - s(10),
                    bottom: y + s(8),
                },
                s(4),
                rgb(255, 207, 139),
                None,
            );
        }
        if let Some((_, colors)) = palette {
            for (index, color) in colors.iter().copied().enumerate() {
                let right = rect.right - s(33 - index as i32 * 17);
                shapes.rounded(
                    RECT {
                        left: right - s(13),
                        top: y - s(1),
                        right,
                        bottom: y + s(9),
                    },
                    s(5),
                    color,
                    None,
                );
            }
        }
        if let Some(motion) = motion {
            let position = motion.position(Instant::now());
            let width = s(34);
            let height = s(18);
            let left = if switch_label(id).is_some() {
                rect.right - s(9) - width
            } else {
                rect.left + (rect.right - rect.left - width) / 2
            };
            let top = rect.top + (rect.bottom - rect.top - height) / 2;
            let fill = switch_track_color(accent, position);
            let edge = mix(rgb(79, 94, 110), accent, (position * 48.0).round() as u32);
            shapes.rounded(
                RECT {
                    left,
                    top,
                    right: left + width,
                    bottom: top + height,
                },
                height / 2,
                fill,
                Some((edge, s(1))),
            );
            let inset = s(2);
            let diameter = height - 2 * inset;
            let knob = left + inset + ((width - height) as f32 * position).round() as i32;
            shapes.rounded(
                RECT {
                    left: knob,
                    top: top + inset,
                    right: knob + diameter,
                    bottom: top + inset + diameter,
                },
                diameter / 2,
                if disabled { DISABLED_TEXT } else { WHITE },
                None,
            );
            if switch_label(id).is_none() {
                return;
            }
        }
    }

    let mut label = [0u16; 96];
    let opens_menu = (PICK_LAYOUT..=PICK_FONT).contains(&id)
        || matches!(
            id,
            GPU_MENU | COOLER_MENU | MONITOR_MENU | BENCHMARK_LIMIT_MENU
        );
    let left_aligned = in_sidebar || opens_menu || motion.is_some() || palette.is_some();
    unsafe {
        let text_len = if motion.is_some()
            && let Some(text) = switch_label(id)
        {
            let text = wide(if id == STARTUP && state.startup_managed.get() {
                "Agendador do Windows"
            } else {
                text
            });
            label[..text.len()].copy_from_slice(&text);
            text.len() as i32 - 1
        } else {
            GetWindowTextW(item.hwndItem, label.as_mut_ptr(), label.len() as i32)
        };
        let font = SendMessageW(item.hwndItem, WM_GETFONT, 0, 0) as HFONT;
        let previous = if font.is_null() {
            null_mut()
        } else {
            SelectObject(item.hDC, font)
        };
        SetBkMode(item.hDC, TRANSPARENT as i32);
        SetTextColor(item.hDC, ink);
        let mut text_rect = rect;
        text_rect.left += s(if in_sidebar { 17 } else { BUTTON_PADDING });
        text_rect.right -= s(if motion.is_some() || palette.is_some() {
            51
        } else if opens_menu {
            MENU_ARROW_PADDING
        } else {
            BUTTON_PADDING
        });
        if opens_menu {
            let mut arrow = RECT {
                left: rect.right - s(MENU_ARROW_PADDING),
                right: rect.right - s(9),
                ..rect
            };
            let mark = wide("⌄");
            SetTextColor(item.hDC, PANEL_TEXT);
            DrawTextW(
                item.hDC,
                mark.as_ptr(),
                1,
                &mut arrow,
                DT_CENTER | DT_VCENTER | DT_SINGLELINE,
            );
            SetTextColor(item.hDC, ink);
        }
        DrawTextW(
            item.hDC,
            label.as_ptr(),
            text_len,
            &mut text_rect,
            DT_VCENTER
                | DT_SINGLELINE
                | DT_NOPREFIX
                | DT_END_ELLIPSIS
                | if left_aligned { DT_LEFT } else { DT_CENTER },
        );
        if !previous.is_null() {
            SelectObject(item.hDC, previous);
        }
    }
}

pub fn apply_appearance_choice(appearance: &mut Appearance, id: usize) -> bool {
    if id == GRAPH_METRICS {
        appearance.show_graphs = !appearance.show_graphs;
        return true;
    }
    for (base, length, value) in [
        (COLOR_BASE, COLORS.len(), &mut appearance.color),
        (FONT_BASE, FONTS.len(), &mut appearance.font),
        (THEME_BASE, THEMES.len(), &mut appearance.theme),
        (LAYOUT_BASE, LAYOUTS.len(), &mut appearance.layout),
        (
            GROUP_PALETTE_BASE,
            GROUP_PALETTES.len(),
            &mut appearance.group_palette,
        ),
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
        _ => return,
    };
    let Some(mut menu) = Popup::new(window, appearance) else {
        return;
    };
    menu.choices(title, base, choices, selected);
    show_button_menu(window, state, button, menu);
}

fn benchmark_limit_menu(window: HWND, state: &State) {
    let Some(mut menu) = Popup::new(window, state.appearance.get()) else {
        return;
    };
    menu.heading("DURAÇÃO MÁXIMA", 225);
    for (index, minutes) in DURATION_OPTIONS.into_iter().enumerate() {
        menu.option(
            BENCHMARK_LIMIT_BASE + index,
            &format!("{minutes} min"),
            "",
            225,
            minutes == state.benchmark_minutes.get(),
        );
    }
    show_button_menu(window, state, BENCHMARK_LIMIT_MENU, menu);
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

fn cooler_menu(window: HWND, state: &State) {
    let Some(mut menu) = Popup::new(window, state.appearance.get()) else {
        return;
    };
    let width = 392;
    let selected = state.cooler_id.borrow();
    let choices = state.cooler_choices.borrow();
    menu.heading("VENTOINHA DO RADIADOR", width);
    menu.option(
        COOLER_BASE,
        "Automática",
        "Sensor identificado como ventoinha do radiador",
        width,
        selected.is_empty(),
    );
    if !state.cooler_enabled.get() {
        menu.option(
            0,
            "Ative Ventoinha do radiador em Métricas",
            "Abra um jogo para ler os sensores",
            width,
            false,
        );
    } else if choices.is_empty() {
        menu.option(
            0,
            "Nenhuma ventoinha detectada",
            "A lista usa os sensores disponíveis durante a captura",
            width,
            false,
        );
    }
    for (index, fan) in choices.iter().enumerate() {
        let detail = fan
            .rpm
            .map_or_else(|| "Sem leitura".to_owned(), |rpm| format!("{rpm:.0} RPM"));
        menu.option(
            COOLER_BASE + 1 + index,
            &fan.label,
            &detail,
            width,
            *selected == fan.id,
        );
    }
    drop(choices);
    drop(selected);
    let command = track_button_menu(window, state, COOLER_MENU, menu);
    let fan = if command == COOLER_BASE {
        Some(String::new())
    } else {
        command.checked_sub(COOLER_BASE + 1).and_then(|index| {
            state
                .cooler_choices
                .borrow()
                .get(index)
                .map(|fan| fan.id.clone())
        })
    };
    if let Some(fan) = fan {
        state.cooler_selection.replace(Some(fan));
        unsafe { PostMessageW(window, ACTION, COOLER_MENU, 0) };
    }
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
    let available = displays.iter().any(|display| display.matches(&preferred));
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
            display.matches(&preferred),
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
        state
            .maximized_before_tray
            .set(unsafe { IsZoomed(window) } != 0);
        unsafe { ShowWindow(window, SW_HIDE) };
    } else {
        message("Não foi possível recolher o Pulso para a bandeja.");
    }
}

fn restore(window: HWND, state: &State) {
    unsafe {
        if IsWindowVisible(window) == 0 || IsIconic(window) != 0 {
            if state.maximized_before_tray.get() {
                maximize(window);
            } else {
                ShowWindow(window, SW_RESTORE);
            }
        }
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
            OPEN => restore(window, state),
            id @ (TOGGLE | QUIT) => {
                PostMessageW(window, ACTION, id, 0);
            }
            _ => {}
        }
    }
}
