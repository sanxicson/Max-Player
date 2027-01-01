//! Tauri command surface consumed by the frontend.

use crate::engines::engine_infos;
use crate::library;
use crate::models::*;
use crate::player;
use crate::store::*;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;
use tauri::{AppHandle, Emitter, Manager};

const SUBTITLE_EXTS: &[&str] = &["srt", "ass", "ssa", "vtt", "sub", "sup", "smi", "lrc"];

/* ------------------------------------------------------------------ */
/* Bootstrap & app info                                                */
/* ------------------------------------------------------------------ */

#[tauri::command]
pub fn bootstrap(app: AppHandle) -> Bootstrap {
    let st = app.state::<AppState>();
    let settings = st.settings.lock().clone();
    let engines = engine_infos(&st.engines.lock());
    let playlists = st.playlists.lock().playlists.clone();
    let app_version = APP_VERSION.to_string();
    let data_dir = st.data_dir.clone();
    let out = Bootstrap {
        settings,
        library: player::decorate_library(&app),
        playlists,
        player: player::snapshot(&app),
        engines,
        app_version,
        data_dir: data_dir.to_string_lossy().to_string(),
        mpv_conf: crate::store::read_mpv_conf(&data_dir),
        mpv_input_conf: crate::store::read_mpv_input_conf(&data_dir),
        resume_count: player::resume_count(&app),
        os: format!("{} {}", std::env::consts::OS, std::env::consts::ARCH),
    };
    out
}

#[tauri::command]
pub fn get_engines(app: AppHandle) -> Vec<EngineInfo> {
    let st = app.state::<AppState>();
    let infos = {
        let reg = st.engines.lock();
        engine_infos(&reg)
    };
    infos
}

#[tauri::command]
pub fn get_library(app: AppHandle) -> Library {
    player::decorate_library(&app)
}

#[tauri::command]
pub fn get_playlists(app: AppHandle) -> Vec<Playlist> {
    let st = app.state::<AppState>();
    let list = st.playlists.lock().playlists.clone();
    list
}

#[tauri::command]
pub fn get_paths(app: AppHandle) -> PathsPayload {
    let st = app.state::<AppState>();
    paths_payload(&st)
}

/* ------------------------------------------------------------------ */
/* Native dialogs                                                      */
/* ------------------------------------------------------------------ */

fn path_strings(paths: Option<Vec<PathBuf>>) -> Vec<String> {
    paths
        .unwrap_or_default()
        .into_iter()
        .map(|p| p.to_string_lossy().to_string())
        .collect()
}

#[tauri::command]
pub async fn pick_files(kind: Option<String>) -> Vec<String> {
    let kind = kind.unwrap_or_else(|| "media".into());
    let dialog = rfd::FileDialog::new();
    let dialog = match kind.as_str() {
        "subtitle" => dialog.add_filter("Subtitles", SUBTITLE_EXTS),
        "video" => dialog.add_filter(
            "Video",
            &[
                "mkv", "mp4", "m4v", "mov", "avi", "wmv", "webm", "flv", "mpg", "mpeg", "m2ts",
                "ts", "3gp", "ogv", "vob",
            ],
        ),
        "audio" => dialog.add_filter(
            "Audio",
            &["mp3", "flac", "wav", "m4a", "aac", "ogg", "opus", "wma", "ape", "mka"],
        ),
        "playlist" => dialog.add_filter("Playlists", &["m3u", "m3u8", "pls"]),
        _ => dialog.add_filter(
            "Media files",
            &[
                "mkv", "mp4", "m4v", "mov", "avi", "wmv", "webm", "flv", "mpg", "mpeg", "m2ts",
                "ts", "3gp", "ogv", "vob", "mp3", "flac", "wav", "m4a", "aac", "ogg", "opus",
                "wma", "ape", "mka", "m3u", "m3u8",
            ],
        ),
    };
    path_strings(dialog.pick_files())
}

#[tauri::command]
pub async fn pick_folder() -> Option<String> {
    rfd::FileDialog::new()
        .pick_folder()
        .map(|p| p.to_string_lossy().to_string())
}

#[tauri::command]
pub async fn pick_save_path(default_name: Option<String>, kind: Option<String>) -> Option<String> {
    let kind = kind.unwrap_or_else(|| "text".into());
    let mut dialog = rfd::FileDialog::new().set_file_name(
        default_name.unwrap_or_else(|| "file.txt".into()),
    );
    if kind == "m3u" {
        dialog = dialog.add_filter("M3U playlist", &["m3u", "m3u8"]);
    }
    dialog
        .save_file()
        .map(|p| p.to_string_lossy().to_string())
}

/* ------------------------------------------------------------------ */
/* Library                                                             */
/* ------------------------------------------------------------------ */

#[tauri::command]
pub async fn rescan_library(app: AppHandle) -> Result<LibraryPayload, String> {
    library::scan_library(&app)
}

#[tauri::command]
pub async fn add_library_folders(app: AppHandle, paths: Vec<String>) -> Result<LibraryPayload, String> {
    library::add_library_folders(&app, paths)
}

#[tauri::command]
pub async fn remove_library_folder(app: AppHandle, folder: String) -> Result<LibraryPayload, String> {
    library::remove_library_folder(&app, &folder)
}

#[tauri::command]
pub fn toggle_favorite(app: AppHandle, id: String) -> Library {
    {
        let st = app.state::<AppState>();
        let mut lib = st.library.lock();
        if let Some(item) = lib.items.iter_mut().find(|i| i.id == id) {
            item.favorite = !item.favorite;
        }
        drop(lib);
        st.save_library();
    }
    let lib = player::decorate_library(&app);
    let _ = app.emit("library-updated", &lib);
    lib
}

#[tauri::command]
pub fn remove_from_library(app: AppHandle, id: String) -> Library {
    {
        let st = app.state::<AppState>();
        st.library.lock().items.retain(|i| i.id != id);
        st.save_library();
    }
    let lib = player::decorate_library(&app);
    let _ = app.emit("library-updated", &lib);
    lib
}

#[tauri::command]
pub fn forget_folder_items(app: AppHandle, folder: String) -> Library {
    library::forget_items_under(&app, &folder);
    player::decorate_library(&app)
}

/* ------------------------------------------------------------------ */
/* Shell integration                                                   */
/* ------------------------------------------------------------------ */

#[tauri::command]
pub fn reveal_in_explorer(path: String) -> Result<(), String> {
    if !Path::new(&path).exists() {
        return Err("The file or folder no longer exists.".into());
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        use std::process::Command;
        let mut cmd = Command::new("explorer.exe");
        cmd.raw_arg(format!("/select,\"{}\"", path.replace('"', "")));
        cmd.spawn().map_err(|e| format!("Could not open Explorer: {e}"))?;
    }
    Ok(())
}

#[tauri::command]
pub fn open_folder(path: String) -> Result<(), String> {
    if !Path::new(&path).exists() {
        return Err("The folder no longer exists.".into());
    }
    #[cfg(windows)]
    {
        use std::process::Command;
        Command::new("explorer.exe")
            .arg(&path)
            .spawn()
            .map_err(|e| format!("Could not open Explorer: {e}"))?;
    }
    Ok(())
}

/* ------------------------------------------------------------------ */
/* Player commands                                                     */
/* ------------------------------------------------------------------ */

#[tauri::command]
pub async fn play_paths(app: AppHandle, paths: Vec<String>, options: Option<PlayOptions>) -> Result<PlayerState, String> {
    player::play_paths(&app, paths, options.unwrap_or_default())
}

#[tauri::command]
pub async fn play_media(app: AppHandle, id: String) -> Result<PlayerState, String> {
    let path = {
        let st = app.state::<AppState>();
        let found = st
            .library
            .lock()
            .items
            .iter()
            .find(|i| i.id == id)
            .map(|i| i.path.clone());
        found
    }
    .ok_or_else(|| "That media item is no longer in the library.".to_string())?;
    player::play_paths(&app, vec![path], PlayOptions::default())
}

#[tauri::command]
pub async fn open_url(app: AppHandle, url: String) -> Result<PlayerState, String> {
    player::open_url(&app, &url)
}

#[tauri::command]
pub async fn open_disc(app: AppHandle, drive: String, disc_type: String) -> Result<PlayerState, String> {
    player::open_disc(&app, &drive, &disc_type)
}

#[tauri::command]
pub async fn open_screen_capture(app: AppHandle) -> Result<PlayerState, String> {
    player::open_screen_capture(&app)
}

#[tauri::command]
pub async fn stop_playback(app: AppHandle) -> PlayerState {
    player::stop_playback(&app)
}

#[tauri::command]
pub async fn toggle_pause(app: AppHandle) -> Result<PlayerState, String> {
    player::toggle_pause(&app)
}

#[tauri::command]
pub async fn set_paused(app: AppHandle, paused: bool) -> Result<PlayerState, String> {
    player::set_paused(&app, paused)
}

#[tauri::command]
pub async fn seek(app: AppHandle, seconds: f64, relative: Option<bool>) -> Result<PlayerState, String> {
    player::seek_to(&app, seconds, relative.unwrap_or(false))
}

#[tauri::command]
pub async fn set_volume(app: AppHandle, volume: f64) -> Result<PlayerState, String> {
    player::set_volume(&app, volume)
}

#[tauri::command]
pub async fn set_muted(app: AppHandle, muted: bool) -> Result<PlayerState, String> {
    player::set_muted(&app, muted)
}

#[tauri::command]
pub async fn set_rate(app: AppHandle, rate: f64) -> Result<PlayerState, String> {
    player::set_rate(&app, rate)
}

#[tauri::command]
pub async fn play_next(app: AppHandle) -> Result<PlayerState, String> {
    player::play_next(&app)
}

#[tauri::command]
pub async fn play_previous(app: AppHandle) -> Result<PlayerState, String> {
    player::play_previous(&app)
}

#[tauri::command]
pub fn set_shuffle(app: AppHandle, shuffle: bool) -> PlayerState {
    player::set_shuffle(&app, shuffle)
}

#[tauri::command]
pub fn set_repeat(app: AppHandle, mode: String) -> PlayerState {
    player::set_repeat(&app, &mode)
}

#[tauri::command]
pub async fn set_track(app: AppHandle, kind: String, id: Option<i64>) -> Result<PlayerState, String> {
    player::set_track(&app, &kind, id)
}

#[tauri::command]
pub async fn add_subtitle(app: AppHandle, path: String) -> Result<PlayerState, String> {
    player::add_subtitle(&app, &path)
}

#[tauri::command]
pub async fn set_delay(app: AppHandle, kind: String, seconds: f64) -> Result<PlayerState, String> {
    player::set_delay(&app, &kind, seconds)
}

#[tauri::command]
pub async fn set_aspect(app: AppHandle, aspect: String) -> Result<PlayerState, String> {
    player::set_aspect(&app, &aspect)
}

#[tauri::command]
pub async fn goto_chapter(app: AppHandle, index: usize) -> Result<PlayerState, String> {
    player::goto_chapter(&app, index)
}

#[tauri::command]
pub async fn step_chapter(app: AppHandle, forward: bool) -> Result<PlayerState, String> {
    player::step_chapter(&app, forward)
}

#[tauri::command]
pub async fn set_ab_loop(app: AppHandle, a: Option<f64>, b: Option<f64>) -> Result<PlayerState, String> {
    player::set_ab_loop(&app, a, b)
}

#[tauri::command]
pub async fn frame_step(app: AppHandle, forward: bool) -> Result<PlayerState, String> {
    player::frame_step(&app, forward)
}

#[tauri::command]
pub async fn screenshot(app: AppHandle) -> Result<String, String> {
    player::screenshot(&app)
}

#[tauri::command]
pub async fn set_fullscreen(app: AppHandle, fullscreen: bool) -> Result<PlayerState, String> {
    player::set_fullscreen(&app, fullscreen)
}

#[tauri::command]
pub async fn set_always_on_top(app: AppHandle, on_top: bool) -> Result<PlayerState, String> {
    player::set_always_on_top(&app, on_top)
}

/* ------------------------------------------------------------------ */
/* Queue commands                                                      */
/* ------------------------------------------------------------------ */

fn queue_payload(app: &AppHandle) -> PlayerState {
    player::emit(app);
    player::snapshot(app)
}

#[tauri::command]
pub async fn queue_add(app: AppHandle, paths: Vec<String>, options: Option<QueueAddOptions>) -> PlayerState {
    let opts = options.unwrap_or_default();
    let items: Vec<QueueItem> = paths.iter().map(|p| player::make_queue_item(&app, p)).collect();
    {
        let st = app.state::<AppState>();
        let mut rt = st.runtime.lock();
        if opts.next {
            if let Some(cur) = rt.state.queue_index {
                let at = (cur + 1).min(rt.state.queue.len());
                for (offset, item) in items.into_iter().enumerate() {
                    rt.state.queue.insert(at + offset, item);
                }
            } else {
                rt.state.queue.extend(items);
            }
        } else {
            rt.state.queue.extend(items);
        }
    }
    queue_payload(&app)
}

#[tauri::command]
pub async fn queue_remove(app: AppHandle, index: usize) -> Result<PlayerState, String> {
    let mut restart: Option<usize> = None;
    let mut stop = false;
    {
        let st = app.state::<AppState>();
        let mut rt = st.runtime.lock();
        if index >= rt.state.queue.len() {
            return Ok(rt.state.clone());
        }
        let current = rt.state.queue_index;
        rt.state.queue.remove(index);
        match current {
            Some(cur) if cur == index => {
                if rt.state.queue.is_empty() {
                    rt.state.queue_index = None;
                    stop = true;
                } else {
                    let next = index.min(rt.state.queue.len() - 1);
                    rt.state.queue_index = Some(next);
                    restart = Some(next);
                }
            }
            Some(cur) if index < cur => {
                rt.state.queue_index = Some(cur - 1);
            }
            _ => {}
        }
    }
    if stop {
        player::stop_playback(&app);
    } else if let Some(idx) = restart {
        return player::start_queue_index(&app, idx, None, None, false, None);
    }
    Ok(queue_payload(&app))
}

#[tauri::command]
pub async fn queue_move(app: AppHandle, from: usize, to: usize) -> PlayerState {
    {
        let st = app.state::<AppState>();
        let mut rt = st.runtime.lock();
        let len = rt.state.queue.len();
        if from < len && to < len && from != to {
            let item = rt.state.queue.remove(from);
            rt.state.queue.insert(to, item);
            if let Some(cur) = rt.state.queue_index {
                rt.state.queue_index = Some(if cur == from {
                    to
                } else if from < cur && to >= cur {
                    cur - 1
                } else if from > cur && to <= cur {
                    cur + 1
                } else {
                    cur
                });
            }
        }
    }
    queue_payload(&app)
}

#[tauri::command]
pub async fn queue_clear(app: AppHandle) -> PlayerState {
    {
        let st = app.state::<AppState>();
        let mut rt = st.runtime.lock();
        if let Some(cur) = rt.state.queue_index {
            if let Some(item) = rt.state.queue.get(cur).cloned() {
                rt.state.queue = vec![item];
                rt.state.queue_index = Some(0);
            }
        } else {
            rt.state.queue.clear();
        }
    }
    queue_payload(&app)
}

#[tauri::command]
pub async fn queue_play_index(app: AppHandle, index: usize) -> Result<PlayerState, String> {
    player::start_queue_index(&app, index, None, None, false, None)
}

/* ------------------------------------------------------------------ */
/* Playlists                                                           */
/* ------------------------------------------------------------------ */

fn playlists_result(app: &AppHandle) -> Vec<Playlist> {
    let st = app.state::<AppState>();
    let list = st.playlists.lock().playlists.clone();
    let _ = app.emit("playlists-updated", &list);
    list
}

fn playlist_id(name: &str) -> String {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    format!("pl_{}", hash_id(&format!("{nanos}-{name}")))
}

#[tauri::command]
pub fn create_playlist(app: AppHandle, name: String, paths: Option<Vec<String>>) -> Vec<Playlist> {
    let name = name.trim().to_string();
    let name = if name.is_empty() { "New playlist".into() } else { name };
    let now = now_ts();
    {
        let st = app.state::<AppState>();
        let mut file = st.playlists.lock();
        if let Some(existing) = file.playlists.iter().find(|p| p.name.eq_ignore_ascii_case(&name)) {
            let id = existing.id.clone();
            drop(file);
            return add_to_playlist(app, id, paths.unwrap_or_default());
        }
        file.playlists.push(Playlist {
            id: playlist_id(&name),
            name,
            items: paths.unwrap_or_default(),
            created_at: now,
            updated_at: now,
        });
        drop(file);
        st.save_playlists();
    }
    playlists_result(&app)
}

#[tauri::command]
pub fn rename_playlist(app: AppHandle, id: String, name: String) -> Vec<Playlist> {
    let name = name.trim().to_string();
    if !name.is_empty() {
        let st = app.state::<AppState>();
        let mut file = st.playlists.lock();
        if let Some(p) = file.playlists.iter_mut().find(|p| p.id == id) {
            p.name = name;
            p.updated_at = now_ts();
        }
        drop(file);
        st.save_playlists();
    }
    playlists_result(&app)
}

#[tauri::command]
pub fn delete_playlist(app: AppHandle, id: String) -> Vec<Playlist> {
    {
        let st = app.state::<AppState>();
        st.playlists.lock().playlists.retain(|p| p.id != id);
        st.save_playlists();
    }
    playlists_result(&app)
}

#[tauri::command]
pub fn add_to_playlist(app: AppHandle, id: String, paths: Vec<String>) -> Vec<Playlist> {
    {
        let st = app.state::<AppState>();
        let mut file = st.playlists.lock();
        if let Some(p) = file.playlists.iter_mut().find(|p| p.id == id) {
            for path in paths {
                if !path.is_empty() && !p.items.iter().any(|i| i.eq_ignore_ascii_case(&path)) {
                    p.items.push(path);
                }
            }
            p.updated_at = now_ts();
        }
        drop(file);
        st.save_playlists();
    }
    playlists_result(&app)
}

#[tauri::command]
pub fn remove_from_playlist(app: AppHandle, id: String, path: String) -> Vec<Playlist> {
    {
        let st = app.state::<AppState>();
        let mut file = st.playlists.lock();
        if let Some(p) = file.playlists.iter_mut().find(|p| p.id == id) {
            p.items.retain(|i| !i.eq_ignore_ascii_case(&path));
            p.updated_at = now_ts();
        }
        drop(file);
        st.save_playlists();
    }
    playlists_result(&app)
}

#[tauri::command]
pub fn reorder_playlist(app: AppHandle, id: String, from: usize, to: usize) -> Vec<Playlist> {
    {
        let st = app.state::<AppState>();
        let mut file = st.playlists.lock();
        if let Some(p) = file.playlists.iter_mut().find(|p| p.id == id) {
            if from < p.items.len() && to < p.items.len() && from != to {
                let item = p.items.remove(from);
                p.items.insert(to, item);
                p.updated_at = now_ts();
            }
        }
        drop(file);
        st.save_playlists();
    }
    playlists_result(&app)
}

fn parse_m3u(text: &str, base_dir: Option<&Path>) -> Vec<String> {
    let mut out = Vec::new();
    for raw in text.lines() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if line.contains("://") || Path::new(line).is_absolute() {
            out.push(line.to_string());
        } else if let Some(base) = base_dir {
            out.push(base.join(line).to_string_lossy().to_string());
        } else {
            out.push(line.to_string());
        }
    }
    out
}

#[tauri::command]
pub async fn import_playlist(app: AppHandle, path: String) -> Result<Vec<Playlist>, String> {
    let p = PathBuf::from(&path);
    let ext = p
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_lowercase();
    if ext != "m3u" && ext != "m3u8" {
        return Err("Only .m3u and .m3u8 playlists can be imported.".into());
    }
    let text = fs::read_to_string(&p).map_err(|e| format!("Could not read playlist: {e}"))?;
    let items = parse_m3u(&text, p.parent());
    if items.is_empty() {
        return Err("The playlist contains no playable entries.".into());
    }
    let name = p
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("Imported playlist")
        .to_string();
    let now = now_ts();
    {
        let st = app.state::<AppState>();
        let mut file = st.playlists.lock();
        file.playlists.push(Playlist {
            id: playlist_id(&name),
            name,
            items,
            created_at: now,
            updated_at: now,
        });
        drop(file);
        st.save_playlists();
    }
    Ok(playlists_result(&app))
}

#[tauri::command]
pub async fn export_playlist(app: AppHandle, id: String, path: String) -> Result<(), String> {
    let items = {
        let st = app.state::<AppState>();
        let found = st
            .playlists
            .lock()
            .playlists
            .iter()
            .find(|p| p.id == id)
            .map(|p| p.items.clone());
        found
    }
    .ok_or_else(|| "Playlist not found.".to_string())?;
    let mut text = String::from("#EXTM3U\n");
    for item in items {
        text.push_str(&item);
        text.push('\n');
    }
    fs::write(&path, text).map_err(|e| format!("Could not write playlist: {e}"))
}

/* ------------------------------------------------------------------ */
/* Settings                                                            */
/* ------------------------------------------------------------------ */

fn sanitize_settings(mut s: Settings) -> Settings {
    s.theme = match s.theme.as_str() {
        "light" | "dark" | "system" => s.theme,
        _ => "dark".into(),
    };
    s.engine_preference = match s.engine_preference.as_str() {
        "auto" | "mpv" | "vlc" => s.engine_preference,
        _ => "auto".into(),
    };
    s.hwdec = match s.hwdec.as_str() {
        "auto-safe" | "auto" | "auto-copy" | "d3d11va" | "d3d11va-copy" | "dxva2" | "dxva2-copy" | "none" => {
            s.hwdec
        }
        _ => "auto-safe".into(),
    };
    s.gpu_api = match s.gpu_api.as_str() {
        "auto" | "d3d11" | "vulkan" => s.gpu_api,
        _ => "auto".into(),
    };
    if !(s.accent.starts_with('#') && (s.accent.len() == 7 || s.accent.len() == 4)) {
        s.accent = "#7c5cff".into();
    }
    s.accent = s
        .accent
        .chars()
        .filter(|c| c.is_ascii_hexdigit() || *c == '#')
        .collect();
    s.volume = if s.volume.is_finite() { s.volume.clamp(0.0, 150.0) } else { 80.0 };
    s.playback_speed = if s.playback_speed.is_finite() {
        s.playback_speed.clamp(0.25, 4.0)
    } else {
        1.0
    };
    s.resume_min_secs = s.resume_min_secs.clamp(0.0, 600.0);
    s.resume_end_margin = s.resume_end_margin.clamp(0.5, 0.999);
    s.subtitle_font_size = s.subtitle_font_size.clamp(16, 120);
    s.subtitle_language = s.subtitle_language.trim().to_string();
    s.recent_streams.truncate(12);
    s.extra_mpv_args = s
        .extra_mpv_args
        .into_iter()
        .map(|a| a.trim().to_string())
        .filter(|a| !a.is_empty())
        .collect();
    s.extra_vlc_args = s
        .extra_vlc_args
        .into_iter()
        .map(|a| a.trim().to_string())
        .filter(|a| !a.is_empty())
        .collect();
    s.seek_step_secs = s.seek_step_secs.clamp(1.0, 120.0);
    s
}

#[tauri::command]
pub async fn update_settings(app: AppHandle, settings: Settings) -> Settings {
    let clean = sanitize_settings(settings);
    {
        let st = app.state::<AppState>();
        *st.settings.lock() = clean.clone();
        st.save_settings();
    }
    player::apply_settings_live(&app);
    let _ = app.emit("settings-updated", &clean);
    clean
}

#[tauri::command]
pub fn get_settings(app: AppHandle) -> Settings {
    let st = app.state::<AppState>();
    let settings = st.settings.lock().clone();
    settings
}

#[tauri::command]
pub fn read_mpv_conf(app: AppHandle) -> String {
    let st = app.state::<AppState>();
    crate::store::read_mpv_conf(&st.data_dir)
}

#[tauri::command]
pub fn write_mpv_conf(app: AppHandle, content: String) -> Result<String, String> {
    let st = app.state::<AppState>();
    fs::create_dir_all(st.mpv_dir()).map_err(|e| e.to_string())?;
    let path = st.mpv_dir().join("mpv.conf");
    fs::write(&path, content).map_err(|e| format!("Could not save mpv.conf: {e}"))?;
    Ok(path.to_string_lossy().to_string())
}

#[tauri::command]
pub fn read_mpv_input_conf(app: AppHandle) -> String {
    let st = app.state::<AppState>();
    crate::store::read_mpv_input_conf(&st.data_dir)
}

#[tauri::command]
pub fn write_mpv_input_conf(app: AppHandle, content: String) -> Result<String, String> {
    let st = app.state::<AppState>();
    fs::create_dir_all(st.mpv_dir()).map_err(|e| e.to_string())?;
    let path = st.mpv_dir().join("input.conf");
    fs::write(&path, content).map_err(|e| format!("Could not save input.conf: {e}"))?;
    Ok(path.to_string_lossy().to_string())
}

#[tauri::command]
pub fn reset_mpv_conf(app: AppHandle) -> Result<(), String> {
    let st = app.state::<AppState>();
    fs::create_dir_all(st.mpv_dir()).map_err(|e| e.to_string())?;
    fs::write(st.mpv_dir().join("mpv.conf"), DEFAULT_MPV_CONF).map_err(|e| e.to_string())?;
    fs::write(st.mpv_dir().join("input.conf"), DEFAULT_MPV_INPUT_CONF).map_err(|e| e.to_string())?;
    Ok(())
}

/* ------------------------------------------------------------------ */
/* Window controls                                                     */
/* ------------------------------------------------------------------ */

#[tauri::command]
pub async fn window_action(app: AppHandle, action: String) -> Result<(), String> {
    let Some(win) = app.get_webview_window("main") else {
        return Ok(());
    };
    match action.as_str() {
        "minimize" => win.minimize().map_err(|e| e.to_string()),
        "maximize" => {
            if win.is_maximized().unwrap_or(false) {
                win.unmaximize().map_err(|e| e.to_string())
            } else {
                win.maximize().map_err(|e| e.to_string())
            }
        }
        "close" => win.close().map_err(|e| e.to_string()),
        _ => Ok(()),
    }
}

#[tauri::command]
pub fn window_is_maximized(app: AppHandle) -> bool {
    app.get_webview_window("main")
        .and_then(|w| w.is_maximized().ok())
        .unwrap_or(false)
}

#[tauri::command]
pub fn window_is_fullscreen(app: AppHandle) -> bool {
    app.get_webview_window("main")
        .and_then(|w| w.is_fullscreen().ok())
        .unwrap_or(false)
}

/// Called by the frontend once the DOM is ready so the window never flashes
/// unstyled content on start-up.
#[tauri::command]
pub fn frontend_ready(app: AppHandle) {
    if let Some(win) = app.get_webview_window("main") {
        let _ = win.show();
    }
}

/* ------------------------------------------------------------------ */
/* App shutdown                                                        */
/* ------------------------------------------------------------------ */

pub fn cleanup(app: &AppHandle) {
    let st = app.state::<AppState>();
    if st.shutting_down.swap(true, Ordering::SeqCst) {
        return;
    }
    {
        let mut rt = st.runtime.lock();
        let _ = crate::player::stop_playback_inner(app, &mut rt);
    }
    let mpv = st.mpv.lock().take();
    if let Some(h) = mpv {
        h.shutdown();
    }
    let vlc = st.vlc.lock().take();
    if let Some(h) = vlc {
        h.stop();
        h.shutdown();
    }
}
