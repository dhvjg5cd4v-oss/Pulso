use crate::{overlay::wide, preferences};
use std::{collections::BTreeSet, fs, io, ptr::null};
use windows_sys::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::Controls::EM_SETLIMITTEXT;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

const FILE: &str = "aplicativos-ignorados.txt";
const DIALOG: usize = 3;
const EDIT: i32 = 230;
const MAX_TEXT: usize = 16_384;
const DEFAULT_APPS: &str = "firefox.exe";

pub struct CaptureExclusions(BTreeSet<String>);

impl CaptureExclusions {
    pub fn load() -> Self {
        let content = preferences::path(FILE).and_then(|path| fs::read_to_string(path).ok());
        Self::parse(content.as_deref().unwrap_or(DEFAULT_APPS))
    }

    fn parse(text: &str) -> Self {
        Self(text.lines().filter_map(executable_name).collect())
    }

    pub fn contains(&self, name: &str) -> bool {
        executable_name(name).is_some_and(|name| self.0.contains(&name))
    }

    pub fn edit(&mut self, parent: HWND) -> io::Result<bool> {
        let mut text = self
            .0
            .iter()
            .map(String::as_str)
            .collect::<Vec<_>>()
            .join("\r\n");
        let result = unsafe {
            DialogBoxParamW(
                GetModuleHandleW(null()),
                DIALOG as *const u16,
                parent,
                Some(dialog_proc),
                (&raw mut text) as LPARAM,
            )
        };
        if result == -1 {
            return Err(io::Error::last_os_error());
        }
        if result != IDOK as isize {
            return Ok(false);
        }
        let updated = Self::parse(&text);
        if self.0 == updated.0 {
            return Ok(false);
        }
        let content = updated
            .0
            .iter()
            .map(String::as_str)
            .collect::<Vec<_>>()
            .join("\n");
        preferences::write(FILE, &content)?;
        *self = updated;
        Ok(true)
    }
}

fn executable_name(text: &str) -> Option<String> {
    let filename = text.trim().trim_matches('"').rsplit(['\\', '/']).next()?;
    if filename.is_empty() {
        return None;
    }
    let mut filename = filename.to_lowercase();
    if !filename.ends_with(".exe") {
        filename.push_str(".exe");
    }
    Some(filename)
}

unsafe extern "system" fn dialog_proc(window: HWND, message: u32, w: WPARAM, l: LPARAM) -> isize {
    unsafe {
        match message {
            WM_INITDIALOG => {
                SetWindowLongPtrW(window, GWLP_USERDATA, l);
                SendMessageW(GetDlgItem(window, EDIT), EM_SETLIMITTEXT, MAX_TEXT, 0);
                let text = &*(l as *const String);
                SetDlgItemTextW(window, EDIT, wide(text).as_ptr());
                1
            }
            WM_COMMAND if (w & 0xffff) as i32 == IDOK => {
                let text = &mut *(GetWindowLongPtrW(window, GWLP_USERDATA) as *mut String);
                let mut buffer = vec![0u16; MAX_TEXT + 1];
                let length =
                    GetDlgItemTextW(window, EDIT, buffer.as_mut_ptr(), buffer.len() as i32);
                *text = String::from_utf16_lossy(&buffer[..length as usize]);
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

    #[test]
    fn ignores_executables_by_name_and_allows_an_empty_list() {
        let ignored = CaptureExclusions::parse("firefox.exe\r\nC:\\Apps\\Obs64.EXE\r\n Firefox \n");
        assert_eq!(ignored.0.len(), 2);
        assert!(ignored.contains("FIREFOX.EXE"));
        assert!(ignored.contains("D:\\Program Files\\OBS\\obs64.exe"));
        assert!(!ignored.contains("firefox-game.exe"));
        assert!(!CaptureExclusions::parse("").contains("firefox.exe"));
    }
}
