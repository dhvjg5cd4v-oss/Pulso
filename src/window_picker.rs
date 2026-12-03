use crate::league::LeagueProcess;
use crate::overlay::ProcessIdentity;
use std::mem::size_of;
use windows_sys::Win32::Foundation::{HWND, LPARAM};
use windows_sys::Win32::Graphics::Dwm::{DWMWA_CLOAKED, DwmGetWindowAttribute};
use windows_sys::Win32::UI::WindowsAndMessaging::*;

pub struct Choice {
    pub window: HWND,
    pub pid: u32,
    pub title: String,
    pub detail: String,
    league: LeagueProcess,
}

pub fn process_id(window: HWND) -> Option<u32> {
    if window.is_null() {
        return None;
    }
    let mut pid = 0;
    unsafe { GetWindowThreadProcessId(window, &mut pid) };
    (pid != 0 && pid != std::process::id()).then_some(pid)
}

pub fn choices() -> Vec<Choice> {
    let mut visible: Vec<Choice> = Vec::new();
    unsafe {
        EnumWindows(
            Some(visit_window),
            (&mut visible as *mut Vec<Choice>) as LPARAM,
        );
    }
    // Stable sorting keeps the window order within each kind.
    visible.sort_by_key(|choice| match choice.league {
        LeagueProcess::Match => 0,
        LeagueProcess::Client => 1,
        LeagueProcess::Other => 2,
    });
    visible
}

unsafe extern "system" fn visit_window(window: HWND, data: LPARAM) -> i32 {
    unsafe {
        if IsWindowVisible(window) == 0 || window == GetShellWindow() {
            return 1;
        }
        let Some(pid) = process_id(window) else {
            return 1;
        };
        let mut title = [0u16; 512];
        let length = GetWindowTextW(window, title.as_mut_ptr(), title.len() as i32);
        if length <= 0 {
            return 1;
        }
        let mut cloaked = 0u32;
        if DwmGetWindowAttribute(
            window,
            DWMWA_CLOAKED as u32,
            (&mut cloaked as *mut u32).cast(),
            size_of::<u32>() as u32,
        ) >= 0
            && cloaked != 0
        {
            return 1;
        }
        let title = String::from_utf16_lossy(&title[..length as usize])
            .trim()
            .to_owned();
        if title.is_empty() {
            return 1;
        }
        let process = ProcessIdentity::read(pid);
        let league = process.league();
        let detail = match league {
            LeagueProcess::Match => format!("Partida · {}", process.name),
            LeagueProcess::Client => format!("Cliente · {}", process.name),
            LeagueProcess::Other => process.name,
        };
        let windows = &mut *(data as *mut Vec<Choice>);
        windows.push(Choice {
            window,
            pid,
            title,
            detail,
            league,
        });
        1
    }
}
