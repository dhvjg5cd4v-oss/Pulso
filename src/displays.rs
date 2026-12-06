use std::mem::size_of;
use std::ptr::{null, null_mut};
use windows_sys::Win32::Devices::Display::*;
use windows_sys::Win32::Foundation::{ERROR_INSUFFICIENT_BUFFER, ERROR_SUCCESS, LPARAM, RECT};
use windows_sys::Win32::Graphics::Gdi::{
    EnumDisplayMonitors, GetMonitorInfoW, HDC, HMONITOR, MONITORINFOEXW,
};
use windows_sys::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};
use windows_sys::Win32::UI::WindowsAndMessaging::MONITORINFOF_PRIMARY;
use windows_sys::core::BOOL;

pub struct Display {
    pub id: String,
    gdi_name: String,
    pub number: Option<u32>,
    pub primary: bool,
    pub bounds: RECT,
    pub work_area: RECT,
    pub dpi: u32,
}

impl Display {
    pub fn title(&self) -> String {
        self.number
            .map_or_else(|| self.gdi_name.clone(), |number| format!("Tela {number}"))
    }

    pub fn matches(&self, id: &str) -> bool {
        self.id == id || self.gdi_name == id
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
    let targets = active_targets();
    for display in &mut displays {
        if let Some(id) = unique_target(&display.gdi_name, &targets) {
            display.id = id.to_owned();
        }
    }
    displays.sort_by_key(|display| (display.number, display.bounds.left, display.bounds.top));
    displays
}

pub fn preferred(id: &str) -> Option<Display> {
    if id.is_empty() {
        return None;
    }
    active().into_iter().find(|display| display.matches(id))
}

pub fn upgrade_legacy_id<'a>(displays: &'a [Display], id: &str) -> Option<&'a str> {
    displays
        .iter()
        .find(|display| display.gdi_name == id && display.id != id)
        .map(|display| display.id.as_str())
}

fn unique_target<'a>(gdi_name: &str, targets: &'a [(String, Option<String>)]) -> Option<&'a str> {
    let mut matching = targets.iter().filter(|(source, _)| source == gdi_name);
    let id = matching.next()?.1.as_deref()?;
    // A duplicated desktop has one source and several physical targets.
    // An ID shared by two paths cannot identify a unique logical monitor either.
    (matching.next().is_none()
        && targets
            .iter()
            .filter(|(_, target)| target.as_deref() == Some(id))
            .count()
            == 1)
        .then_some(id)
}

fn active_targets() -> Vec<(String, Option<String>)> {
    let flags = QDC_ONLY_ACTIVE_PATHS;
    // Windows can change the topology between sizing and retrieving the arrays.
    for _ in 0..3 {
        let mut path_count = 0;
        let mut mode_count = 0;
        if unsafe { GetDisplayConfigBufferSizes(flags, &mut path_count, &mut mode_count) }
            != ERROR_SUCCESS
            || path_count == 0
        {
            break;
        }
        let mut paths = vec![DISPLAYCONFIG_PATH_INFO::default(); path_count as usize];
        let mut modes = vec![DISPLAYCONFIG_MODE_INFO::default(); mode_count as usize];
        match unsafe {
            QueryDisplayConfig(
                flags,
                &mut path_count,
                paths.as_mut_ptr(),
                &mut mode_count,
                modes.as_mut_ptr(),
                null_mut(),
            )
        } {
            ERROR_INSUFFICIENT_BUFFER => continue,
            ERROR_SUCCESS => {
                paths.truncate(path_count as usize);
                return paths
                    .iter()
                    .map(source_target)
                    .collect::<Option<_>>()
                    .unwrap_or_default();
            }
            _ => break,
        }
    }
    Vec::new()
}

fn source_target(path: &DISPLAYCONFIG_PATH_INFO) -> Option<(String, Option<String>)> {
    let mut source = DISPLAYCONFIG_SOURCE_DEVICE_NAME {
        header: DISPLAYCONFIG_DEVICE_INFO_HEADER {
            r#type: DISPLAYCONFIG_DEVICE_INFO_GET_SOURCE_NAME,
            size: size_of::<DISPLAYCONFIG_SOURCE_DEVICE_NAME>() as u32,
            adapterId: path.sourceInfo.adapterId,
            id: path.sourceInfo.id,
        },
        ..Default::default()
    };
    if unsafe { DisplayConfigGetDeviceInfo((&raw mut source).cast()) } != 0 {
        return None;
    }
    let gdi_name = windows_name(&source.viewGdiDeviceName);
    let mut target = DISPLAYCONFIG_TARGET_DEVICE_NAME {
        header: DISPLAYCONFIG_DEVICE_INFO_HEADER {
            r#type: DISPLAYCONFIG_DEVICE_INFO_GET_TARGET_NAME,
            size: size_of::<DISPLAYCONFIG_TARGET_DEVICE_NAME>() as u32,
            adapterId: path.targetInfo.adapterId,
            id: path.targetInfo.id,
        },
        ..Default::default()
    };
    let id = (unsafe { DisplayConfigGetDeviceInfo((&raw mut target).cast()) } == 0)
        .then(|| windows_name(&target.monitorDevicePath))
        .filter(|name| !name.is_empty())
        .map(|name| format!("device:{}", name.to_lowercase()));
    Some((gdi_name, id))
}

fn windows_name(buffer: &[u16]) -> String {
    let end = buffer
        .iter()
        .position(|&unit| unit == 0)
        .unwrap_or(buffer.len());
    String::from_utf16_lossy(&buffer[..end])
}

unsafe extern "system" fn enumerate(monitor: HMONITOR, _: HDC, _: *mut RECT, data: LPARAM) -> BOOL {
    let mut info = MONITORINFOEXW::default();
    info.monitorInfo.cbSize = size_of::<MONITORINFOEXW>() as u32;
    if unsafe { GetMonitorInfoW(monitor, (&raw mut info).cast()) } != 0 {
        let bounds = info.monitorInfo.rcMonitor;
        let work_area = info.monitorInfo.rcWork;
        let gdi_name = windows_name(&info.szDevice);
        if !gdi_name.is_empty()
            && work_area.right > work_area.left
            && work_area.bottom > work_area.top
        {
            let number = gdi_name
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
                id: gdi_name.clone(),
                gdi_name,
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn saved_device_follows_windows_renumbering_and_ignores_mirror_targets() {
        let mut targets = vec![(r"\\.\DISPLAY2".into(), Some("device:second".into()))];
        assert_eq!(
            unique_target(r"\\.\DISPLAY2", &targets),
            Some("device:second")
        );
        targets[0].0 = r"\\.\DISPLAY3".into();
        assert_eq!(unique_target(r"\\.\DISPLAY2", &targets), None);
        assert_eq!(
            unique_target(r"\\.\DISPLAY3", &targets),
            Some("device:second")
        );
        targets.push((r"\\.\DISPLAY3".into(), None));
        assert_eq!(unique_target(r"\\.\DISPLAY3", &targets), None);
    }
}
