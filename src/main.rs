#![windows_subsystem = "windows"]

mod config;
mod tray;
mod ui;
mod watcher;
mod win_util;

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.iter().any(|a| a == "--ui") {
        ui::run_ui();
        return;
    }
    let background = args.iter().any(|a| a == "--background");

    // Ensure only one background tray daemon runs
    let _mutex = match win_util::ensure_single_instance() {
        Some(h) => h,
        None => {
            // Already running: open the UI window instead
            ui::run_ui();
            return;
        }
    };

    // Sync startup registry entry & Windows NewPhotoToast mute on launch
    let cfg = config::load_config();
    let _ = win_util::set_start_with_windows(cfg.start_with_windows);
    win_util::set_mute_windows_photo_toast(cfg.mute_windows_photo_toast);

    // If launched manually (not via Windows startup --background), open the UI right away
    if !background {
        if let Ok(exe) = std::env::current_exe() {
            let _ = std::process::Command::new(exe).arg("--ui").spawn();
        }
    }

    let stop = Arc::new(AtomicBool::new(false));
    watcher::spawn_watcher(stop.clone(), |title, body| {
        tray::show_balloon(title, body);
    });

    tray::run_tray_loop();
    stop.store(true, Ordering::Relaxed);
}
