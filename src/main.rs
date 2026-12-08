#![cfg_attr(windows, windows_subsystem = "windows")]

#[cfg(windows)]
mod appearance;
#[cfg(any(windows, test))]
mod benchmark;
#[cfg(windows)]
mod displays;
#[cfg(any(windows, test))]
mod frames;
#[cfg(windows)]
mod hotkeys;
#[cfg(any(windows, test))]
mod league;
#[cfg(windows)]
mod menu;
#[cfg(any(windows, test))]
mod metrics;
#[cfg(windows)]
mod overlay;
#[cfg(windows)]
mod panel;
#[cfg(windows)]
mod preferences;
#[cfg(windows)]
mod sensors;
#[cfg(windows)]
mod startup;
#[cfg(any(windows, test))]
mod telemetry;
#[cfg(windows)]
mod thermal;
#[cfg(windows)]
mod ui_paint;
#[cfg(windows)]
mod updater;
#[cfg(windows)]
mod window_picker;
#[cfg(windows)]
mod worker_job;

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
