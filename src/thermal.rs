use crate::{overlay::wide, preferences, sensors::HardwareSensors};
use std::collections::BTreeMap;
use std::io;
use std::ptr::null;
use windows_sys::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::Controls::EM_SETLIMITTEXT;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::EnableWindow;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

const FILE: &str = "limites-termicos.tsv";
const EDIT_BASE: i32 = 200;
const AUTO_BASE: i32 = 210;

pub struct ThermalPreferences(BTreeMap<String, u16>);

impl ThermalPreferences {
    pub fn load() -> Self {
        Self(Self::read().unwrap_or_default())
    }

    fn read() -> io::Result<BTreeMap<String, u16>> {
        let path = preferences::path(FILE).ok_or(io::ErrorKind::NotFound)?;
        let text = match std::fs::read_to_string(path) {
            Ok(text) => text,
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(BTreeMap::new()),
            Err(error) => return Err(error),
        };
        let invalid = || {
            io::Error::new(
                io::ErrorKind::InvalidData,
                "Arquivo de limites térmicos inválido.",
            )
        };
        text.lines()
            .map(|line| {
                let (key, value) = line.rsplit_once('\t').ok_or_else(invalid)?;
                let value = value.parse().map_err(|_| invalid())?;
                if key.is_empty() || !(40..=150).contains(&value) {
                    return Err(invalid());
                }
                Ok((key.to_owned(), value))
            })
            .collect()
    }

    pub fn effective(&self, cpu: Option<&str>, hardware: &HardwareSensors) -> [Option<f64>; 4] {
        if self.0.is_empty() {
            return hardware.thermal_limits;
        }
        let keys = overrides_keys(cpu, hardware);
        std::array::from_fn(|index| {
            keys[index]
                .as_ref()
                .and_then(|key| self.0.get(key).copied())
                .map(f64::from)
                .or(hardware.thermal_limits[index])
        })
    }

    pub fn edit(
        &mut self,
        parent: HWND,
        cpu: Option<&str>,
        hardware: &HardwareSensors,
    ) -> io::Result<()> {
        let keys = overrides_keys(cpu, hardware);
        let mut dialog = Dialog {
            cpu: cpu.unwrap_or("CPU indisponível"),
            gpu: if hardware.gpu_name.is_empty() {
                "Selecione um jogo para identificar a GPU."
            } else {
                &hardware.gpu_name
            },
            active: std::array::from_fn(|index| keys[index].is_some()),
            automatic: hardware.thermal_limits,
            values: std::array::from_fn(|index| {
                keys[index]
                    .as_ref()
                    .and_then(|key| self.0.get(key).copied())
            }),
        };
        let result = unsafe {
            DialogBoxParamW(
                GetModuleHandleW(null()),
                2usize as *const u16,
                parent,
                Some(dialog_proc),
                (&raw mut dialog) as LPARAM,
            )
        };
        if result == -1 {
            return Err(io::Error::last_os_error());
        }
        if result != IDOK as isize {
            return Ok(());
        }
        let mut next = Self::read()?;
        for (key, limit) in keys.into_iter().zip(dialog.values) {
            if let Some(key) = key {
                if let Some(limit) = limit {
                    next.insert(key, limit);
                } else {
                    next.remove(&key);
                }
            }
        }
        let content: String = next
            .iter()
            .map(|(key, limit)| format!("{key}\t{limit}\n"))
            .collect();
        preferences::write(FILE, &content)?;
        self.0 = next;
        Ok(())
    }
}

fn overrides_keys(cpu: Option<&str>, hardware: &HardwareSensors) -> [Option<String>; 4] {
    let cpu = cpu.map(|name| format!("cpu/{}", name.replace(['\r', '\n', '\t'], " ")));
    let gpu = |sensor| {
        (!hardware.gpu_name.is_empty())
            .then(|| format!("gpu/{sensor}/{}/{}", hardware.gpu_id, hardware.gpu_name))
    };
    [cpu, gpu("core"), gpu("hotspot"), gpu("vram")]
}

struct Dialog<'a> {
    cpu: &'a str,
    gpu: &'a str,
    active: [bool; 4],
    automatic: [Option<f64>; 4],
    values: [Option<u16>; 4],
}

unsafe extern "system" fn dialog_proc(window: HWND, message: u32, w: WPARAM, l: LPARAM) -> isize {
    unsafe {
        match message {
            WM_INITDIALOG => {
                SetWindowLongPtrW(window, GWLP_USERDATA, l);
                let dialog = &*(l as *const Dialog<'_>);
                SetDlgItemTextW(window, 220, wide(dialog.cpu).as_ptr());
                SetDlgItemTextW(window, 221, wide(dialog.gpu).as_ptr());
                for index in 0..4 {
                    let id = EDIT_BASE + index as i32;
                    let edit = GetDlgItem(window, id);
                    SendMessageW(edit, EM_SETLIMITTEXT, 3, 0);
                    EnableWindow(edit, i32::from(dialog.active[index]));
                    if let Some(limit) = dialog.values[index] {
                        SetDlgItemTextW(window, id, wide(&limit.to_string()).as_ptr());
                    }
                    let label = dialog.automatic[index].map_or_else(
                        || "Automático indisponível".to_owned(),
                        |limit| format!("Automático {limit:.0} °C"),
                    );
                    SetDlgItemTextW(window, AUTO_BASE + index as i32, wide(&label).as_ptr());
                }
                1
            }
            WM_COMMAND if (w & 0xffff) as i32 == IDOK => {
                let dialog = &mut *(GetWindowLongPtrW(window, GWLP_USERDATA) as *mut Dialog<'_>);
                let mut values = [None; 4];
                for (index, value) in values
                    .iter_mut()
                    .enumerate()
                    .filter(|(index, _)| dialog.active[*index])
                {
                    let id = EDIT_BASE + index as i32;
                    let mut buffer = [0u16; 8];
                    let length =
                        GetDlgItemTextW(window, id, buffer.as_mut_ptr(), buffer.len() as i32);
                    if length == 0 {
                        continue;
                    }
                    let parsed = String::from_utf16_lossy(&buffer[..length as usize])
                        .parse::<u16>()
                        .ok()
                        .filter(|limit| (40..=150).contains(limit));
                    if parsed.is_none() {
                        MessageBoxW(
                            window,
                            wide("Informe um limite entre 40 e 150 °C ou deixe o campo em branco.")
                                .as_ptr(),
                            wide("Limites térmicos").as_ptr(),
                            MB_OK | MB_ICONINFORMATION,
                        );
                        return 1;
                    }
                    *value = parsed;
                }
                dialog.values = values;
                EndDialog(window, IDOK as isize);
                1
            }
            WM_COMMAND if (w & 0xffff) as i32 == IDCANCEL => {
                EndDialog(window, IDCANCEL as isize);
                1
            }
            _ => 0,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::ptr::null_mut;
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::IsWindowEnabled;

    #[test]
    fn windows_loads_the_thermal_dialog_and_its_sensor_fields() {
        if std::env::var_os("CI").is_none() {
            return;
        }
        let mut model = Dialog {
            cpu: "Example CPU",
            gpu: "Example GPU",
            automatic: [Some(95.0), None, None, None],
            active: [true, false, false, false],
            values: [Some(89), None, None, None],
        };
        unsafe {
            let dialog = CreateDialogParamW(
                GetModuleHandleW(null()),
                2usize as *const u16,
                null_mut(),
                Some(dialog_proc),
                (&raw mut model) as LPARAM,
            );
            assert!(!dialog.is_null(), "{}", io::Error::last_os_error());
            let mut text = [0u16; 16];
            let len = GetDlgItemTextW(dialog, EDIT_BASE, text.as_mut_ptr(), text.len() as i32);
            assert_eq!(String::from_utf16_lossy(&text[..len as usize]), "89");
            assert_eq!(IsWindowEnabled(GetDlgItem(dialog, EDIT_BASE + 1)), 0);
            DestroyWindow(dialog);
        }
    }
}
