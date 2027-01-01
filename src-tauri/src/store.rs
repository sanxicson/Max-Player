use crate::models::*;
use chrono::Utc;
use parking_lot::Mutex;
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicIsize;
use std::sync::Arc;

pub const APP_NAME: &str = "Max Player";
pub const APP_VERSION: &str = env!("CARGO_PKG_VERSION");

pub fn now_ts() -> i64 {
    Utc::now().timestamp()
}

/// Stable 64-bit FNV-1a hash used for media ids.
pub fn hash_id(input: &str) -> String {
    let mut hash: u64 = 0xcbf29ce484222325;
    for b in input.to_lowercase().as_bytes() {
        hash ^= *b as u64;
        hash = hash.wrapping_mul(0x100000001b3);
    }
    format!("{hash:016x}")
}

pub fn path_id(path: &str) -> String {
    hash_id(path)
}

pub fn data_dir() -> PathBuf {
    dirs::data_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("MaxPlayer")
}

impl AppState {
    pub fn new(engines: EngineRegistry) -> Self {
        let dir = data_dir();
        let _ = fs::create_dir_all(&dir);
        let _ = fs::create_dir_all(dir.join("covers"));
        let _ = fs::create_dir_all(dir.join("logs"));
        let _ = fs::create_dir_all(dir.join("mpv").join("scripts"));
        let _ = fs::create_dir_all(dir.join("mpv").join("fonts"));
        let _ = fs::create_dir_all(dir.join("vlc"));

        let settings: Settings =
            read_json(&dir.join("settings.json")).unwrap_or_else(Settings::default);
        let library: Library =
            read_json(&dir.join("library.json")).unwrap_or_default();
        let playlists: PlaylistsFile =
            read_json(&dir.join("playlists.json")).unwrap_or_default();
        let resume: ResumeMap = read_json(&dir.join("resume.json")).unwrap_or_default();

        ensure_mpv_configs(&dir);

        let rt = PlayerRuntime {
            state: PlayerState {
                volume: settings.volume,
                muted: settings.muted,
                rate: settings.playback_speed,
                always_on_top: settings.always_on_top,
                volume_before_mute: if settings.volume > 0.0 {
                    settings.volume
                } else {
                    80.0
                },
                ..PlayerState::default()
            },
            ..PlayerRuntime::default()
        };

        Self {
            data_dir: dir,
            settings: Mutex::new(settings),
            library: Mutex::new(library),
            playlists: Mutex::new(playlists),
            resume: Mutex::new(resume),
            engines: Mutex::new(engines),
            runtime: Mutex::new(rt),
            mpv: Mutex::new(None),
            vlc: Mutex::new(None),
            hwnd: AtomicIsize::new(0),
            next_engine_id: std::sync::atomic::AtomicU64::new(1),
            shutting_down: std::sync::atomic::AtomicBool::new(false),
        }
    }

    pub fn mpv_dir(&self) -> PathBuf {
        self.data_dir.join("mpv")
    }

    pub fn screenshot_dir(&self) -> PathBuf {
        let s = self.settings.lock().screenshot_dir.clone();
        if !s.trim().is_empty() {
            return PathBuf::from(s);
        }
        dirs::picture_dir()
            .unwrap_or_else(|| self.data_dir.clone())
            .join("Max Player")
    }

    pub fn covers_dir(&self) -> PathBuf {
        self.data_dir.join("covers")
    }

    pub fn logs_dir(&self) -> PathBuf {
        self.data_dir.join("logs")
    }

    pub fn save_settings(&self) {
        let s = self.settings.lock().clone();
        let _ = write_json(&self.data_dir.join("settings.json"), &s);
    }

    pub fn save_library(&self) {
        let lib = self.library.lock().clone();
        let _ = write_json(&self.data_dir.join("library.json"), &lib);
    }

    pub fn save_playlists(&self) {
        let p = self.playlists.lock().clone();
        let _ = write_json(&self.data_dir.join("playlists.json"), &p);
    }

    pub fn save_resume(&self) {
        let r = self.resume.lock().clone();
        let _ = write_json(&self.data_dir.join("resume.json"), &r);
    }
}

pub struct AppState {
    pub data_dir: PathBuf,
    pub settings: Mutex<Settings>,
    pub library: Mutex<Library>,
    pub playlists: Mutex<PlaylistsFile>,
    pub resume: Mutex<ResumeMap>,
    pub engines: Mutex<EngineRegistry>,
    pub runtime: Mutex<PlayerRuntime>,
    pub mpv: Mutex<Option<Arc<crate::mpv::MpvHandle>>>,
    pub vlc: Mutex<Option<Arc<crate::vlc::VlcHandle>>>,
    /// Native HWND of the Tauri main window, stored as isize.
    pub hwnd: AtomicIsize,
    pub next_engine_id: std::sync::atomic::AtomicU64,
    pub shutting_down: std::sync::atomic::AtomicBool,
}

/// Mutable playback bookkeeping that is not serialised to the UI.
pub struct PlayerRuntime {
    pub state: PlayerState,
    /// Incremented whenever a new file is loaded, or playback stops.
    pub load_token: u64,
    pub active_mpv_id: Option<u64>,
    pub active_vlc_id: Option<u64>,
    /// Resume position to apply once the engine reports that the file is ready.
    pub pending_resume: Option<f64>,
    /// VLC status is "stopped" until the first in_play completes.
    pub vlc_has_started: bool,
    pub thumbnail_requested: bool,
    pub last_resume_wall: std::time::Instant,
    pub last_duration: f64,
    /// Last non-buffering status, used to restore paused/playing after buffering.
    pub buffering: bool,
}

impl Default for PlayerRuntime {
    fn default() -> Self {
        Self {
            state: PlayerState::default(),
            load_token: 0,
            active_mpv_id: None,
            active_vlc_id: None,
            pending_resume: None,
            vlc_has_started: false,
            thumbnail_requested: false,
            last_resume_wall: std::time::Instant::now(),
            last_duration: 0.0,
            buffering: false,
        }
    }
}

pub struct EngineRegistry {
    pub mpv: Option<EngineBinary>,
    pub vlc: Option<EngineBinary>,
}

#[derive(Clone, Debug)]
pub struct EngineBinary {
    pub exe: PathBuf,
    pub version: String,
    pub bundled: bool,
}

/* ------------------------------------------------------------------ */
/* JSON helpers                                                        */
/* ------------------------------------------------------------------ */

pub fn read_json<T: serde::de::DeserializeOwned>(path: &Path) -> Option<T> {
    let text = fs::read_to_string(path).ok()?;
    // PowerShell 5.1's UTF-8 encoding and some Windows editors add a BOM,
    // which serde_json rejects at column 1.
    let text = text.strip_prefix('\u{feff}').unwrap_or(&text);
    match serde_json::from_str::<T>(text) {
        Ok(v) => Some(v),
        Err(e) => {
            eprintln!("[max-player] failed to parse {}: {e}", path.display());
            None
        }
    }
}

pub fn write_json<T: serde::Serialize>(path: &Path, value: &T) -> std::io::Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let text = serde_json::to_string_pretty(value)
        .map_err(|e| std::io::Error::new(std::io::ErrorKind::Other, e))?;
    let tmp = path.with_extension("json.tmp");
    fs::write(&tmp, text)?;
    if path.exists() {
        let _ = fs::remove_file(path);
    }
    fs::rename(&tmp, path)?;
    Ok(())
}

/* ------------------------------------------------------------------ */
/* mpv / VLC user configuration templates                              */
/* ------------------------------------------------------------------ */

pub const DEFAULT_MPV_CONF: &str = r#"# Max Player – mpv configuration
# This file is loaded by mpv on every launch (via --config-dir).
# See https://mpv.io/manual/stable/ for every available option.
#
# Max Player passes the following options on the command line and they take
# precedence over values in this file: --wid, --input-ipc-server, --idle,
# --keep-open, --hwdec, --vo, --gpu-api, --volume, --mute, --speed.
# Everything else (profiles, filters, scripts, subtitles, audio, network,
# key bindings in input.conf, ...) is yours to customise.

# Example quality-of-life options:
# profile=gpu-hq
# dither-depth=auto
# deband=yes
# video-sync=display-resample
# interpolation=yes
# sub-auto=fuzzy
# sub-font="Segoe UI"
# audio-normalize-downmix=yes
# screenshot-format=png

# User scripts placed in the "scripts" folder next to this file are loaded
# automatically (mpv is started with --load-scripts=yes).
"#;

pub const DEFAULT_MPV_INPUT_CONF: &str = r#"# Max Player – extra mpv key bindings
# The Max Player window handles keyboard shortcuts itself and sends commands
# through mpv's IPC socket. Bindings here are used when mpv runs detached
# (Settings > Playback > Embed video = off).
#
# Examples:
# F1 show-text "Max Player"
# Ctrl+s screenshot
# MBTN_LEFT cycle pause
"#;

fn ensure_mpv_configs(dir: &Path) {
    let mpv = dir.join("mpv");
    let conf = mpv.join("mpv.conf");
    if !conf.exists() {
        let _ = fs::write(&conf, DEFAULT_MPV_CONF);
    }
    let input = mpv.join("input.conf");
    if !input.exists() {
        let _ = fs::write(&input, DEFAULT_MPV_INPUT_CONF);
    }
}

pub fn read_mpv_conf(data_dir: &Path) -> String {
    fs::read_to_string(data_dir.join("mpv").join("mpv.conf")).unwrap_or_default()
}

pub fn read_mpv_input_conf(data_dir: &Path) -> String {
    fs::read_to_string(data_dir.join("mpv").join("input.conf")).unwrap_or_default()
}

pub fn paths_payload(state: &AppState) -> PathsPayload {
    let mpv = state.mpv_dir();
    PathsPayload {
        data_dir: state.data_dir.to_string_lossy().to_string(),
        mpv_conf: mpv.join("mpv.conf").to_string_lossy().to_string(),
        mpv_input_conf: mpv.join("input.conf").to_string_lossy().to_string(),
        screenshot_dir: state.screenshot_dir().to_string_lossy().to_string(),
        log_dir: state.logs_dir().to_string_lossy().to_string(),
    }
}

pub fn empty_resume() -> ResumeMap {
    HashMap::new()
}

/// Small command-line splitter used for advanced "extra arguments" settings.
/// Supports double quotes and backslash-escaped quotes.
pub fn split_command_line(input: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut current = String::new();
    let mut chars = input.chars().peekable();
    let mut in_quotes = false;
    let mut has_token = false;
    while let Some(c) = chars.next() {
        match c {
            '"' => {
                in_quotes = !in_quotes;
                has_token = true;
            }
            '\\' if in_quotes && chars.peek() == Some(&'"') => {
                current.push('"');
                chars.next();
                has_token = true;
            }
            c if c.is_whitespace() && !in_quotes => {
                if has_token || !current.is_empty() {
                    out.push(std::mem::take(&mut current));
                    has_token = false;
                }
            }
            c => {
                current.push(c);
                has_token = true;
            }
        }
    }
    if has_token || !current.is_empty() {
        out.push(current);
    }
    out
}
