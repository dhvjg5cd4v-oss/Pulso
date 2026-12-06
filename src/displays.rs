use std::mem::size_of;
use std::ptr::{null, null_mut};
use windows_sys::Win32::Foundation::{LPARAM, RECT};
use windows_sys::Win32::Graphics::Gdi::{
    EnumDisplayMonitors, GetMonitorInfoW, HDC, HMONITOR, MONITORINFOEXW,
};
use windows_sys::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};
use windows_sys::Win32::UI::WindowsAndMessaging::MONITORINFOF_PRIMARY;
use windows_sys::core::BOOL;

pub struct Display {
    pub id: String,
    pub number: Option<u32>,
    pub primary: bool,
    pub bounds: RECT,
    pub work_area: RECT,
    pub dpi: u32,
}

impl Display {
    pub fn title(&self) -> String {
        self.number
            .map_or_else(|| self.id.clone(), |number| format!("Tela {number}"))
    }
}

pub fn active() -> Vec<Display> {
    let mut displays = Vec::<Display>::new();
    unsafe {
        EnumDisplayMonitors(
            null_mut(),
            null(),
            Some(enumerate),
            (&raw mut displays) as LPARAM,
        );
    }
    displays.sort_by_key(|display| (display.number, display.bounds.left, display.bounds.top));
    displays
}

pub fn preferred(id: &str) -> Option<Display> {
    if id.is_empty() {
        return None;
    }
    active().into_iter().find(|display| display.id == id)
}

unsafe extern "system" fn enumerate(monitor: HMONITOR, _: HDC, _: *mut RECT, data: LPARAM) -> BOOL {
    let mut info = MONITORINFOEXW::default();
    info.monitorInfo.cbSize = size_of::<MONITORINFOEXW>() as u32;
    if unsafe { GetMonitorInfoW(monitor, (&raw mut info).cast()) } != 0 {
        let bounds = info.monitorInfo.rcMonitor;
        let work_area = info.monitorInfo.rcWork;
        let length = info
            .szDevice
            .iter()
            .position(|&unit| unit == 0)
            .unwrap_or(info.szDevice.len());
        if length != 0 && work_area.right > work_area.left && work_area.bottom > work_area.top {
            let id = String::from_utf16_lossy(&info.szDevice[..length]);
            let number = id
                .strip_prefix(r"\\.\DISPLAY")
                .and_then(|suffix| suffix.parse().ok());
            let mut dpi = 96;
            let mut vertical_dpi = 96;
            if unsafe { GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut dpi, &mut vertical_dpi) }
                < 0
            {
                dpi = 96;
            }
            let displays = unsafe { &mut *(data as *mut Vec<Display>) };
            displays.push(Display {
                id,
                number,
                primary: info.monitorInfo.dwFlags & MONITORINFOF_PRIMARY != 0,
                bounds,
                work_area,
                dpi,
            });
        }
    }
    1
}
