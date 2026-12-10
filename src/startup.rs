use std::{
    io,
    os::windows::ffi::OsStrExt,
    ptr::{null, null_mut},
};
use windows_sys::{
    Win32::Foundation::{ERROR_FILE_NOT_FOUND, ERROR_SUCCESS},
    Win32::System::Registry::*,
    w,
};

const RUN_KEY: *const u16 = w!(r"Software\Microsoft\Windows\CurrentVersion\Run");
const VALUE: *const u16 = w!("Pulso");

pub fn managed() -> bool {
    let mut path = [0u16; 512];
    let mut size = (path.len() * 2) as u32;
    let status = unsafe {
        RegGetValueW(
            HKEY_LOCAL_MACHINE,
            w!(r"Software\Pulso"),
            w!("StartupTask"),
            RRF_RT_REG_SZ,
            null_mut(),
            path.as_mut_ptr().cast(),
            &mut size,
        )
    };
    if status != ERROR_SUCCESS || size <= 2 {
        return false;
    }
    let registered = String::from_utf16_lossy(&path[..size as usize / 2 - 1]);
    std::env::current_exe()
        .is_ok_and(|path| registered.eq_ignore_ascii_case(&path.to_string_lossy()))
}

pub fn enabled() -> bool {
    let mut size = 0;
    unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            RUN_KEY,
            VALUE,
            RRF_RT_REG_SZ,
            null_mut(),
            null_mut(),
            &mut size,
        ) == ERROR_SUCCESS
    }
}

pub fn set_enabled(enabled: bool) -> io::Result<()> {
    let mut key = null_mut();
    let status = unsafe {
        if enabled {
            RegCreateKeyExW(
                HKEY_CURRENT_USER,
                RUN_KEY,
                0,
                null(),
                REG_OPTION_NON_VOLATILE,
                KEY_SET_VALUE,
                null(),
                &mut key,
                null_mut(),
            )
        } else {
            RegOpenKeyExW(HKEY_CURRENT_USER, RUN_KEY, 0, KEY_SET_VALUE, &mut key)
        }
    };
    if status == ERROR_FILE_NOT_FOUND && !enabled {
        return Ok(());
    }
    if status != ERROR_SUCCESS {
        return Err(io::Error::from_raw_os_error(status as i32));
    }
    let argument: io::Result<u32> = (|| {
        if !enabled {
            return Ok(unsafe { RegDeleteValueW(key, VALUE) });
        }
        let path = std::env::current_exe()?;
        let command: Vec<u16> = "\""
            .encode_utf16()
            .chain(path.as_os_str().encode_wide())
            .chain("\" --tray\0".encode_utf16())
            .collect();
        Ok(unsafe {
            RegSetValueExW(
                key,
                VALUE,
                0,
                REG_SZ,
                command.as_ptr().cast(),
                (command.len() * 2) as u32,
            )
        })
    })();
    unsafe { RegCloseKey(key) };
    let status = argument?;
    if status == ERROR_SUCCESS || (!enabled && status == ERROR_FILE_NOT_FOUND) {
        Ok(())
    } else {
        Err(io::Error::from_raw_os_error(status as i32))
    }
}
