use serde::{Deserialize, Serialize};
use std::fs;
use std::path::PathBuf;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ResizeMode {
    Original,
    Max2048,
    Max1920,
}

impl ResizeMode {
    pub fn max_dim(self) -> Option<u32> {
        match self {
            ResizeMode::Original => None,
            ResizeMode::Max2048 => Some(2048),
            ResizeMode::Max1920 => Some(1920),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Config {
    pub watch_folder: String,
    pub target_process: String,
    #[serde(default)]
    pub only_when_app_open: bool,
    pub paused: bool,
    #[serde(default)]
    pub paused_until_epoch: Option<u64>,
    pub resize_mode: ResizeMode,
    pub auto_clear_secs: u64,
    pub max_idle_secs: u64,
    pub start_with_windows: bool,
    #[serde(default = "default_true")]
    pub mute_windows_photo_toast: bool,
    #[serde(default = "default_true")]
    pub clear_after_paste: bool,
}

fn default_true() -> bool {
    true
}

impl Default for Config {
    fn default() -> Self {
        Self {
            watch_folder: detect_default_camera_folder(),
            target_process: "Antigravity.exe".to_string(),
            only_when_app_open: false,
            paused: false,
            paused_until_epoch: None,
            resize_mode: ResizeMode::Max2048,
            auto_clear_secs: 60,
            max_idle_secs: 300,
            start_with_windows: true,
            mute_windows_photo_toast: true,
            clear_after_paste: true,
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct DaemonState {
    pub status: String,
    pub last_photo_name: Option<String>,
    #[serde(default)]
    pub last_photo_path: Option<String>,
    pub last_photo_time: Option<String>,
    pub last_photo_dims: Option<String>,
    pub clipboard_active: bool,
}

pub fn app_data_dir() -> PathBuf {
    let base = std::env::var("APPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(|_| PathBuf::from("."));
    let dir = base.join("SnapPaste");
    let _ = fs::create_dir_all(&dir);
    dir
}

pub fn config_path() -> PathBuf {
    app_data_dir().join("config.json")
}

pub fn state_path() -> PathBuf {
    app_data_dir().join("state.json")
}

pub fn last_thumb_path() -> PathBuf {
    app_data_dir().join("last_photo.png")
}

pub fn load_config() -> Config {
    let path = config_path();
    if let Ok(text) = fs::read_to_string(&path) {
        if let Ok(cfg) = serde_json::from_str::<Config>(&text) {
            return cfg;
        }
    }
    let cfg = Config::default();
    let _ = save_config(&cfg);
    cfg
}

pub fn save_config(cfg: &Config) -> Result<(), String> {
    let text = serde_json::to_string_pretty(cfg).map_err(|e| e.to_string())?;
    fs::write(config_path(), text).map_err(|e| e.to_string())
}

pub fn load_state() -> DaemonState {
    if let Ok(text) = fs::read_to_string(state_path()) {
        if let Ok(st) = serde_json::from_str::<DaemonState>(&text) {
            return st;
        }
    }
    DaemonState {
        status: "Starting...".to_string(),
        ..Default::default()
    }
}

pub fn save_state(st: &DaemonState) {
    if let Ok(text) = serde_json::to_string_pretty(st) {
        let _ = fs::write(state_path(), text);
    }
}

fn detect_default_camera_folder() -> String {
    if let Ok(profile) = std::env::var("USERPROFILE") {
        let cross = PathBuf::from(&profile).join("CrossDevice");
        if let Ok(entries) = fs::read_dir(&cross) {
            let mut candidates: Vec<PathBuf> = entries
                .flatten()
                .map(|e| e.path().join("storage").join("DCIM"))
                .filter(|p| p.is_dir())
                .collect();
            // Prefer a folder whose Camera subdir actually has files in it
            candidates.sort_by_key(|p| {
                fs::read_dir(p.join("Camera"))
                    .map(|rd| rd.take(1).count())
                    .unwrap_or(0)
            });
            if let Some(best) = candidates.pop() {
                return best.to_string_lossy().to_string();
            }
        }
    }
    String::new()
}
