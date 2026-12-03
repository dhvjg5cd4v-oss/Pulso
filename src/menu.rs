use crate::appearance::Appearance;
use crate::overlay::{Canvas, rgb, wide};
use std::mem::size_of;
use std::ptr::null_mut;
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::UI::Controls::{
    DRAWITEMSTRUCT, MEASUREITEMSTRUCT, ODS_DISABLED, ODS_GRAYED, ODS_SELECTED,
};
use windows_sys::Win32::UI::HiDpi::GetDpiForWindow;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

const BACKGROUND: COLORREF = rgb(15, 20, 28);
const HOVER: COLORREF = rgb(35, 48, 62);
const ACTIVE: COLORREF = rgb(26, 40, 46);
const TEXT: COLORREF = rgb(239, 246, 250);
const MUTED: COLORREF = rgb(171, 190, 209);
const LINE: COLORREF = rgb(51, 67, 86);

enum Kind {
    Heading,
    Option,
    Category,
}

struct Row {
    kind: Kind,
    title: Vec<u16>,
    detail: Vec<u16>,
    width: u32,
    selected: bool,
    swatch: Option<COLORREF>,
}

pub struct Popup {
    pub root: HMENU,
    rows: Vec<Row>,
    accent: COLORREF,
    dpi: i32,
    brush: HBRUSH,
    body: HFONT,
    caption: HFONT,
}

impl Popup {
    pub fn new(window: HWND, appearance: Appearance) -> Option<Self> {
        let dpi = unsafe { GetDpiForWindow(window) }.max(96) as i32;
        let mut popup = Self {
            root: null_mut(),
            rows: Vec::new(),
            accent: appearance.accent(),
            dpi,
            brush: unsafe { CreateSolidBrush(BACKGROUND) },
            body: menu_font(appearance.family(), 14, 600, dpi),
            caption: menu_font(appearance.family(), 11, 600, dpi),
        };
        popup.root = popup.create_menu();
        (!popup.root.is_null()).then_some(popup)
    }

    fn create_menu(&self) -> HMENU {
        unsafe {
            let menu = CreatePopupMenu();
            if !menu.is_null() {
                let settings = MENUINFO {
                    cbSize: size_of::<MENUINFO>() as u32,
                    fMask: MIM_BACKGROUND | MIM_STYLE,
                    dwStyle: MNS_NOCHECK,
                    hbrBack: self.brush,
                    ..Default::default()
                };
                SetMenuInfo(menu, &settings);
            }
            menu
        }
    }

    pub fn heading(&mut self, title: &str, width: u32) {
        self.insert(
            self.root,
            0,
            Row {
                kind: Kind::Heading,
                title: wide(title),
                detail: wide(""),
                width,
                selected: false,
                swatch: None,
            },
            null_mut(),
            true,
        );
    }

    pub fn option(&mut self, id: usize, title: &str, detail: &str, width: u32, selected: bool) {
        self.insert(
            self.root,
            id,
            Row {
                kind: Kind::Option,
                title: wide(title),
                detail: wide(detail),
                width,
                selected,
                swatch: None,
            },
            null_mut(),
            id == 0,
        );
    }

    pub fn category(
        &mut self,
        title: &str,
        base: usize,
        choices: impl IntoIterator<Item = (&'static str, Option<COLORREF>)>,
        selected: usize,
    ) {
        let submenu = self.create_menu();
        if submenu.is_null() {
            return;
        }
        let mut detail = "";
        for (index, (label, swatch)) in choices.into_iter().enumerate() {
            if index == selected {
                detail = label;
            }
            self.insert(
                submenu,
                base + index,
                Row {
                    kind: Kind::Option,
                    title: wide(label),
                    detail: wide(""),
                    width: 226,
                    selected: index == selected,
                    swatch,
                },
                null_mut(),
                false,
            );
        }
        let inserted = self.insert(
            self.root,
            0,
            Row {
                kind: Kind::Category,
                title: wide(title),
                detail: wide(detail),
                width: 320,
                selected: false,
                swatch: None,
            },
            submenu,
            false,
        );
        if !inserted {
            unsafe { DestroyMenu(submenu) };
        }
    }

    fn insert(&mut self, menu: HMENU, id: usize, row: Row, submenu: HMENU, disabled: bool) -> bool {
        let index = self.rows.len() + 1;
        let info = MENUITEMINFOW {
            cbSize: size_of::<MENUITEMINFOW>() as u32,
            fMask: MIIM_FTYPE
                | MIIM_DATA
                | MIIM_STRING
                | MIIM_ID
                | MIIM_STATE
                | if submenu.is_null() { 0 } else { MIIM_SUBMENU },
            fType: MFT_OWNERDRAW,
            fState: if disabled {
                MFS_DISABLED
            } else if row.selected {
                MFS_CHECKED
            } else {
                MFS_ENABLED
            },
            wID: id as u32,
            hSubMenu: submenu,
            dwItemData: index,
            dwTypeData: row.title.as_ptr() as *mut u16,
            cch: row.title.len().saturating_sub(1) as u32,
            ..Default::default()
        };
        let pos = unsafe { GetMenuItemCount(menu) };
        if pos < 0 || unsafe { InsertMenuItemW(menu, pos as u32, 1, &info) } == 0 {
            return false;
        }
        self.rows.push(row);
        true
    }

    pub fn measure(&self, item: &mut MEASUREITEMSTRUCT) -> bool {
        let Some(row) = item
            .itemData
            .checked_sub(1)
            .and_then(|index| self.rows.get(index))
        else {
            return false;
        };
        item.itemWidth = units(row.width as i32, self.dpi) as u32;
        let height = match row.kind {
            Kind::Heading => 27,
            Kind::Option if row.detail.len() > 1 => 46,
            _ => 34,
        };
        item.itemHeight = units(height, self.dpi) as u32;
        true
    }

    pub fn draw(&self, item: &DRAWITEMSTRUCT) -> bool {
        let Some(row) = item
            .itemData
            .checked_sub(1)
            .and_then(|index| self.rows.get(index))
        else {
            return false;
        };
        let rect = item.rcItem;
        let s = |value| units(value, self.dpi);
        let width = rect.right - rect.left;
        let height = rect.bottom - rect.top;
        let dc = item.hDC;
        let canvas = Canvas {
            dc,
            dpi: 96,
            fonts: None,
        };
        let hovered = item.itemState & ODS_SELECTED != 0;
        unsafe { FillRect(dc, &rect, self.brush) };
        if hovered || row.selected {
            canvas.round(
                (
                    rect.left + s(4),
                    rect.top + s(2),
                    width - s(8),
                    height - s(4),
                ),
                s(12),
                if hovered { HOVER } else { ACTIVE },
            );
        }

        let mut title = RECT {
            left: rect.left + s(39),
            top: rect.top,
            right: rect.right - s(15),
            bottom: rect.bottom,
        };
        let mut detail = title;
        match row.kind {
            Kind::Heading => {
                title.left = rect.left + s(15);
                text(
                    dc,
                    &row.title,
                    title,
                    self.caption,
                    self.accent,
                    DT_VCENTER | DT_SINGLELINE,
                );
                canvas.round(
                    (rect.left + s(15), rect.bottom - s(2), width - s(30), s(1)),
                    1,
                    LINE,
                );
            }
            Kind::Category => {
                let detail_left = rect.left + width * 54 / 100;
                title.left = rect.left + s(15);
                title.right = detail_left - s(8);
                detail.left = detail_left;
                detail.right = rect.right - s(25);
                text(
                    dc,
                    &row.title,
                    title,
                    self.body,
                    TEXT,
                    DT_VCENTER | DT_SINGLELINE,
                );
                text(
                    dc,
                    &row.detail,
                    detail,
                    self.caption,
                    MUTED,
                    DT_RIGHT | DT_VCENTER | DT_SINGLELINE,
                );
            }
            Kind::Option => {
                let marker = (
                    rect.left + s(15),
                    rect.top + (height - s(12)) / 2,
                    s(12),
                    s(12),
                );
                if let Some(color) = row.swatch {
                    canvas.round(marker, s(5), color);
                } else if row.selected {
                    text(
                        dc,
                        &wide("✓"),
                        RECT {
                            left: rect.left + s(15),
                            right: rect.left + s(34),
                            ..rect
                        },
                        self.body,
                        self.accent,
                        DT_VCENTER | DT_SINGLELINE,
                    );
                }
                if row.selected && row.swatch.is_some() {
                    title.right -= s(21);
                    text(
                        dc,
                        &wide("✓"),
                        RECT {
                            left: rect.right - s(24),
                            right: rect.right - s(6),
                            ..rect
                        },
                        self.body,
                        self.accent,
                        DT_VCENTER | DT_SINGLELINE,
                    );
                }
                if row.detail.len() > 1 {
                    title.top += s(5);
                    title.bottom = rect.top + s(25);
                    detail.top = rect.top + s(24);
                    text(
                        dc,
                        &row.detail,
                        detail,
                        self.caption,
                        MUTED,
                        DT_TOP | DT_SINGLELINE,
                    );
                }
                let ink = if item.itemState & (ODS_DISABLED | ODS_GRAYED) != 0 {
                    MUTED
                } else {
                    TEXT
                };
                text(
                    dc,
                    &row.title,
                    title,
                    self.body,
                    ink,
                    DT_VCENTER | DT_SINGLELINE,
                );
            }
        }
        true
    }
}

impl Drop for Popup {
    fn drop(&mut self) {
        unsafe {
            if !self.root.is_null() {
                DestroyMenu(self.root);
            }
            for object in [self.brush, self.body, self.caption] {
                if !object.is_null() {
                    DeleteObject(object);
                }
            }
        }
    }
}

fn menu_font(family: &str, size: i32, weight: i32, dpi: i32) -> HFONT {
    unsafe {
        CreateFontW(
            -units(size, dpi),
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
            wide(family).as_ptr(),
        )
    }
}

fn text(dc: HDC, value: &[u16], mut rect: RECT, font: HFONT, ink: COLORREF, layout: u32) {
    unsafe {
        let previous = if font.is_null() {
            null_mut()
        } else {
            SelectObject(dc, font)
        };
        SetBkMode(dc, TRANSPARENT as i32);
        SetTextColor(dc, ink);
        DrawTextW(
            dc,
            value.as_ptr(),
            -1,
            &mut rect,
            layout | DT_END_ELLIPSIS | DT_NOPREFIX,
        );
        if !previous.is_null() {
            SelectObject(dc, previous);
        }
    }
}

fn units(value: i32, dpi: i32) -> i32 {
    (value * dpi + 48) / 96
}
