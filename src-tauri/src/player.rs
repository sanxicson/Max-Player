//! Unified playback orchestration for the mpv primary engine and the VLC
//! fallback engine. All UI commands funnel through this module.

use crate::engines::engine_input;
use crate::models::*;
use crate::mpv::{MpvHandle, MpvSpawnOptions, OBSERVED_PROPERTIES};
use crate::store::*;
use crate::vlc::{VlcHandle, VlcSpawnOptions, VlcStatus};
use crate::win;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, Manager};

const AUDIO_EXTS: &[&str] = &[
    "mp3", "flac", "wav", "m4a", "aac", "ogg", "opus", "wma", "ape", "mka", "alac", "aiff",
    "aif", "m4b", "mid", "midi", "ac3", "dts",
];
const VIDEO_EXTS: &[&str] = &[
    "mkv", "mp4", "m4v", "mov", "avi", "wmv", "webm", "flv", "mpg", "mpeg", "m2ts", "mts", "ts",
    "3gp", "3g2", "ogv", "vob", "rm", "rmvb", "asf", "divx", "f4v", "mxf", "wtv", "dvr-ms",
];

/* ------------------------------------------------------------------ */
/* Snapshots & events                                                  */
/* ------------------------------------------------------------------ */

pub fn snapshot(app: &AppHandle) -> PlayerState {
    app.state::<AppState>().runtime.lock().state.clone()
}

pub fn emit(app: &AppHandle) {
    let state = snapshot(app);
    let _ = app.emit("player-state", &state);
}

fn emit_with_notice(app: &AppHandle, message: &str, fallback: bool) {
    if fallback {
        let state = snapshot(app);
        let _ = app.emit("player-state", &state);
        let _ = app.emit("player-fallback", message);
    }
}

/* ------------------------------------------------------------------ */
/* Queue item helpers                                                  */
/* ------------------------------------------------------------------ */

pub fn kind_for_path(path: &str) -> String {
    if is_remote(path) {
        return "stream".into();
    }
    let ext = Path::new(path)
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_lowercase();
    if AUDIO_EXTS.contains(&ext.as_str()) {
        "audio".into()
    } else {
        "video".into()
    }
}

pub fn is_video_ext(ext: &str) -> bool {
    VIDEO_EXTS.contains(&ext.to_lowercase().as_str())
}

pub fn is_audio_ext(ext: &str) -> bool {
    AUDIO_EXTS.contains(&ext.to_lowercase().as_str())
}

fn is_remote(path: &str) -> bool {
    let lower = path.to_lowercase();
    ["http://", "https://", "rtsp://", "rtmp://", "rtmps://", "udp://", "tcp://", "mms://", "mmsh://", "ftp://", "sftp://", "smb://", "srt://"]
        .iter()
        .any(|p| lower.starts_with(p))
}

fn pretty_title_from_path(path: &str) -> String {
    if is_remote(path) {
        return path.to_string();
    }
    Path::new(path)
        .file_stem()
        .and_then(|s| s.to_str())
        .map(|s| s.to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| path.to_string())
}

/// Build a queue item for any supported path, URL or MRL, enriching it from
/// the library when possible.
pub fn make_queue_item(app: &AppHandle, path: &str) -> QueueItem {
    let path = path.trim().to_string();
    let lower = path.to_lowercase();

    if lower.starts_with("dvd://") {
        return QueueItem {
            title: "DVD video".into(),
            kind: "video".into(),
            source: "dvd".into(),
            path,
            ..QueueItem::default()
        };
    }
    if lower.starts_with("bd://") || lower.starts_with("bluray://") {
        return QueueItem {
            title: "Blu-ray video".into(),
            kind: "video".into(),
            source: "bluray".into(),
            path,
            ..QueueItem::default()
        };
    }
    if lower == "screen://" {
        return QueueItem {
            title: "Screen capture".into(),
            kind: "video".into(),
            source: "screen".into(),
            path,
            ..QueueItem::default()
        };
    }
    if is_remote(&path) {
        return QueueItem {
            title: path.clone(),
            kind: "stream".into(),
            source: "url".into(),
            path,
            ..QueueItem::default()
        };
    }

    let st = app.state::<AppState>();
    let lib = st.library.lock();
    if let Some(item) = lib
        .items
        .iter()
        .find(|i| i.path.eq_ignore_ascii_case(&path))
    {
        return QueueItem {
            path: item.path.clone(),
            title: item.title.clone(),
            kind: item.kind.clone(),
            source: "local".into(),
            media_id: Some(item.id.clone()),
            duration: item.duration,
            artist: item.artist.clone(),
            album: item.album.clone(),
            cover: item.cover.clone(),
        };
    }
    let kind = kind_for_path(&path);
    QueueItem {
        title: pretty_title_from_path(&path),
        path,
        kind,
        source: "local".into(),
        ..QueueItem::default()
    }
}

/* ------------------------------------------------------------------ */
/* Resume bookkeeping                                                  */
/* ------------------------------------------------------------------ */

fn resume_position_for(app: &AppHandle, item: &QueueItem) -> Option<f64> {
    if item.source != "local" {
        return None;
    }
    let st = app.state::<AppState>();
    let settings = st.settings.lock().clone();
    if !settings.remember_position {
        return None;
    }
    let entry = st.resume.lock().get(&item.path.to_lowercase()).cloned()?;
    if entry.position < settings.resume_min_secs.max(3.0) {
        return None;
    }
    if entry.duration > 0.0 && entry.position >= entry.duration * settings.resume_end_margin {
        return None;
    }
    Some(entry.position)
}

/// Persist progress for the current item. Must be called with the runtime lock
/// held; the item fields in `rt.state` describe what is currently playing.
fn store_resume_locked(app: &AppHandle, rt: &mut PlayerRuntime) {
    let st = app.state::<AppState>();
    let settings = st.settings.lock().clone();
    if !settings.remember_position {
        return;
    }
    let key = rt.state.path.to_lowercase();
    if key.is_empty() || rt.state.kind == "stream" || rt.state.kind == "disc" {
        return;
    }
    if !matches!(rt.state.status.as_str(), "playing" | "paused" | "buffering") {
        return;
    }
    let pos = rt.state.position;
    let dur = rt.state.duration;
    if rt.state.kind != "video" {
        return;
    }
    if pos < settings.resume_min_secs.max(3.0) {
        return;
    }
    if dur > 0.0 && pos >= dur * settings.resume_end_margin {
        remove_resume_locked(app, rt);
        return;
    }
    {
        let mut resume = st.resume.lock();
        resume.insert(
            key.clone(),
            ResumeEntry {
                position: pos,
                duration: dur,
                updated_at: now_ts(),
            },
        );
    }
    if let Some(id) = &rt.state.media_id {
        let mut lib = st.library.lock();
        if let Some(item) = lib.items.iter_mut().find(|i| &i.id == id) {
            item.resume = Some(pos);
        }
    }
    st.save_resume();
}

fn remove_resume_locked(app: &AppHandle, rt: &mut PlayerRuntime) {
    let st = app.state::<AppState>();
    let key = rt.state.path.to_lowercase();
    if key.is_empty() {
        return;
    }
    let removed = st.resume.lock().remove(&key).is_some();
    if let Some(id) = &rt.state.media_id {
        let mut lib = st.library.lock();
        if let Some(item) = lib.items.iter_mut().find(|i| &i.id == id) {
            item.resume = None;
        }
    }
    if removed {
        st.save_resume();
    }
}

pub fn resume_count(app: &AppHandle) -> usize {
    app.state::<AppState>().resume.lock().len()
}

pub fn decorate_library(app: &AppHandle) -> Library {
    let st = app.state::<AppState>();
    let resume = st.resume.lock().clone();
    let mut lib = st.library.lock().clone();
    for item in &mut lib.items {
        item.resume = resume
            .get(&item.path.to_lowercase())
            .map(|r| r.position);
    }
    lib
}

/* ------------------------------------------------------------------ */
/* Native visibility                                                   */
/* ------------------------------------------------------------------ */

fn apply_native_visibility(app: &AppHandle) {
    let st = app.state::<AppState>();
    let hwnd = st.hwnd.load(Ordering::SeqCst);
    let pid = {
        let rt = st.runtime.lock();
        if !rt.state.embedded {
            return;
        }
        match rt.state.engine.as_str() {
            "mpv" => match rt.active_mpv_id {
                Some(id) => st.mpv.lock().as_ref().filter(|h| h.id == id).map(|h| h.pid),
                None => None,
            },
            "vlc" => match rt.active_vlc_id {
                Some(id) => st.vlc.lock().as_ref().filter(|h| h.id == id).map(|h| h.pid),
                None => None,
            },
            _ => None,
        }
    };
    let visible = {
        let rt = st.runtime.lock();
        let active_status = matches!(
            rt.state.status.as_str(),
            "loading" | "playing" | "paused" | "buffering"
        );
        rt.state.embedded && active_status && rt.state.kind != "audio"
    };
    if let Some(pid) = pid {
        win::set_engine_windows(hwnd, pid, visible);
    }
}

fn spawn_visibility_loop(app: AppHandle, engine: &'static str, id: u64) {
    thread::spawn(move || {
        for _ in 0..18 {
            thread::sleep(Duration::from_millis(150));
            let active = {
                let st = app.state::<AppState>();
                let rt = st.runtime.lock();
                match engine {
                    "mpv" => rt.active_mpv_id == Some(id),
                    _ => rt.active_vlc_id == Some(id),
                }
            };
            if !active {
                break;
            }
            apply_native_visibility(&app);
        }
    });
}

/* ------------------------------------------------------------------ */
/* Engine lifecycle                                                    */
/* ------------------------------------------------------------------ */

fn shutdown_mpv(app: &AppHandle) {
    let st = app.state::<AppState>();
    let handle = st.mpv.lock().take();
    if let Some(h) = handle {
        h.shutdown();
    }
    st.runtime.lock().active_mpv_id = None;
}

fn shutdown_vlc(app: &AppHandle) {
    let st = app.state::<AppState>();
    let handle = st.vlc.lock().take();
    if let Some(h) = handle {
        h.stop();
        h.shutdown();
    }
    let mut rt = st.runtime.lock();
    rt.active_vlc_id = None;
    rt.vlc_has_started = false;
}

/// Activate a queue index. `force_engine` is used for automatic fallback and
/// for the user's explicit "VLC only" preference.
pub fn start_queue_index(
    app: &AppHandle,
    index: usize,
    start_pos: Option<f64>,
    force_engine: Option<&str>,
    fallback_active: bool,
    notice: Option<String>,
) -> Result<PlayerState, String> {
    let st = app.state::<AppState>();
    let item = {
        let rt = st.runtime.lock();
        rt.state.queue.get(index).cloned()
    }
    .ok_or_else(|| "The queue is empty".to_string())?;

    // Local files that vanished should fail fast and clearly.
    if item.source == "local" && !Path::new(&item.path).exists() {
        let msg = format!("File not found: {}", item.path);
        set_error(app, &msg);
        return Err(msg);
    }

    let settings = st.settings.lock().clone();
    let start_pos = match start_pos {
        Some(p) => Some(p.max(0.0)),
        None => resume_position_for(app, &item),
    };

    // Save progress for whatever was playing before switching state.
    {
        let mut rt = st.runtime.lock();
        store_resume_locked(app, &mut rt);
        rt.load_token = rt.load_token.wrapping_add(1);
        let old = std::mem::take(&mut rt.state);
        let preserved_queue = old.queue.clone();
        rt.state = PlayerState {
            status: "loading".into(),
            queue: preserved_queue,
            queue_index: Some(index),
            shuffle: old.shuffle,
            repeat_mode: old.repeat_mode,
            volume: old.volume,
            muted: old.muted,
            rate: old.rate,
            fullscreen: old.fullscreen,
            always_on_top: old.always_on_top,
            volume_before_mute: old.volume_before_mute,
            title: item.title.clone(),
            path: item.path.clone(),
            kind: item.kind.clone(),
            media_id: item.media_id.clone(),
            artist: item.artist.clone(),
            album: item.album.clone(),
            cover: item.cover.clone(),
            duration: item.duration.unwrap_or(0.0),
            position: start_pos.unwrap_or(0.0),
            message: notice.clone(),
            ..PlayerState::default()
        };
        rt.pending_resume = start_pos;
        rt.vlc_has_started = false;
        rt.thumbnail_requested = false;
        rt.buffering = false;
        rt.last_duration = item.duration.unwrap_or(0.0);
        rt.last_resume_wall = Instant::now();
    }

    // Touch library statistics.
    if let Some(id) = &item.media_id {
        {
            let mut lib = st.library.lock();
            if let Some(entry) = lib.items.iter_mut().find(|i| &i.id == id) {
                entry.last_played = Some(now_ts());
                entry.play_count = entry.play_count.saturating_add(1);
            }
        }
        st.save_library();
        let _ = app.emit("library-updated", decorate_library(app));
    }

    let engines = {
        let reg = st.engines.lock();
        (
            reg.mpv.clone(),
            reg.vlc.clone(),
        )
    };

    let allow_fallback = settings.auto_fallback;

    // Explicit VLC path.
    if force_engine == Some("vlc") || settings.engine_preference == "vlc" {
        if engines.1.is_none() {
            let msg = "VLC is selected but no VLC executable was found.".to_string();
            set_error(app, &msg);
            return Err(msg);
        }
        return finish_start_vlc(app, index, &item, start_pos, fallback_active, notice, engines.1.as_ref().unwrap());
    }

    // mpv is preferred (auto or mpv).
    let mpv_result = match &engines.0 {
        Some(bin) => start_mpv(app, index, &item, start_pos, fallback_active, notice.clone(), bin),
        None => Err("mpv executable was not found".to_string()),
    };

    match mpv_result {
        Ok(()) => Ok(snapshot(app)),
        Err(mpv_err) => {
            if allow_fallback {
                if let Some(vlc_bin) = &engines.1 {
                    let msg = format!("mpv could not play this media ({mpv_err}). Switched to VLC automatically.");
                    return finish_start_vlc(app, index, &item, start_pos, true, Some(msg), vlc_bin);
                }
            }
            let msg = format!("mpv could not play this media: {mpv_err}. VLC fallback is not available.");
            set_error(app, &msg);
            Err(msg)
        }
    }
}

fn finish_start_vlc(
    app: &AppHandle,
    index: usize,
    item: &QueueItem,
    start_pos: Option<f64>,
    fallback_active: bool,
    notice: Option<String>,
    vlc_bin: &EngineBinary,
) -> Result<PlayerState, String> {
    match start_vlc(app, index, item, start_pos, fallback_active, notice, vlc_bin) {
        Ok(()) => Ok(snapshot(app)),
        Err(e) => {
            let msg = format!("VLC could not play this media: {e}");
            set_error(app, &msg);
            Err(msg)
        }
    }
}

fn start_mpv(
    app: &AppHandle,
    index: usize,
    item: &QueueItem,
    start_pos: Option<f64>,
    fallback_active: bool,
    notice: Option<String>,
    bin: &EngineBinary,
) -> Result<(), String> {
    let st = app.state::<AppState>();
    let settings = st.settings.lock().clone();

    // VLC and mpv should not fight over the video surface.
    if st.vlc.lock().is_some() {
        shutdown_vlc(app);
    }

    let mut spawned_new = false;
    let existing = {
        let guard = st.mpv.lock();
        match guard.as_ref() {
            Some(h) if h.is_alive() => Some(h.clone()),
            _ => None,
        }
    };
    let handle = match existing {
        Some(h) => h,
        None => {
            // Dispose of a stale engine before launching a fresh one.
            shutdown_mpv(app);
            let id = st.next_engine_id.fetch_add(1, Ordering::SeqCst);
            let hwnd = st.hwnd.load(Ordering::SeqCst);
            let embedded = settings.embedded_video && hwnd != 0;
            let (h, rx) = MpvHandle::spawn(MpvSpawnOptions {
                id,
                exe: bin.exe.clone(),
                hwnd,
                embedded,
                settings: settings.clone(),
                config_dir: st.mpv_dir(),
                log_dir: st.logs_dir(),
                screenshot_dir: st.screenshot_dir(),
            })?;
            *st.mpv.lock() = Some(h.clone());
            // Mark this engine active before its worker starts. mpv begins
            // emitting property events as soon as observations are registered;
            // if the worker sees active_mpv_id == None it exits permanently.
            {
                let mut rt = st.runtime.lock();
                rt.active_mpv_id = Some(h.id);
                rt.active_vlc_id = None;
            }
            spawn_mpv_worker(app.clone(), h.clone(), rx);
            for (idx, (prop, _)) in OBSERVED_PROPERTIES.iter().enumerate() {
                h.observe_property(idx as u64 + 1, prop);
            }
            spawned_new = true;
            h
        }
    };

    let hwnd = st.hwnd.load(Ordering::SeqCst);
    let embedded = settings.embedded_video && hwnd != 0;

    {
        let mut rt = st.runtime.lock();
        rt.active_mpv_id = Some(handle.id);
        rt.active_vlc_id = None;
        rt.state.engine = "mpv".into();
        rt.state.embedded = embedded;
        rt.state.fallback_active = fallback_active;
        rt.state.status = "loading".into();
        rt.pending_resume = start_pos;
    }
    emit(app);

    // Configure per-file/playback properties.
    let prep = (|| -> Result<(), String> {
        if spawned_new {
            // already configured through command line defaults
        } else {
            handle.set_property("volume", json!(settings.volume.clamp(0.0, 150.0)))?;
            handle.set_property("mute", json!(settings.muted))?;
            handle.set_property("speed", json!(settings.playback_speed.clamp(0.05, 16.0)))?;
        }
        handle.set_property("vid", json!(if item.kind == "audio" { "no" } else { "auto" }))?;
        handle.set_property("aid", json!("auto"))?;
        handle.set_property("sid", json!(if settings.auto_load_subtitles { "auto" } else { "no" }))?;
        let _ = handle.set_property("slang", json!(settings.subtitle_language));
        let _ = handle.set_property("sub-font-size", json!(settings.subtitle_font_size));
        let _ = handle.set_property("sub-auto", json!(if settings.auto_load_subtitles { "fuzzy" } else { "no" }));
        let _ = handle.set_property("ab-loop-a", json!("no"));
        let _ = handle.set_property("ab-loop-b", json!("no"));
        let _ = handle.set_property("video-aspect-override", json!("no"));
        let _ = handle.set_property("deinterlace", json!("no"));
        Ok(())
    })();
    if let Err(e) = prep {
        return Err(e);
    }

    let input = engine_input(item, "mpv");
    handle.command(json!(["loadfile", input, "replace"]))?;

    {
        let mut rt = st.runtime.lock();
        rt.state.queue_index = Some(index);
    }
    emit(app);
    spawn_visibility_loop(app.clone(), "mpv", handle.id);
    Ok(())
}

fn start_vlc(
    app: &AppHandle,
    index: usize,
    item: &QueueItem,
    start_pos: Option<f64>,
    fallback_active: bool,
    notice: Option<String>,
    bin: &EngineBinary,
) -> Result<(), String> {
    let st = app.state::<AppState>();
    let settings = st.settings.lock().clone();

    if st.mpv.lock().is_some() {
        shutdown_mpv(app);
    }

    let hwnd = st.hwnd.load(Ordering::SeqCst);
    let embedded = settings.embed_vlc && hwnd != 0;

    let existing = {
        let guard = st.vlc.lock();
        guard.as_ref().filter(|h| h.is_alive()).cloned()
    };
    // A running VLC keeps the embedding mode it was launched with.
    let existing = match existing {
        Some(h) => {
            let previous_embedded = st.runtime.lock().state.embedded;
            if previous_embedded == embedded {
                Some(h)
            } else {
                None
            }
        }
        None => None,
    };
    let handle = match existing {
        Some(h) => h,
        None => {
            shutdown_vlc(app);
            let id = st.next_engine_id.fetch_add(1, Ordering::SeqCst);
            let h = VlcHandle::spawn(VlcSpawnOptions {
                id,
                exe: bin.exe.clone(),
                hwnd,
                embedded,
                settings: settings.clone(),
                log_dir: st.logs_dir(),
            })?;
            *st.vlc.lock() = Some(h.clone());
            {
                let mut rt = st.runtime.lock();
                rt.active_mpv_id = None;
                rt.active_vlc_id = Some(h.id);
            }
            spawn_vlc_worker(app.clone(), h.clone());
            h
        }
    };

    {
        let mut rt = st.runtime.lock();
        rt.active_mpv_id = None;
        rt.active_vlc_id = Some(handle.id);
        rt.state.engine = "vlc".into();
        rt.state.embedded = embedded;
        rt.state.fallback_active = fallback_active;
        rt.state.status = "loading".into();
        rt.state.ended = false;
        rt.state.paused = false;
        rt.state.audio_tracks.clear();
        rt.state.video_tracks.clear();
        rt.state.subtitle_tracks.clear();
        rt.state.current_audio = None;
        rt.state.current_video = None;
        rt.state.current_subtitle = None;
        rt.state.chapters.clear();
        rt.state.subtitle_delay = 0.0;
        rt.state.audio_delay = 0.0;
        rt.state.aspect = "auto".into();
        rt.state.crop = "auto".into();
        rt.state.hwdec_current.clear();
        rt.state.ab_loop_a = None;
        rt.state.ab_loop_b = None;
        rt.state.buffering = false;
        rt.state.buffering_percent = None;
        rt.state.seekable = true;
        rt.state.message = notice;
        rt.state.queue_index = Some(index);
        rt.pending_resume = start_pos;
        rt.vlc_has_started = false;
        rt.thumbnail_requested = false;
        rt.load_token = rt.load_token.wrapping_add(1);
    }

    handle.set_volume(settings.volume.clamp(0.0, 200.0))?;
    let _ = handle.set_mute(settings.muted);

    let input = engine_input(item, "vlc");
    handle.play(&input, item.kind == "audio")?;

    emit(app);
    spawn_visibility_loop(app.clone(), "vlc", handle.id);
    Ok(())
}

fn set_error(app: &AppHandle, message: &str) {
    {
        let st = app.state::<AppState>();
        let mut rt = st.runtime.lock();
        rt.state.status = "error".into();
        rt.state.ended = false;
        rt.state.buffering = false;
        rt.state.paused = false;
        rt.state.message = Some(message.to_string());
        rt.pending_resume = None;
        rt.vlc_has_started = false;
    }
    // Make sure no native surface is left visible.
    let st = app.state::<AppState>();
    let hwnd = st.hwnd.load(Ordering::SeqCst);
    let pids: Vec<u32> = {
        let a = st.mpv.lock().as_ref().map(|h| h.pid);
        let b = st.vlc.lock().as_ref().map(|h| h.pid);
        a.into_iter().chain(b).collect()
    };
    for pid in pids {
        win::set_engine_windows(hwnd, pid, false);
    }
    emit(app);
}

/* ------------------------------------------------------------------ */
/* mpv event worker                                                    */
/* ------------------------------------------------------------------ */

fn spawn_mpv_worker(app: AppHandle, engine: Arc<MpvHandle>, rx: std::sync::mpsc::Receiver<Value>) {
    thread::Builder::new()
        .name(format!("mpv-worker-{}", engine.id))
        .spawn(move || {
            while let Ok(event) = rx.recv() {
                let active = app.state::<AppState>().runtime.lock().active_mpv_id == Some(engine.id);
                if !active {
                    break;
                }
                let name = event
                    .get("event")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string();
                match name.as_str() {
                    "property-change" => handle_mpv_property(&app, &engine, &event),
                    "file-loaded" => handle_mpv_file_loaded(&app, &engine),
                    "end-file" => {
                        let reason = event
                            .get("reason")
                            .and_then(Value::as_str)
                            .unwrap_or("")
                            .to_string();
                        if reason == "eof" {
                            advance_queue(&app, true);
                        } else if reason == "error" {
                            let err = event
                                .get("file_error")
                                .and_then(Value::as_str)
                                .unwrap_or("unknown mpv error")
                                .to_string();
                            fallback_from_mpv(&app, &err);
                        }
                    }
                    "start-file" => {
                        let should_emit = {
                            let st = app.state::<AppState>();
                            let mut rt = st.runtime.lock();
                            if rt.active_mpv_id == Some(engine.id)
                                && matches!(rt.state.status.as_str(), "playing" | "paused")
                            {
                                rt.state.status = "loading".into();
                                rt.pending_resume = None;
                                true
                            } else {
                                false
                            }
                        };
                        if should_emit {
                            emit(&app);
                        }
                    }
                    "maxplayer-pipe-closed" => {
                        let (status, row_active) = {
                            let st = app.state::<AppState>();
                            let rt = st.runtime.lock();
                            (rt.state.status.clone(), rt.active_mpv_id == Some(engine.id))
                        };
                        if row_active {
                            if status == "playing" || status == "paused" || status == "buffering" || status == "loading" {
                                fallback_from_mpv(&app, "mpv process exited unexpectedly");
                            } else {
                                let st = app.state::<AppState>();
                                st.runtime.lock().active_mpv_id = None;
                            }
                        }
                        break;
                    }
                    _ => {}
                }
            }
        })
        .ok();
}

fn handle_mpv_file_loaded(app: &AppHandle, engine: &Arc<MpvHandle>) {
    let pause = engine
        .get_property("pause")
        .ok()
        .and_then(|v| v.as_bool())
        .unwrap_or(false);

    let mut seek_to: Option<f64> = None;
    {
        let st = app.state::<AppState>();
        let mut rt = st.runtime.lock();
        if rt.active_mpv_id != Some(engine.id) {
            return;
        }
        rt.state.status = if pause { "paused".into() } else { "playing".into() };
        rt.state.paused = pause;
        rt.state.ended = false;
        rt.state.buffering = false;
        rt.state.buffering_percent = None;
        if rt.pending_resume.is_some() {
            seek_to = rt.pending_resume.take();
        }
    }
    if let Some(pos) = seek_to {
        if pos > 0.5 {
            let _ = engine.command(json!(["seek", pos, "absolute", "exact"]));
            let st = app.state::<AppState>();
            let mut rt = st.runtime.lock();
            if rt.active_mpv_id == Some(engine.id) {
                rt.state.position = pos;
            }
        }
    }
    apply_native_visibility(app);
    emit(app);
}

fn num_f64(v: &Value) -> Option<f64> {
    v.as_f64()
}

fn handle_mpv_property(app: &AppHandle, engine: &Arc<MpvHandle>, event: &Value) {
    let name = event.get("name").and_then(Value::as_str).unwrap_or("");
    let data = event.get("data").cloned().unwrap_or(Value::Null);

    let mut screenshot_task: Option<(String, String)> = None;

    {
        let st = app.state::<AppState>();
        let mut rt = st.runtime.lock();
        if rt.active_mpv_id != Some(engine.id) {
            return;
        }
        let mut changed = true;
        match name {
            "time-pos" => {
                if let Some(t) = num_f64(&data) {
                    rt.state.position = t.max(0.0);
                    if rt.last_resume_wall.elapsed().as_secs_f64() >= 4.0 {
                        rt.last_resume_wall = Instant::now();
                        store_resume_locked(app, &mut rt);
                    }
                    // Capture a library thumbnail from the video once playback
                    // has progressed far enough to show real content.
                    if rt.state.kind == "video"
                        && !rt.thumbnail_requested
                        && t >= 4.0
                    {
                        if let Some(id) = rt.state.media_id.clone() {
                            let path = rt.state.path.clone();
                            if rt.state.cover.is_none()
                                && item_is_local_locked(&rt.state)
                                && std::path::Path::new(&path).is_file()
                            {
                                let target = st.covers_dir().join(format!("{id}.jpg"));
                                let _ = std::fs::create_dir_all(st.covers_dir());
                                rt.thumbnail_requested = true;
                                screenshot_task = Some((id, target.to_string_lossy().to_string()));
                            }
                        }
                    }
                } else {
                    changed = false;
                }
            }
            "duration" => {
                if let Some(d) = num_f64(&data) {
                    if d > 0.0 {
                        rt.state.duration = d;
                        rt.last_duration = d;
                    }
                }
            }
            "pause" => {
                if let Some(p) = data.as_bool() {
                    rt.state.paused = p;
                    if !rt.state.buffering
                        && !matches!(rt.state.status.as_str(), "loading" | "stopped" | "error")
                    {
                        rt.state.status = if p { "paused".into() } else { "playing".into() };
                    }
                }
            }
            "volume" => {
                if let Some(v) = num_f64(&data) {
                    rt.state.volume = v;
                }
            }
            "mute" => {
                if let Some(v) = data.as_bool() {
                    rt.state.muted = v;
                }
            }
            "speed" => {
                if let Some(v) = num_f64(&data) {
                    rt.state.rate = v;
                }
            }
            "media-title" => {
                if let Some(t) = data.as_str() {
                    if !t.is_empty() && rt.state.kind == "stream" {
                        rt.state.title = t.to_string();
                    }
                }
            }
            "track-list" => {
                if let Some(arr) = data.as_array() {
                    let mut audio = Vec::new();
                    let mut video = Vec::new();
                    let mut subs = Vec::new();
                    for t in arr {
                        let kind = t.get("type").and_then(Value::as_str).unwrap_or("");
                        let id = t.get("id").and_then(Value::as_i64).unwrap_or(-1);
                        let is_albumart = t.get("albumart").and_then(Value::as_bool).unwrap_or(false);
                        let info = TrackInfo {
                            id,
                            kind: kind.to_string(),
                            title: t.get("title").and_then(Value::as_str).map(|s| s.to_string()),
                            lang: t.get("lang").and_then(Value::as_str).map(|s| s.to_string()),
                            codec: t.get("codec").and_then(Value::as_str).map(|s| s.to_string()),
                            selected: t.get("selected").and_then(Value::as_bool).unwrap_or(false),
                            external: t.get("external").and_then(Value::as_bool).unwrap_or(false),
                            default: t.get("default").and_then(Value::as_bool).unwrap_or(false),
                            forced: t.get("forced").and_then(Value::as_bool).unwrap_or(false),
                            channels: t.get("channels").and_then(Value::as_u64).map(|n| n as u32),
                        };
                        match kind {
                            "audio" => audio.push(info),
                            "video" if !is_albumart => video.push(info),
                            "sub" => subs.push(info),
                            _ => {}
                        }
                    }
                    rt.state.current_audio = audio.iter().find(|t| t.selected).map(|t| t.id);
                    rt.state.current_video = video.iter().find(|t| t.selected).map(|t| t.id);
                    rt.state.current_subtitle = subs.iter().find(|t| t.selected).map(|t| t.id);
                    rt.state.audio_tracks = audio;
                    rt.state.video_tracks = video;
                    rt.state.subtitle_tracks = subs;
                }
            }
            "chapter-list" => {
                let mut chapters = Vec::new();
                if let Some(arr) = data.as_array() {
                    for (i, c) in arr.iter().enumerate() {
                        chapters.push(Chapter {
                            index: i,
                            title: c
                                .get("title")
                                .and_then(Value::as_str)
                                .filter(|s| !s.is_empty())
                                .map(|s| s.to_string())
                                .unwrap_or_else(|| format!("Chapter {}", i + 1)),
                            time: c.get("time").and_then(Value::as_f64).unwrap_or(0.0),
                        });
                    }
                }
                rt.state.chapters = chapters;
            }
            "sub-delay" => rt.state.subtitle_delay = num_f64(&data).unwrap_or(0.0),
            "audio-delay" => rt.state.audio_delay = num_f64(&data).unwrap_or(0.0),
            "aspect" => {
                let v = data.as_str().unwrap_or("no");
                rt.state.aspect = if v == "no" || v.is_empty() { "auto".into() } else { v.to_string() };
            }
            "video-params" => {
                if let Some(w) = data.get("dw").and_then(Value::as_u64).or_else(|| data.get("w").and_then(Value::as_u64)) {
                    if let Some(h) = data.get("dh").and_then(Value::as_u64).or_else(|| data.get("h").and_then(Value::as_u64)) {
                        if w > 0 && h > 0 {
                            rt.state.resolution = Some(format!("{w} Ã— {h}"));
                        }
                    }
                }
            }
            "hwdec-current" => {
                rt.state.hwdec_current = match &data {
                    Value::String(s) => s.clone(),
                    Value::Bool(true) => "yes".into(),
                    _ => "no".into(),
                };
            }
            "video-codec" => {
                rt.state.video_codec = data.as_str().map(|s| s.to_string());
            }
            "audio-codec-name" => {
                rt.state.audio_codec = data.as_str().map(|s| s.to_string());
            }
            "estimated-vf-fps" => {
                rt.state.fps = num_f64(&data);
            }
            "ab-loop-a" => {
                rt.state.ab_loop_a = num_f64(&data);
            }
            "ab-loop-b" => {
                rt.state.ab_loop_b = num_f64(&data);
            }
            "paused-for-cache" => {
                let buffering = data.as_bool().unwrap_or(false);
                rt.state.buffering = buffering;
                if !matches!(rt.state.status.as_str(), "loading" | "stopped" | "error") {
                    rt.state.status = if buffering {
                        "buffering".into()
                    } else if rt.state.paused {
                        "paused".into()
                    } else {
                        "playing".into()
                    };
                }
            }
            "cache-buffering-state" => {
                rt.state.buffering_percent = num_f64(&data);
            }
            "seekable" => {
                rt.state.seekable = data.as_bool().unwrap_or(true);
            }
            _ => {
                changed = false;
            }
        }
        if changed {
            // Emit after the lock is released below.
        } else {
            return;
        }
    }

    if let Some((id, target)) = screenshot_task {
        if let Ok(_) = engine.command(json!(["screenshot-to-file", target, "video"])) {
            if Path::new(&target).is_file() {
                let st = app.state::<AppState>();
                let mut cover_for_state: Option<String> = None;
                {
                    let mut lib = st.library.lock();
                    if let Some(item) = lib.items.iter_mut().find(|i| i.id == id) {
                        item.cover = Some(target.clone());
                        cover_for_state = Some(target.clone());
                    }
                }
                st.save_library();
                if let Some(c) = cover_for_state {
                    let mut rt = st.runtime.lock();
                    if rt.state.media_id.as_deref() == Some(id.as_str()) {
                        rt.state.cover = Some(c);
                    }
                }
                let _ = app.emit("library-updated", decorate_library(app));
            }
        }
    }

    apply_native_visibility(app);
    emit(app);
}

fn item_is_local_locked(state: &PlayerState) -> bool {
    !state.path.to_lowercase().starts_with("http")
        && !state.path.contains("://")
}

/* ------------------------------------------------------------------ */
/* mpv failure / automatic fallback                                    */
/* ------------------------------------------------------------------ */

fn fallback_from_mpv(app: &AppHandle, reason: &str) {
    let st = app.state::<AppState>();
    let (index, pos, already) = {
        let rt = st.runtime.lock();
        (
            rt.state.queue_index,
            rt.state.position,
            rt.state.engine == "vlc" || rt.active_mpv_id.is_none(),
        )
    };
    let (allow, vlc_available) = {
        let settings = st.settings.lock().clone();
        let reg = st.engines.lock();
        (
            settings.auto_fallback && settings.engine_preference != "vlc",
            reg.vlc.is_some(),
        )
    };

    // Avoid double fallback if this event races another.
    if already {
        return;
    }

    shutdown_mpv(app);

    match (index, allow && vlc_available) {
        (Some(idx), true) => {
            let msg = format!(
                "mpv could not play this media ({}). Switched to VLC automatically.",
                reason
            );
            if let Err(e) = start_queue_index(app, idx, Some(pos), Some("vlc"), true, Some(msg.clone())) {
                eprintln!("[max-player] VLC fallback failed: {e}");
            } else {
                emit_with_notice(app, &msg, true);
            }
        }
        (Some(_), false) => {
            let msg = format!("mpv failed: {reason}. Automatic VLC fallback is unavailable or disabled.");
            set_error(app, &msg);
        }
        (None, _) => {
            set_error(app, &format!("mpv failed: {reason}"));
        }
    }
}

/* ------------------------------------------------------------------ */
/* VLC polling worker                                                  */
/* ------------------------------------------------------------------ */

fn spawn_vlc_worker(app: AppHandle, engine: Arc<VlcHandle>) {
    thread::Builder::new()
        .name(format!("vlc-worker-{}", engine.id))
        .spawn(move || {
            let mut consecutive_errors = 0u32;
            loop {
                thread::sleep(Duration::from_millis(250));
                let active = app.state::<AppState>().runtime.lock().active_vlc_id == Some(engine.id);
                if !active {
                    break;
                }
                match engine.status() {
                    Ok(status) => {
                        consecutive_errors = 0;
                        if !handle_vlc_status(&app, &engine, status) {
                            break;
                        }
                    }
                    Err(e) => {
                        if !engine.is_alive() {
                            handle_vlc_failure(&app, &engine, &e);
                            break;
                        }
                        consecutive_errors += 1;
                        if consecutive_errors >= 12 {
                            handle_vlc_failure(&app, &engine, &format!("VLC control interface stopped responding ({e})"));
                            break;
                        }
                    }
                }
            }
        })
        .ok();
}

/// Returns false when the worker should stop.
fn handle_vlc_status(app: &AppHandle, engine: &Arc<VlcHandle>, vlc: VlcStatus) -> bool {
    let st = app.state::<AppState>();
    let mut advance = false;
    let mut seek_after: Option<f64> = None;
    let mut set_rate_after: Option<f64> = None;
    let mut apply_volume = false;

    {
        let mut rt = st.runtime.lock();
        if rt.active_vlc_id != Some(engine.id) {
            return false;
        }
        if vlc.title.is_some() && rt.state.kind == "stream" {
            if let Some(t) = &vlc.title {
                rt.state.title = t.clone();
            }
        }
        if vlc.length > 0.0 {
            rt.state.duration = vlc.length;
        }
        if let Some(a) = &vlc.artist {
            rt.state.artist = Some(a.clone());
        }
        if let Some(a) = &vlc.album {
            rt.state.album = Some(a.clone());
        }
        if vlc.video_codec.is_some() {
            rt.state.video_codec = vlc.video_codec.clone();
        }
        if vlc.audio_codec.is_some() {
            rt.state.audio_codec = vlc.audio_codec.clone();
        }
        if vlc.resolution.is_some() {
            rt.state.resolution = vlc.resolution.clone();
        }

        match vlc.state.as_str() {
            "playing" => {
                let just_started = !rt.vlc_has_started;
                rt.vlc_has_started = true;
                if matches!(rt.state.status.as_str(), "loading" | "buffering" | "paused" | "playing") {
                    rt.state.status = "playing".into();
                    rt.state.paused = false;
                    rt.state.buffering = false;
                    rt.state.ended = false;
                }
                if just_started {
                    apply_volume = true;
                    if let Some(target) = rt.pending_resume {
                        if target > 0.5 {
                            seek_after = Some(target);
                        } else {
                            rt.pending_resume = None;
                        }
                    }
                    if (rt.state.rate - 1.0).abs() > 0.001 {
                        set_rate_after = Some(rt.state.rate);
                    }
                }
                if seek_after.is_none() && !just_started {
                    // Keep state.position fresh from VLC while not seeking.
                    if let Some(target) = rt.pending_resume {
                        if target > 0.5 {
                            seek_after = Some(target);
                        } else {
                            rt.pending_resume = None;
                        }
                    } else if vlc.time >= 0.0 {
                        rt.state.position = vlc.time;
                    }
                } else if seek_after.is_none() {
                    rt.state.position = vlc.time;
                }
                if rt.last_resume_wall.elapsed().as_secs_f64() >= 4.0 {
                    rt.last_resume_wall = Instant::now();
                    store_resume_locked(app, &mut rt);
                }
            }
            "paused" => {
                if rt.vlc_has_started {
                    rt.state.status = "paused".into();
                    rt.state.paused = true;
                    if seek_after.is_none() {
                        rt.state.position = vlc.time;
                    }
                }
            }
            "stopped" => {
                if rt.vlc_has_started
                    && matches!(rt.state.status.as_str(), "playing" | "paused" | "buffering" | "stopped")
                    && rt.state.queue_index.is_some()
                {
                    // If we are already in a stopped/ended state, wait for the
                    // next explicit load rather than advancing twice.
                    if rt.state.status != "stopped" {
                        advance = true;
                    }
                }
            }
            _ => {}
        }
    }

    if apply_volume {
        let (vol, muted) = {
            let rt = st.runtime.lock();
            (rt.state.volume, rt.state.muted)
        };
        let _ = engine.set_volume(vol);
        let _ = engine.set_mute(muted);
    }
    if let Some(rate) = set_rate_after {
        let _ = engine.set_rate(rate);
    }
    if let Some(target) = seek_after {
        match engine.seek(target) {
            Ok(()) => {
                let mut rt = st.runtime.lock();
                if rt.active_vlc_id == Some(engine.id) && rt.pending_resume == Some(target) {
                    rt.pending_resume = None;
                    rt.state.position = target;
                }
            }
            Err(_) => { /* retried on the next poll */ }
        }
    }

    if advance {
        advance_queue(app, true);
    } else {
        apply_native_visibility(app);
        emit(app);
    }
    true
}

fn handle_vlc_failure(app: &AppHandle, engine: &Arc<VlcHandle>, reason: &str) {
    let active = app.state::<AppState>().runtime.lock().active_vlc_id == Some(engine.id);
    if !active {
        return;
    }
    let should_error = {
        let st = app.state::<AppState>();
        let rt = st.runtime.lock();
        matches!(rt.state.status.as_str(), "loading" | "playing" | "paused" | "buffering")
    };
    let st = app.state::<AppState>();
    st.runtime.lock().active_vlc_id = None;
    {
        let mut guard = st.vlc.lock();
        if guard.as_ref().map(|h| h.id) == Some(engine.id) {
            guard.take();
        }
    }
    if should_error {
        let msg = format!("VLC playback failed: {reason}");
        set_error(app, &msg);
    }
}

/* ------------------------------------------------------------------ */
/* Queue navigation                                                    */
/* ------------------------------------------------------------------ */

fn pseudo_random(seed: &mut u64) -> u64 {
    *seed ^= *seed << 13;
    *seed ^= *seed >> 7;
    *seed ^= *seed << 17;
    *seed
}

fn random_other_index(len: usize, current: usize) -> usize {
    if len <= 1 {
        return current;
    }
    let mut seed = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos() as u64)
        .unwrap_or(0x9e3779b97f4a7c15)
        ^ ((current as u64) << 1)
        ^ 0x2545f4914f6cdd1d;
    let r = pseudo_random(&mut seed) as usize % (len - 1);
    if r >= current {
        r + 1
    } else {
        r
    }
}

fn next_index(rt: &PlayerRuntime, auto: bool) -> Option<usize> {
    let len = rt.state.queue.len();
    if len == 0 {
        return None;
    }
    let cur = rt.state.queue_index.unwrap_or(0).min(len - 1);
    if auto && rt.state.repeat_mode == "one" {
        return Some(cur);
    }
    if rt.state.shuffle {
        return Some(random_other_index(len, cur));
    }
    if cur + 1 < len {
        Some(cur + 1)
    } else if auto && rt.state.repeat_mode == "all" {
        Some(0)
    } else if !auto {
        Some(0)
    } else {
        None
    }
}

fn prev_index(rt: &PlayerRuntime) -> Option<usize> {
    let len = rt.state.queue.len();
    if len == 0 {
        return None;
    }
    let cur = rt.state.queue_index.unwrap_or(0).min(len - 1);
    if rt.state.shuffle {
        return Some(random_other_index(len, cur));
    }
    if cur == 0 {
        Some(len - 1)
    } else {
        Some(cur - 1)
    }
}

fn end_playback(app: &AppHandle, ended: bool) {
    {
        let st = app.state::<AppState>();
        let mut rt = st.runtime.lock();
        if ended {
            remove_resume_locked(app, &mut rt);
        } else {
            store_resume_locked(app, &mut rt);
        }
        rt.state.status = "stopped".into();
        rt.state.ended = ended;
        rt.state.paused = false;
        rt.state.buffering = false;
        rt.state.buffering_percent = None;
        rt.pending_resume = None;
        rt.vlc_has_started = false;
        rt.state.message = None;
        rt.load_token = rt.load_token.wrapping_add(1);
        if ended {
            rt.state.position = rt.state.duration;
        }
    }
    apply_native_visibility(app);
    emit(app);
}

pub fn advance_queue(app: &AppHandle, auto: bool) {
    let next = {
        let st = app.state::<AppState>();
        let rt = st.runtime.lock();
        next_index(&rt, auto)
    };
    match next {
        Some(idx) => {
            if let Err(e) = start_queue_index(app, idx, None, None, false, None) {
                eprintln!("[max-player] could not start next queue item: {e}");
            }
        }
        None => end_playback(app, true),
    }
}

pub fn play_paths(app: &AppHandle, paths: Vec<String>, opts: PlayOptions) -> Result<PlayerState, String> {
    let mut items: Vec<QueueItem> = paths
        .iter()
        .map(|p| make_queue_item(app, p))
        .filter(|i| !i.path.is_empty())
        .collect();
    if items.is_empty() {
        return Err("No media to play".into());
    }

    let requested = opts.start_index.unwrap_or(0).min(items.len() - 1);
    if opts.shuffle.unwrap_or(false) {
        // Keep the selected item first, shuffle everything else.
        let chosen = items.remove(requested);
        shuffle_items(&mut items);
        items.insert(0, chosen);
    }
    let index = if opts.shuffle.unwrap_or(false) { 0 } else { requested };

    {
        let st = app.state::<AppState>();
        let mut rt = st.runtime.lock();
        rt.state.queue = items;
        if let Some(sh) = opts.shuffle {
            rt.state.shuffle = sh;
        }
        rt.state.queue_index = Some(index);
    }

    start_queue_index(app, index, opts.start_seconds, None, false, None)
}

fn shuffle_items(items: &mut [QueueItem]) {
    if items.len() < 2 {
        return;
    }
    let mut seed = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos() as u64)
        .unwrap_or(0x9e3779b97f4a7c15);
    for i in (1..items.len()).rev() {
        let j = (pseudo_random(&mut seed) as usize) % (i + 1);
        items.swap(i, j);
    }
}

/// Save progress and clear transient playback state while the caller already
/// holds the runtime lock. Used by the shutdown path.
pub fn stop_playback_inner(app: &AppHandle, rt: &mut PlayerRuntime) {
    if matches!(rt.state.status.as_str(), "playing" | "paused" | "buffering") {
        if rt.state.ended {
            remove_resume_locked(app, rt);
        } else {
            store_resume_locked(app, rt);
        }
    }
    rt.state.status = "stopped".into();
    rt.pending_resume = None;
    rt.vlc_has_started = false;
    rt.load_token = rt.load_token.wrapping_add(1);
}

pub fn stop_playback(app: &AppHandle) -> PlayerState {
    {
        let st = app.state::<AppState>();
        let mut rt = st.runtime.lock();
        store_resume_locked(app, &mut rt);
        rt.load_token = rt.load_token.wrapping_add(1);
        rt.pending_resume = None;
        rt.vlc_has_started = false;
        let old = std::mem::take(&mut rt.state);
        rt.state = PlayerState {
            volume: old.volume,
            muted: old.muted,
            rate: old.rate,
            fullscreen: old.fullscreen,
            always_on_top: old.always_on_top,
            volume_before_mute: old.volume_before_mute,
            status: "stopped".into(),
            ..PlayerState::default()
        };
    }
    shutdown_mpv(app);
    shutdown_vlc(app);
    apply_native_visibility(app);
    emit(app);
    snapshot(app)
}

/* ------------------------------------------------------------------ */
/* Transport commands                                                  */
/* ------------------------------------------------------------------ */

fn active_mpv(app: &AppHandle) -> Option<Arc<MpvHandle>> {
    let st = app.state::<AppState>();
    let id = {
        let rt = st.runtime.lock();
        if rt.state.engine != "mpv" {
            return None;
        }
        rt.active_mpv_id?
    };
    let handle = st.mpv.lock().as_ref().filter(|h| h.id == id).cloned();
    handle
}

fn active_vlc(app: &AppHandle) -> Option<Arc<VlcHandle>> {
    let st = app.state::<AppState>();
    let id = {
        let rt = st.runtime.lock();
        if rt.state.engine != "vlc" {
            return None;
        }
        rt.active_vlc_id?
    };
    let handle = st.vlc.lock().as_ref().filter(|h| h.id == id).cloned();
    handle
}

fn is_active_playback(rt: &PlayerRuntime) -> bool {
    matches!(rt.state.status.as_str(), "loading" | "playing" | "paused" | "buffering")
}

pub fn toggle_pause(app: &AppHandle) -> Result<PlayerState, String> {
    let (paused, status) = {
        let st = app.state::<AppState>();
        let rt = st.runtime.lock();
        (rt.state.paused, rt.state.status.clone())
    };
    if !matches!(status.as_str(), "playing" | "paused" | "buffering") {
        return Ok(snapshot(app));
    }
    let new_paused = !paused;
    set_paused(app, new_paused)
}

pub fn set_paused(app: &AppHandle, paused: bool) -> Result<PlayerState, String> {
    let (engine, status) = {
        let st = app.state::<AppState>();
        let rt = st.runtime.lock();
        (rt.state.engine.clone(), rt.state.status.clone())
    };
    if !matches!(status.as_str(), "playing" | "paused" | "buffering") {
        return Ok(snapshot(app));
    }
    if engine == "mpv" {
        if let Some(h) = active_mpv(app) {
            h.set_property("pause", json!(paused))?;
            let st = app.state::<AppState>();
            let mut rt = st.runtime.lock();
            rt.state.paused = paused;
            rt.state.status = if paused { "paused".into() } else { "playing".into() };
            store_resume_locked(app, &mut rt);
        }
    } else if engine == "vlc" {
        if let Some(h) = active_vlc(app) {
            let was_paused = app.state::<AppState>().runtime.lock().state.paused;
            if was_paused != paused {
                h.toggle_pause()?;
            }
            let st = app.state::<AppState>();
            let mut rt = st.runtime.lock();
            rt.state.paused = paused;
            rt.state.status = if paused { "paused".into() } else { "playing".into() };
            store_resume_locked(app, &mut rt);
        }
    }
    emit(app);
    Ok(snapshot(app))
}

pub fn seek_to(app: &AppHandle, seconds: f64, relative: bool) -> Result<PlayerState, String> {
    let (engine, target) = {
        let st = app.state::<AppState>();
        let rt = st.runtime.lock();
        if !is_active_playback(&rt) || rt.state.ended {
            return Ok(rt.state.clone());
        }
        let mut target = if relative {
            rt.state.position + seconds
        } else {
            seconds
        };
        if target.is_finite() {
            target = target.max(0.0);
            if rt.state.duration > 0.0 {
                target = target.min(rt.state.duration);
            }
        } else {
            target = rt.state.position;
        }
        (rt.state.engine.clone(), target)
    };
    if engine == "mpv" {
        if let Some(h) = active_mpv(app) {
            h.command(json!(["seek", target, "absolute", "exact"]))?;
        }
    } else if engine == "vlc" {
        if let Some(h) = active_vlc(app) {
            h.seek(target)?;
        }
    }
    {
        let st = app.state::<AppState>();
        let mut rt = st.runtime.lock();
        rt.state.position = target;
        rt.state.ended = false;
    }
    emit(app);
    Ok(snapshot(app))
}

pub fn set_volume(app: &AppHandle, volume: f64) -> Result<PlayerState, String> {
    let volume = volume.clamp(0.0, 150.0);
    let engine = snapshot(app).engine;
    if engine == "mpv" {
        if let Some(h) = active_mpv(app) {
            h.set_property("volume", json!(volume))?;
        }
    } else if engine == "vlc" {
        if let Some(h) = active_vlc(app) {
            h.set_volume(volume)?;
        }
    }
    {
        let st = app.state::<AppState>();
        let mut rt = st.runtime.lock();
        rt.state.volume = volume;
        if volume > 0.0 {
            rt.state.volume_before_mute = volume;
        }
        let mut settings = st.settings.lock();
        settings.volume = volume;
        st.save_settings();
    }
    emit(app);
    Ok(snapshot(app))
}

pub fn set_muted(app: &AppHandle, muted: bool) -> Result<PlayerState, String> {
    let engine = snapshot(app).engine;
    if engine == "mpv" {
        if let Some(h) = active_mpv(app) {
            h.set_property("mute", json!(muted))?;
        }
    } else if engine == "vlc" {
        if let Some(h) = active_vlc(app) {
            h.set_mute(muted)?;
        }
    }
    {
        let st = app.state::<AppState>();
        let mut rt = st.runtime.lock();
        rt.state.muted = muted;
        let mut settings = st.settings.lock();
        settings.muted = muted;
        st.save_settings();
    }
    emit(app);
    Ok(snapshot(app))
}

pub fn set_rate(app: &AppHandle, rate: f64) -> Result<PlayerState, String> {
    let rate = if rate.is_finite() { rate.clamp(0.25, 4.0) } else { 1.0 };
    let engine = snapshot(app).engine;
    let playing = {
        let st = app.state::<AppState>();
        let rt = st.runtime.lock();
        is_active_playback(&rt)
    };
    if engine == "mpv" {
        if let Some(h) = active_mpv(app) {
            h.set_property("speed", json!(rate))?;
        }
    } else if engine == "vlc" && playing {
        if let Some(h) = active_vlc(app) {
            h.set_rate(rate)?;
        }
    }
    {
        let st = app.state::<AppState>();
        let mut rt = st.runtime.lock();
        rt.state.rate = rate;
        let mut settings = st.settings.lock();
        settings.playback_speed = rate;
        st.save_settings();
    }
    emit(app);
    Ok(snapshot(app))
}

pub fn play_next(app: &AppHandle) -> Result<PlayerState, String> {
    let next = {
        let st = app.state::<AppState>();
        let rt = st.runtime.lock();
        next_index(&rt, false)
    };
    match next {
        Some(idx) => start_queue_index(app, idx, None, None, false, None),
        None => Ok(snapshot(app)),
    }
}

pub fn play_previous(app: &AppHandle) -> Result<PlayerState, String> {
    let (pos, prev) = {
        let st = app.state::<AppState>();
        let rt = st.runtime.lock();
        (rt.state.position, prev_index(&rt))
    };
    if pos > 3.0 {
        return seek_to(app, 0.0, false);
    }
    match prev {
        Some(idx) => start_queue_index(app, idx, None, None, false, None),
        None => Ok(snapshot(app)),
    }
}

pub fn set_shuffle(app: &AppHandle, shuffle: bool) -> PlayerState {
    {
        let st = app.state::<AppState>();
        let mut rt = st.runtime.lock();
        if rt.state.shuffle != shuffle && !rt.state.queue.is_empty() {
            // Shuffle the upcoming items while keeping the current one stable.
            let cur = rt.state.queue_index.unwrap_or(0).min(rt.state.queue.len() - 1);
            let current = rt.state.queue[cur].clone();
            let mut rest: Vec<QueueItem> = rt
                .state
                .queue
                .iter()
                .enumerate()
                .filter(|(i, _)| *i != cur)
                .map(|(_, q)| q.clone())
                .collect();
            shuffle_items(&mut rest);
            if shuffle {
                rest.insert(0, current);
                rt.state.queue = rest;
                rt.state.queue_index = Some(0);
            } else {
                // Unshuffling cannot restore the original order; keep current at
                // its position and retain the current sequence.
            }
        }
        rt.state.shuffle = shuffle;
    }
    emit(app);
    snapshot(app)
}

pub fn set_repeat(app: &AppHandle, mode: &str) -> PlayerState {
    let mode = match mode {
        "one" | "all" => mode,
        _ => "off",
    };
    {
        let st = app.state::<AppState>();
        st.runtime.lock().state.repeat_mode = mode.to_string();
    }
    emit(app);
    snapshot(app)
}

/* ------------------------------------------------------------------ */
/* Tracks, chapters, delays, aspect                                    */
/* ------------------------------------------------------------------ */

pub fn set_track(app: &AppHandle, kind: &str, id: Option<i64>) -> Result<PlayerState, String> {
    let (engine, status) = {
        let st = app.state::<AppState>();
        let rt = st.runtime.lock();
        (rt.state.engine.clone(), rt.state.status.clone())
    };
    if !matches!(status.as_str(), "playing" | "paused" | "buffering") {
        return Ok(snapshot(app));
    }
    if engine == "vlc" {
        return Err("Track selection is controlled by VLC in the fallback engine. Use VLC's own menu or open the media in mpv mode.".into());
    }
    let mpv = active_mpv(app).ok_or_else(|| "mpv is not running".to_string())?;
    let prop = match kind {
        "audio" => "aid",
        "video" => "vid",
        "sub" => "sid",
        _ => return Err("Unknown track type".into()),
    };
    match id {
        Some(id) if id >= 0 => {
            mpv.set_property(prop, json!(id))?;
        }
        _ => {
            mpv.set_property(prop, json!("no"))?;
        }
    }
    {
        let st = app.state::<AppState>();
        let mut rt = st.runtime.lock();
        let selected = id.filter(|v| *v >= 0);
        match kind {
            "audio" => {
                for t in rt.state.audio_tracks.iter_mut() {
                    t.selected = Some(t.id) == selected;
                }
                rt.state.current_audio = selected;
            }
            "video" => {
                for t in rt.state.video_tracks.iter_mut() {
                    t.selected = Some(t.id) == selected;
                }
                rt.state.current_video = selected;
            }
            _ => {
                for t in rt.state.subtitle_tracks.iter_mut() {
                    t.selected = Some(t.id) == selected;
                }
                rt.state.current_subtitle = selected;
            }
        }
    }
    emit(app);
    Ok(snapshot(app))
}

pub fn add_subtitle(app: &AppHandle, path: &str) -> Result<PlayerState, String> {
    if !Path::new(path).is_file() {
        return Err(format!("Subtitle file not found: {path}"));
    }
    let (engine, status) = {
        let st = app.state::<AppState>();
        let rt = st.runtime.lock();
        (rt.state.engine.clone(), rt.state.status.clone())
    };
    if !matches!(status.as_str(), "playing" | "paused" | "buffering") {
        return Err("Load a video before adding subtitles.".into());
    }
    if engine == "mpv" {
        let mpv = active_mpv(app).ok_or_else(|| "mpv is not running".to_string())?;
        mpv.command(json!(["sub-add", path, "select"]))?;
    } else if engine == "vlc" {
        let vlc = active_vlc(app).ok_or_else(|| "VLC is not running".to_string())?;
        let subtitle_uri = crate::engines::path_to_file_uri(path);
        vlc.command("addsubtitle", &[("val", &subtitle_uri)])?;
    }
    emit(app);
    Ok(snapshot(app))
}

pub fn set_delay(app: &AppHandle, kind: &str, seconds: f64) -> Result<PlayerState, String> {
    let value = seconds.clamp(-600.0, 600.0);
    let engine = snapshot(app).engine;
    if engine == "mpv" {
        let mpv = active_mpv(app).ok_or_else(|| "mpv is not running".to_string())?;
        let prop = if kind == "sub" { "sub-delay" } else { "audio-delay" };
        mpv.set_property(prop, json!(value))?;
    } else if engine == "vlc" {
        let vlc = active_vlc(app).ok_or_else(|| "VLC is not running".to_string())?;
        let cmd = if kind == "sub" { "subdelay" } else { "audiodelay" };
        let ms = (value * 1000.0).round() as i64;
        vlc.command(cmd, &[("val", &ms.to_string())])?;
    }
    {
        let st = app.state::<AppState>();
        let mut rt = st.runtime.lock();
        if kind == "sub" {
            rt.state.subtitle_delay = value;
        } else {
            rt.state.audio_delay = value;
        }
    }
    emit(app);
    Ok(snapshot(app))
}

pub fn set_aspect(app: &AppHandle, aspect: &str) -> Result<PlayerState, String> {
    let aspect = aspect.trim();
    let ratio = if aspect.is_empty() || aspect.eq_ignore_ascii_case("auto") {
        "auto".to_string()
    } else {
        // Accept "16:9" and "16/9" forms.
        aspect.replace('/', ":").replace(' ', "")
    };
    let engine = snapshot(app).engine;
    if engine == "mpv" {
        let mpv = active_mpv(app).ok_or_else(|| "mpv is not running".to_string())?;
        mpv.set_property("video-aspect-override", json!(if ratio == "auto" { "no" } else { ratio.as_str() }))?;
    } else if engine == "vlc" {
        let vlc = active_vlc(app).ok_or_else(|| "VLC is not running".to_string())?;
        vlc.command("aspectratio", &[("val", if ratio == "auto" { "Default" } else { ratio.as_str() })])?;
    }
    {
        let st = app.state::<AppState>();
        st.runtime.lock().state.aspect = ratio;
    }
    emit(app);
    Ok(snapshot(app))
}

pub fn goto_chapter(app: &AppHandle, index: usize) -> Result<PlayerState, String> {
    let time = {
        let st = app.state::<AppState>();
        let rt = st.runtime.lock();
        rt.state.chapters.get(index).map(|c| c.time)
    };
    match time {
        Some(t) => seek_to(app, t, false),
        None => Ok(snapshot(app)),
    }
}

pub fn step_chapter(app: &AppHandle, forward: bool) -> Result<PlayerState, String> {
    let target = {
        let st = app.state::<AppState>();
        let rt = st.runtime.lock();
        let pos = rt.state.position + 0.75;
        if forward {
            rt.state.chapters.iter().find(|c| c.time > pos).map(|c| c.time)
        } else {
            rt.state.chapters.iter().rev().find(|c| c.time < pos - 1.0).map(|c| c.time)
        }
    };
    match target {
        Some(t) => seek_to(app, t, false),
        None => Ok(snapshot(app)),
    }
}

pub fn set_ab_loop(app: &AppHandle, a: Option<f64>, b: Option<f64>) -> Result<PlayerState, String> {
    let engine = snapshot(app).engine;
    if engine != "mpv" {
        return Err("A-B loop is only available with the mpv engine.".into());
    }
    let mpv = active_mpv(app).ok_or_else(|| "mpv is not running".to_string())?;
    let a_val = match a {
        Some(v) => json!(v.max(0.0)),
        None => json!("no"),
    };
    let b_val = match b {
        Some(v) => json!(v.max(0.0)),
        None => json!("no"),
    };
    mpv.set_property("ab-loop-a", a_val)?;
    mpv.set_property("ab-loop-b", b_val)?;
    {
        let st = app.state::<AppState>();
        let mut rt = st.runtime.lock();
        rt.state.ab_loop_a = a.map(|v| v.max(0.0));
        rt.state.ab_loop_b = b.map(|v| v.max(0.0));
    }
    emit(app);
    Ok(snapshot(app))
}

pub fn frame_step(app: &AppHandle, forward: bool) -> Result<PlayerState, String> {
    let engine = snapshot(app).engine;
    if engine != "mpv" {
        return Err("Frame stepping is only available with the mpv engine.".into());
    }
    if let Some(mpv) = active_mpv(app) {
        if forward {
            mpv.command(json!(["frame-step"]))?;
        } else {
            mpv.command(json!(["frame-back-step"]))?;
        }
    }
    Ok(snapshot(app))
}

/* ------------------------------------------------------------------ */
/* Screenshot, fullscreen, window                                      */
/* ------------------------------------------------------------------ */

pub fn screenshot(app: &AppHandle) -> Result<String, String> {
    let (engine, status) = {
        let st = app.state::<AppState>();
        let rt = st.runtime.lock();
        (rt.state.engine.clone(), rt.state.status.clone())
    };
    if !matches!(status.as_str(), "playing" | "paused" | "buffering") {
        return Err("Nothing is playing.".into());
    }
    if engine == "vlc" {
        let vlc = active_vlc(app).ok_or_else(|| "VLC is not running".to_string())?;
        vlc.snapshot()?;
        return Ok("VLC saved the snapshot to its configured snapshot folder.".into());
    }
    let mpv = active_mpv(app).ok_or_else(|| "mpv is not running".to_string())?;
    let dir = app.state::<AppState>().screenshot_dir();
    std::fs::create_dir_all(&dir).map_err(|e| format!("Could not create screenshot folder: {e}"))?;
    let name = format!("MaxPlayer_{}.png", chrono::Local::now().format("%Y%m%d_%H%M%S"));
    let path: PathBuf = dir.join(name);
    let path_str = path.to_string_lossy().to_string();
    mpv.command(json!(["screenshot-to-file", path_str, "video"]))?;
    Ok(path_str)
}

pub fn set_fullscreen(app: &AppHandle, fullscreen: bool) -> Result<PlayerState, String> {
    if let Some(win) = app.get_webview_window("main") {
        win.set_fullscreen(fullscreen)
            .map_err(|e| format!("Could not change fullscreen state: {e}"))?;
    }
    {
        let st = app.state::<AppState>();
        st.runtime.lock().state.fullscreen = fullscreen;
    }
    emit(app);
    Ok(snapshot(app))
}

pub fn set_always_on_top(app: &AppHandle, on_top: bool) -> Result<PlayerState, String> {
    if let Some(win) = app.get_webview_window("main") {
        win.set_always_on_top(on_top)
            .map_err(|e| format!("Could not change always-on-top state: {e}"))?;
    }
    {
        let st = app.state::<AppState>();
        st.runtime.lock().state.always_on_top = on_top;
        let mut settings = st.settings.lock();
        settings.always_on_top = on_top;
        st.save_settings();
    }
    emit(app);
    Ok(snapshot(app))
}

/* ------------------------------------------------------------------ */
/* Settings applied live                                               */
/* ------------------------------------------------------------------ */

pub fn apply_settings_live(app: &AppHandle) {
    let st = app.state::<AppState>();
    let settings = st.settings.lock().clone();
    let (engine, active) = {
        let rt = st.runtime.lock();
        (rt.state.engine.clone(), is_active_playback(&rt))
    };
    {
        let mut rt = st.runtime.lock();
        rt.state.volume = settings.volume;
        rt.state.volume_before_mute = if settings.volume > 0.0 { settings.volume } else { rt.state.volume_before_mute };
        rt.state.muted = settings.muted;
    }
    if engine == "mpv" {
        if let Some(h) = active_mpv(app) {
            let _ = h.set_property("volume", json!(settings.volume));
            let _ = h.set_property("mute", json!(settings.muted));
        }
    } else if engine == "vlc" {
        if let Some(h) = active_vlc(app) {
            let _ = h.set_volume(settings.volume);
            let _ = h.set_mute(settings.muted);
        }
    }
    if active {
        apply_native_visibility(app);
    }
    emit(app);
}

/* ------------------------------------------------------------------ */
/* Convenience entry points used by commands and CLI                   */
/* ------------------------------------------------------------------ */

pub fn open_media_paths(app: &AppHandle, paths: Vec<String>, opts: PlayOptions) -> Result<PlayerState, String> {
    play_paths(app, paths, opts)
}

pub fn open_url(app: &AppHandle, url: &str) -> Result<PlayerState, String> {
    let mut url = url.trim().to_string();
    if url.is_empty() {
        return Err("Enter a stream URL first.".into());
    }
    if !url.contains("://") {
        url = format!("https://{url}");
    }
    {
        let st = app.state::<AppState>();
        let mut settings = st.settings.lock();
        settings.recent_streams.retain(|u| u != &url);
        settings.recent_streams.insert(0, url.clone());
        settings.recent_streams.truncate(12);
        drop(settings);
        st.save_settings();
    }
    play_paths(
        app,
        vec![url.clone()],
        PlayOptions {
            title: Some(url),
            ..PlayOptions::default()
        },
    )
}

pub fn open_disc(app: &AppHandle, drive: &str, disc_type: &str) -> Result<PlayerState, String> {
    let drive = drive.trim().trim_end_matches('\\').trim_end_matches('/');
    let letter = drive.chars().last().unwrap_or('D').to_ascii_uppercase();
    if !letter.is_ascii_alphabetic() {
        return Err("Enter a drive letter such as D:".into());
    }
    let (path, title, kind) = match disc_type {
        "bluray" => (format!("bd:///{letter}:"), "Blu-ray disc".to_string(), "video"),
        "audio-cd" => (format!("cdda:///{letter}:"), "Audio CD".to_string(), "audio"),
        "vcd" => (format!("vcd:///{letter}:"), "Video CD".to_string(), "video"),
        _ => (format!("dvd:///{letter}:"), "DVD video".to_string(), "video"),
    };
    {
        let st = app.state::<AppState>();
        let mut rt = st.runtime.lock();
        rt.state.queue = vec![QueueItem {
            path,
            title,
            kind: kind.into(),
            source: match disc_type {
                "bluray" => "bluray".into(),
                _ => "disc".into(),
            },
            ..QueueItem::default()
        }];
        rt.state.queue_index = Some(0);
    }
    start_queue_index(app, 0, None, None, false, None)
}

pub fn open_screen_capture(app: &AppHandle) -> Result<PlayerState, String> {
    {
        let st = app.state::<AppState>();
        let mut rt = st.runtime.lock();
        rt.state.queue = vec![QueueItem {
            path: "screen://".into(),
            title: "Screen capture".into(),
            kind: "video".into(),
            source: "screen".into(),
            ..QueueItem::default()
        }];
        rt.state.queue_index = Some(0);
    }
    start_queue_index(app, 0, None, None, false, None)
}

/// Entry point for files passed on the command line or through a second
/// instance. Unknown flags are ignored.
pub fn open_external_args(app: &AppHandle, args: &[String]) {
    let mut paths = Vec::new();
    for arg in args {
        let a = arg.trim();
        if a.is_empty() || a.starts_with('-') {
            continue;
        }
        if a.contains("://") || Path::new(a).exists() {
            paths.push(a.to_string());
        }
    }
    if !paths.is_empty() {
        let _ = play_paths(
            app,
            paths,
            PlayOptions {
                shuffle: None,
                ..PlayOptions::default()
            },
        );
    }
}
