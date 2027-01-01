use crate::models::{EngineInfo, QueueItem};
use crate::store::{EngineBinary, EngineRegistry};
use std::path::{Path, PathBuf};
use std::process::Command;

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

fn env_path(name: &str) -> Option<PathBuf> {
    std::env::var_os(name)
        .map(PathBuf::from)
        .filter(|p| p.is_file())
}

fn first_file(candidates: &[(PathBuf, bool)]) -> Option<(PathBuf, bool)> {
    candidates
        .iter()
        .find(|(p, _)| p.is_file())
        .map(|(p, bundled)| (p.clone(), *bundled))
}

fn dev_resource_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("resources")
}

fn common_mpv_paths() -> Vec<PathBuf> {
    let mut v = Vec::new();
    if let Ok(pf) = std::env::var("ProgramFiles") {
        v.push(PathBuf::from(&pf).join("mpv").join("mpv.exe"));
    }
    if let Ok(pf86) = std::env::var("ProgramFiles(x86)") {
        v.push(PathBuf::from(&pf86).join("mpv").join("mpv.exe"));
    }
    if let Ok(local) = std::env::var("LOCALAPPDATA") {
        v.push(PathBuf::from(&local).join("Programs").join("mpv").join("mpv.exe"));
        v.push(PathBuf::from(&local).join("Microsoft").join("WinGet").join("Links").join("mpv.exe"));
    }
    if let Ok(home) = std::env::var("USERPROFILE") {
        v.push(PathBuf::from(&home).join("scoop").join("shims").join("mpv.exe"));
        v.push(PathBuf::from(&home).join("scoop").join("apps").join("mpv").join("current").join("mpv.exe"));
    }
    v.push(PathBuf::from(r"C:\ProgramData\chocolatey\bin\mpv.exe"));
    v
}

fn common_vlc_paths() -> Vec<PathBuf> {
    let mut v = Vec::new();
    if let Ok(pf) = std::env::var("ProgramFiles") {
        v.push(PathBuf::from(&pf).join("VideoLAN").join("VLC").join("vlc.exe"));
    }
    if let Ok(pf86) = std::env::var("ProgramFiles(x86)") {
        v.push(PathBuf::from(&pf86).join("VideoLAN").join("VLC").join("vlc.exe"));
    }
    v.push(PathBuf::from(r"C:\Program Files\VideoLAN\VLC\vlc.exe"));
    v.push(PathBuf::from(r"C:\Program Files (x86)\VideoLAN\VLC\vlc.exe"));
    v
}

fn find_on_path(names: &[&str]) -> Option<PathBuf> {
    let path = std::env::var_os("PATH")?;
    for dir in std::env::split_paths(&path) {
        for name in names {
            let p = dir.join(name);
            if p.is_file() {
                return Some(p);
            }
        }
    }
    None
}

fn locate_mpv(resource_dir: &Path) -> Option<(PathBuf, bool)> {
    if let Some(p) = env_path("MAXPLAYER_MPV") {
        return Some((p, false));
    }
    let exe_dir = std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(Path::to_path_buf))
        .unwrap_or_default();
    let mut cands: Vec<(PathBuf, bool)> = vec![
        (exe_dir.join("engines").join("mpv").join("mpv.exe"), true),
        (resource_dir.join("engines").join("mpv").join("mpv.exe"), true),
        (resource_dir.join("resources").join("engines").join("mpv").join("mpv.exe"), true),
        (dev_resource_dir().join("engines").join("mpv").join("mpv.exe"), true),
    ];
    if let Ok(cwd) = std::env::current_dir() {
        cands.push((cwd.join("engines").join("mpv").join("mpv.exe"), true));
    }
    if let Some(p) = find_on_path(&["mpv.exe", "mpv.com"]) {
        cands.push((p, false));
    }
    for p in common_mpv_paths() {
        cands.push((p, false));
    }
    first_file(&cands)
}

fn locate_vlc(resource_dir: &Path) -> Option<(PathBuf, bool)> {
    if let Some(p) = env_path("MAXPLAYER_VLC") {
        return Some((p, false));
    }
    let exe_dir = std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(Path::to_path_buf))
        .unwrap_or_default();
    let mut cands: Vec<(PathBuf, bool)> = vec![
        (exe_dir.join("engines").join("vlc").join("vlc.exe"), true),
        (resource_dir.join("engines").join("vlc").join("vlc.exe"), true),
        (resource_dir.join("resources").join("engines").join("vlc").join("vlc.exe"), true),
        (dev_resource_dir().join("engines").join("vlc").join("vlc.exe"), true),
    ];
    if let Ok(cwd) = std::env::current_dir() {
        cands.push((cwd.join("engines").join("vlc").join("vlc.exe"), true));
    }
    if let Some(p) = find_on_path(&["vlc.exe"]) {
        cands.push((p, false));
    }
    for p in common_vlc_paths() {
        cands.push((p, false));
    }
    first_file(&cands)
}

fn mpv_version(exe: &Path) -> String {
    // mpv.com is the console wrapper shipped next to mpv.exe and prints the
    // version synchronously. Fall back to the GUI binary if it is missing.
    let console = exe.with_file_name("mpv.com");
    let bin = if console.is_file() { console } else { exe.to_path_buf() };
    let mut cmd = Command::new(bin);
    cmd.arg("--version");
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    match cmd.output() {
        Ok(out) => {
            let text = if out.stdout.is_empty() {
                String::from_utf8_lossy(&out.stderr).to_string()
            } else {
                String::from_utf8_lossy(&out.stdout).to_string()
            };
            text.lines()
                .find(|l| l.to_lowercase().starts_with("mpv "))
                .map(|l| l.trim().to_string())
                .unwrap_or_else(|| "mpv (version unknown)".into())
        }
        Err(_) => "mpv (version unknown)".into(),
    }
}

fn vlc_version(exe: &Path, bundled: bool) -> String {
    // vlc.exe is a GUI-subsystem binary and opens a window for --version on
    // Windows, so avoid launching it during engine detection.
    if bundled {
        "VLC 3.0.24".into()
    } else {
        // Try to infer the version from a versioned install folder name.
        exe.parent()
            .and_then(|p| p.file_name())
            .and_then(|n| n.to_str())
            .filter(|n| n.chars().next().map(|c| c.is_ascii_digit()).unwrap_or(false))
            .map(|n| format!("VLC {n}"))
            .unwrap_or_else(|| "VLC (installed)".into())
    }
}

pub fn detect_engines(resource_dir: &Path) -> EngineRegistry {
    let mpv = locate_mpv(resource_dir).map(|(exe, bundled)| EngineBinary {
        version: mpv_version(&exe),
        exe,
        bundled,
    });
    let vlc = locate_vlc(resource_dir).map(|(exe, bundled)| EngineBinary {
        version: vlc_version(&exe, bundled),
        exe,
        bundled,
    });
    EngineRegistry { mpv, vlc }
}

pub fn engine_infos(reg: &EngineRegistry) -> Vec<EngineInfo> {
    vec![
        EngineInfo {
            id: "mpv".into(),
            name: "mpv".into(),
            available: reg.mpv.is_some(),
            version: reg.mpv.as_ref().map(|e| e.version.clone()),
            path: reg.mpv.as_ref().map(|e| e.exe.to_string_lossy().to_string()),
            bundled: reg.mpv.as_ref().map(|e| e.bundled).unwrap_or(false),
            role: "primary".into(),
            description: "Primary engine. libplacebo video output, FFmpeg decoding, broad format and subtitle support, GPU shaders and scripting.".into(),
        },
        EngineInfo {
            id: "vlc".into(),
            name: "VLC".into(),
            available: reg.vlc.is_some(),
            version: reg.vlc.as_ref().map(|e| e.version.clone()),
            path: reg.vlc.as_ref().map(|e| e.exe.to_string_lossy().to_string()),
            bundled: reg.vlc.as_ref().map(|e| e.bundled).unwrap_or(false),
            role: "fallback".into(),
            description: "Automatic fallback engine. Used when mpv cannot start, cannot open the media, or crashes during playback.".into(),
        },
    ]
}

/// Convert a local Windows path into a `file:///` URI for VLC's HTTP API.
/// VLC's `in_play` is unreliable with bare forward-slash paths, while mpv
/// accepts both native paths and URIs.
#[cfg(windows)]
pub(crate) fn path_to_file_uri(path: &str) -> String {
    let normalized = path.replace('\\', "/");
    let mut uri = String::with_capacity(normalized.len() + 12);
    uri.push_str("file:///");
    for byte in normalized.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'/' | b':' | b'-' | b'_'
            | b'.' | b'~' => uri.push(byte as char),
            _ => uri.push_str(&format!("%{byte:02X}")),
        }
    }
    uri
}

#[cfg(not(windows))]
pub(crate) fn path_to_file_uri(path: &str) -> String {
    format!("file://{path}")
}

/// Convert a queue item into the input string understood by the given engine.
pub fn engine_input(item: &QueueItem, engine: &str) -> String {
    if engine == "vlc" {
        match item.source.as_str() {
            "bluray" => item.path.replacen("bd://", "bluray://", 1),
            "screen" => "screen://".to_string(),
            "local" if !item.path.contains("://") => path_to_file_uri(&item.path),
            _ => item.path.clone(),
        }
    } else {
        match item.source.as_str() {
            // mpv's screen capture uses the lavfi/gdigrab input.
            "screen" => "av://gdigrab:desktop?framerate=30".to_string(),
            _ => item.path.clone(),
        }
    }
}
