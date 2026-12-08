use crate::config::{last_thumb_path, load_config, save_config, save_state, DaemonState, ResizeMode};
use crate::win_util::{
    clear_clipboard_if_unchanged, copy_image_to_clipboard, is_process_running, is_user_active,
    is_workstation_unlocked,
};
use image::imageops::FilterType;
use image::DynamicImage;
use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

/// Lightweight JPEG EXIF orientation reader (tag 0x0112) — zero extra dependencies.
fn read_jpeg_exif_orientation(bytes: &[u8]) -> u16 {
    if bytes.len() < 12 || bytes[0] != 0xFF || bytes[1] != 0xD8 {
        return 1;
    }
    let mut i = 2usize;
    while i + 4 <= bytes.len() {
        if bytes[i] != 0xFF {
            break;
        }
        let marker = bytes[i + 1];
        if marker == 0xDA || marker == 0xD9 {
            break;
        }
        let seg_len = u16::from_be_bytes([bytes[i + 2], bytes[i + 3]]) as usize;
        if seg_len < 2 || i + 2 + seg_len > bytes.len() {
            break;
        }
        if marker == 0xE1 && seg_len >= 14 && &bytes[i + 4..i + 10] == b"Exif\0\0" {
            let tiff = &bytes[i + 10..i + 2 + seg_len];
            if tiff.len() < 8 {
                return 1;
            }
            let le = &tiff[0..2] == b"II";
            let r16 = |o: usize| -> u16 {
                if le {
                    u16::from_le_bytes([tiff[o], tiff[o + 1]])
                } else {
                    u16::from_be_bytes([tiff[o], tiff[o + 1]])
                }
            };
            let r32 = |o: usize| -> u32 {
                if le {
                    u32::from_le_bytes([tiff[o], tiff[o + 1], tiff[o + 2], tiff[o + 3]])
                } else {
                    u32::from_be_bytes([tiff[o], tiff[o + 1], tiff[o + 2], tiff[o + 3]])
                }
            };
            let ifd0 = r32(4) as usize;
            if ifd0 + 2 <= tiff.len() {
                let count = r16(ifd0) as usize;
                for n in 0..count {
                    let entry = ifd0 + 2 + n * 12;
                    if entry + 12 > tiff.len() {
                        break;
                    }
                    if r16(entry) == 0x0112 {
                        return r16(entry + 8);
                    }
                }
            }
            return 1;
        }
        i += 2 + seg_len;
    }
    1
}

pub fn decode_and_prepare_image(bytes: &[u8], resize_mode: ResizeMode) -> Option<DynamicImage> {
    let orient = read_jpeg_exif_orientation(bytes);
    let mut img = image::load_from_memory(bytes).ok()?;
    img = match orient {
        2 => img.fliph(),
        3 => img.rotate180(),
        4 => img.flipv(),
        5 => img.rotate90().fliph(),
        6 => img.rotate90(),
        7 => img.rotate270().fliph(),
        8 => img.rotate270(),
        _ => img,
    };
    if let Some(max_dim) = resize_mode.max_dim() {
        if img.width() > max_dim || img.height() > max_dim {
            img = img.resize(max_dim, max_dim, FilterType::Triangle);
        }
    }
    Some(img)
}

fn is_image_file(path: &Path) -> bool {
    match path.extension().and_then(|e| e.to_str()) {
        Some(ext) => matches!(
            ext.to_ascii_lowercase().as_str(),
            "jpg" | "jpeg" | "png" | "webp"
        ),
        None => false,
    }
}

fn collect_images_in_dir(dir: &Path, out: &mut Vec<(PathBuf, SystemTime)>) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if !is_image_file(&path) {
            continue;
        }
        if let Ok(meta) = entry.metadata() {
            if let Ok(modified) = meta.modified() {
                out.push((path, modified));
            }
        }
    }
}

fn list_recent_images(folder: &Path) -> Vec<(PathBuf, SystemTime)> {
    let mut out = Vec::new();
    collect_images_in_dir(folder, &mut out);
    // Also scan immediate subdirectories (e.g. DCIM\Camera and DCIM\Screenshots)
    if let Ok(entries) = fs::read_dir(folder) {
        for entry in entries.flatten() {
            let p = entry.path();
            if p.is_dir() {
                collect_images_in_dir(&p, &mut out);
            }
        }
    }
    out.sort_by(|a, b| b.1.cmp(&a.1));
    out
}

pub fn spawn_watcher<F>(stop: Arc<AtomicBool>, on_notify: F)
where
    F: Fn(&str, &str) + Send + 'static,
{
    std::thread::spawn(move || {
        let mut seen: HashSet<PathBuf> = HashSet::new();
        let mut initialized_folder: Option<String> = None;
        let mut pending_clear: Option<(u32, Instant)> = None;
        let mut state = DaemonState {
            status: "Starting...".to_string(),
            ..Default::default()
        };

        while !stop.load(Ordering::Relaxed) {
            // Check if clipboard auto-clear timer has expired
            if let Some((seq, deadline)) = pending_clear {
                if Instant::now() >= deadline {
                    clear_clipboard_if_unchanged(seq);
                    pending_clear = None;
                    state.clipboard_active = false;
                    save_state(&state);
                }
            }

            let mut cfg = load_config();

            // Check timed pause (e.g. "Pause for 15 min")
            let now_epoch = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map(|d| d.as_secs())
                .unwrap_or(0);
            if let Some(until) = cfg.paused_until_epoch {
                if now_epoch >= until {
                    cfg.paused_until_epoch = None;
                    let _ = save_config(&cfg);
                } else {
                    let mins = (until - now_epoch + 59) / 60;
                    let msg = format!("Paused ({mins}m left)");
                    if state.status != msg {
                        state.status = msg;
                        save_state(&state);
                    }
                    std::thread::sleep(Duration::from_millis(500));
                    continue;
                }
            }

            // Re-seed seen files whenever the watched folder changes so we never
            // auto-copy old photos on startup or folder switch.
            if initialized_folder.as_deref() != Some(cfg.watch_folder.as_str()) {
                seen.clear();
                if !cfg.watch_folder.is_empty() {
                    for (p, _) in list_recent_images(Path::new(&cfg.watch_folder)) {
                        seen.insert(p);
                    }
                }
                initialized_folder = Some(cfg.watch_folder.clone());
            }

            if cfg.paused {
                if state.status != "Paused" {
                    state.status = "Paused".to_string();
                    save_state(&state);
                }
                std::thread::sleep(Duration::from_millis(500));
                continue;
            }

            if cfg.watch_folder.is_empty() || !Path::new(&cfg.watch_folder).is_dir() {
                let msg = "Watched folder not found".to_string();
                if state.status != msg {
                    state.status = msg;
                    save_state(&state);
                }
                std::thread::sleep(Duration::from_secs(3));
                continue;
            }

            if cfg.only_when_app_open {
                let targets: Vec<&str> = cfg
                    .target_process
                    .split(',')
                    .map(|s| s.trim())
                    .filter(|s| !s.is_empty())
                    .collect();
                if !targets.is_empty() && !targets.iter().any(|t| is_process_running(t)) {
                    let msg = format!("Idle (waiting for {})", targets.join(", "));
                    if state.status != msg {
                        state.status = msg;
                        save_state(&state);
                    }
                    std::thread::sleep(Duration::from_secs(3));
                    continue;
                }
            }

            if !is_workstation_unlocked() {
                let msg = "Idle (PC locked)".to_string();
                if state.status != msg {
                    state.status = msg;
                    save_state(&state);
                }
                std::thread::sleep(Duration::from_secs(3));
                continue;
            }

            if !is_user_active(cfg.max_idle_secs) {
                let msg = "Idle (PC inactive)".to_string();
                if state.status != msg {
                    state.status = msg;
                    save_state(&state);
                }
                std::thread::sleep(Duration::from_secs(3));
                continue;
            }

            let active_msg = "Active — watching for new photos".to_string();
            if state.status != active_msg {
                state.status = active_msg;
                save_state(&state);
            }

            let now = SystemTime::now();
            let recent = list_recent_images(Path::new(&cfg.watch_folder));
            // Only look at the newest few files
            for (path, modified) in recent.into_iter().take(5) {
                if seen.contains(&path) {
                    continue;
                }

                // Ignore stale files older than 120 seconds
                let age_ok = now
                    .duration_since(modified)
                    .map(|d| d <= Duration::from_secs(120))
                    .unwrap_or(true);
                if !age_ok {
                    seen.insert(path);
                    continue;
                }

                // Read & hydrate wirelessly from CrossDevice (retry on next tick if still syncing)
                let bytes = match fs::read(&path) {
                    Ok(b) if !b.is_empty() => b,
                    _ => continue,
                };

                let Some(img) = decode_and_prepare_image(&bytes, cfg.resize_mode) else {
                    continue;
                };

                let clip_res = if cfg.clear_after_paste {
                    crate::tray::set_delayed_clipboard_image(img.clone(), true)
                } else {
                    copy_image_to_clipboard(&img)
                };

                if let Ok(seq) = clip_res {
                    seen.insert(path.clone());
                    let fname = path
                        .file_name()
                        .map(|n| n.to_string_lossy().to_string())
                        .unwrap_or_else(|| "photo".to_string());
                    let dims = format!("{}x{}", img.width(), img.height());

                    // Save small thumbnail for UI preview
                    let thumb = img.thumbnail(360, 360);
                    let _ = thumb.save(last_thumb_path());

                    state.last_photo_name = Some(fname.clone());
                    state.last_photo_path = Some(path.to_string_lossy().to_string());
                    state.last_photo_dims = Some(dims.clone());
                    state.last_photo_time = Some(format_local_time());
                    state.clipboard_active = true;
                    save_state(&state);

                    if cfg.auto_clear_secs > 0 {
                        pending_clear = Some((
                            seq,
                            Instant::now() + Duration::from_secs(cfg.auto_clear_secs),
                        ));
                    }

                    on_notify(
                        "Photo ready to paste",
                        &format!("{fname} ({dims}) — press Ctrl+V"),
                    );
                    break;
                }
            }

            std::thread::sleep(Duration::from_millis(500));
        }
    });
}

fn format_local_time() -> String {
    use windows::Win32::System::SystemInformation::GetLocalTime;
    unsafe {
        let st = GetLocalTime();
        format!("{:02}:{:02}:{:02}", st.wHour, st.wMinute, st.wSecond)
    }
}
