#![cfg_attr(windows, windows_subsystem = "windows")]

#[cfg(windows)]
mod appearance;
#[cfg(any(windows, test))]
mod benchmark;
#[cfg(windows)]
mod capture_exclusions;
#[cfg(windows)]
mod displays;
#[cfg(any(windows, test))]
mod frames;
#[cfg(windows)]
mod hotkeys;
#[cfg(any(windows, test))]
mod league;
#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "linux")]
mod linux_benchmark;
#[cfg(target_os = "linux")]
mod linux_sensors;
#[cfg(target_os = "linux")]
mod linux_ui;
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
#[cfg(any(windows, target_os = "linux", test))]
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

#[cfg(target_os = "linux")]
fn main() -> std::process::ExitCode {
    match linux::run() {
        Ok(()) => std::process::ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("Pulso: {error}");
            std::process::ExitCode::FAILURE
        }
    }
}

#[cfg(not(any(windows, target_os = "linux")))]
fn main() {
    eprintln!("O Pulso está disponível para Windows e Linux.");
}
