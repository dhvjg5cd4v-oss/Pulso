#![cfg_attr(windows, windows_subsystem = "windows")]

#[cfg(any(windows, test))]
mod frames;
#[cfg(windows)]
mod overlay;
#[cfg(windows)]
mod panel;
#[cfg(windows)]
mod sensors;

#[cfg(windows)]
fn main() {
    if let Err(error) = overlay::run() {
        overlay::message(&error);
    }
}

#[cfg(not(windows))]
fn main() {
    eprintln!("O Pulso precisa do Windows 10 ou 11.");
}
