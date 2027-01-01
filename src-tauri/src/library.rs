//! Media library scanning. Files are discovered with walkdir and audio/video
//! tags plus embedded cover art are read with lofty.

use crate::models::*;
use crate::player::{decorate_library, is_audio_ext, is_video_ext};
use crate::store::*;
use lofty::file::{AudioFile, TaggedFileExt};
use lofty::probe::Probe;
use lofty::tag::Accessor;
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;
use tauri::{AppHandle, Emitter, Manager};

const MAX_FILES: usize = 50_000;
const MAX_COVER_BYTES: usize = 12 * 1024 * 1024;

#[derive(Default)]
struct TagData {
    title: Option<String>,
    artist: Option<String>,
    album: Option<String>,
    year: Option<u32>,
    genre: Option<String>,
    duration: Option<f64>,
    picture: Option<(Vec<u8>, String)>,
}

fn clean_title(stem: &str) -> String {
    let mut s = stem.replace(['_', '.'], " ");
    while s.contains("  ") {
        s = s.replace("  ", " ");
    }
    s.trim().to_string()
}

fn read_tags(path: &Path) -> TagData {
    let mut data = TagData::default();
    let probed = match Probe::open(path) {
        Ok(p) => match p.read() {
            Ok(t) => t,
            Err(_) => return data,
        },
        Err(_) => return data,
    };
    let props = probed.properties();
    let dur = props.duration().as_secs_f64();
    if dur.is_finite() && dur > 0.0 {
        data.duration = Some(dur);
    }
    let tag = probed.primary_tag().or_else(|| probed.first_tag());
    if let Some(tag) = tag {
        data.title = tag.title().map(|c| c.to_string()).filter(|t| !t.trim().is_empty());
        data.artist = tag.artist().map(|c| c.to_string()).filter(|t| !t.trim().is_empty());
        data.album = tag.album().map(|c| c.to_string()).filter(|t| !t.trim().is_empty());
        data.year = tag.year();
        data.genre = tag.genre().map(|c| c.to_string()).filter(|t| !t.trim().is_empty());
        if let Some(pic) = tag.pictures().first() {
            let bytes = pic.data();
            if !bytes.is_empty() && bytes.len() <= MAX_COVER_BYTES {
                let mime = pic
                    .mime_type()
                    .map(|m| format!("{m:?}").to_lowercase())
                    .unwrap_or_default();
                let ext = if mime.contains("png") {
                    "png"
                } else if mime.contains("webp") {
                    "webp"
                } else if mime.contains("gif") {
                    "gif"
                } else {
                    "jpg"
                };
                data.picture = Some((bytes.to_vec(), ext.to_string()));
            }
        }
    }
    data
}

fn sidecar_cover(path: &Path, id: &str, covers_dir: &Path) -> Option<String> {
    let parent = path.parent()?;
    let stem = path.file_stem()?.to_string_lossy().to_string();
    let candidates = [
        format!("{stem}.jpg"),
        format!("{stem}.png"),
        "folder.jpg".to_string(),
        "folder.png".to_string(),
        "cover.jpg".to_string(),
        "cover.png".to_string(),
        "poster.jpg".to_string(),
        "poster.png".to_string(),
    ];
    for name in candidates {
        let cand = parent.join(&name);
        if cand.is_file() {
            // Reuse sidecar files directly through the asset protocol. They are
            // inside the user's media folders, which the asset scope allows.
            let _ = id;
            let _ = covers_dir;
            return Some(cand.to_string_lossy().to_string());
        }
    }
    None
}

fn is_ignored_dir(name: &str) -> bool {
    let lower = name.to_lowercase();
    name.starts_with('.')
        || lower == "$recycle.bin"
        || lower == "system volume information"
        || lower == "node_modules"
        || lower == "__pycache__"
}

fn scan_folder(folder: &Path, out: &mut Vec<(PathBuf, String, u64, u64)>) {
    let walker = walkdir::WalkDir::new(folder)
        .max_depth(9)
        .follow_links(false)
        .into_iter()
        .filter_entry(|e| {
            if e.depth() == 0 {
                return true;
            }
            if e.file_type().is_dir() {
                return e
                    .file_name()
                    .to_str()
                    .map(|n| !is_ignored_dir(n))
                    .unwrap_or(true);
            }
            true
        });
    for entry in walker.flatten() {
        if out.len() >= MAX_FILES {
            break;
        }
        if !entry.file_type().is_file() {
            continue;
        }
        let path = entry.path();
        let Some(ext) = path.extension().and_then(|e| e.to_str()).map(|e| e.to_lowercase()) else {
            continue;
        };
        let kind = if is_video_ext(&ext) {
            "video"
        } else if is_audio_ext(&ext) {
            "audio"
        } else {
            continue;
        };
        let meta = match entry.metadata() {
            Ok(m) => m,
            Err(_) => continue,
        };
        let modified = meta
            .modified()
            .ok()
            .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
            .map(|d| d.as_secs())
            .unwrap_or(0);
        out.push((path.to_path_buf(), kind.to_string(), meta.len(), modified));
    }
}

/// Rescan every configured library folder and merge the results with existing
/// items (preserving favourites, play counts and cached covers).
pub fn scan_library(app: &AppHandle) -> Result<LibraryPayload, String> {
    let st = app.state::<AppState>();
    let folders = {
        let mut lib = st.library.lock();
        lib.folders.retain(|f| Path::new(f).is_dir());
        lib.scanning = true;
        lib.folders.clone()
    };
    {
        let lib = st.library.lock().clone();
        let _ = app.emit("library-scan", &lib);
    }
    let _ = app.emit("library-scanning", true);

    let mut found: Vec<(PathBuf, String, u64, u64)> = Vec::new();
    for folder in &folders {
        scan_folder(Path::new(folder), &mut found);
    }

    let st = app.state::<AppState>();
    let covers_dir = st.covers_dir();
    let _ = fs::create_dir_all(&covers_dir);

    let old_items: HashMap<String, MediaItem> = {
        let lib = st.library.lock();
        lib.items
            .iter()
            .map(|i| (i.path.to_lowercase(), i.clone()))
            .collect()
    };

    let now = now_ts();
    let mut new_items: Vec<MediaItem> = Vec::new();
    let mut seen: HashSet<String> = HashSet::new();
    let mut added = 0usize;

    for (path, kind, size, modified) in found {
        let path_str = path.to_string_lossy().to_string();
        let key = path_str.to_lowercase();
        if !seen.insert(key.clone()) {
            continue;
        }
        if let Some(existing) = old_items.get(&key) {
            let mut item = existing.clone();
            item.size = size;
            item.modified = modified;
            item.kind = kind.clone();
            item.ext = path
                .extension()
                .and_then(|e| e.to_str())
                .unwrap_or("")
                .to_lowercase();
            item.folder = path
                .parent()
                .map(|p| p.to_string_lossy().to_string());
            // Refresh cover if the cached file disappeared.
            if let Some(c) = &item.cover {
                if !Path::new(c).is_file() {
                    item.cover = None;
                }
            }
            new_items.push(item);
            continue;
        }

        let id = path_id(&path_str);
        let ext = path
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("")
            .to_lowercase();
        let stem = path
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("Untitled");
        let tags = read_tags(&path);

        let mut cover = sidecar_cover(&path, &id, &covers_dir);
        if cover.is_none() {
            if let Some((bytes, pic_ext)) = tags.picture {
                let target = covers_dir.join(format!("{id}.{pic_ext}"));
                if fs::write(&target, &bytes).is_ok() {
                    cover = Some(target.to_string_lossy().to_string());
                }
            }
        }

        let title = tags
            .title
            .unwrap_or_else(|| clean_title(stem));
        new_items.push(MediaItem {
            id,
            path: path_str,
            title: if title.trim().is_empty() { clean_title(stem) } else { title },
            kind,
            ext,
            size,
            modified,
            duration: tags.duration,
            artist: tags.artist,
            album: tags.album,
            year: tags.year,
            genre: tags.genre,
            folder: path.parent().map(|p| p.to_string_lossy().to_string()),
            cover,
            added_at: now,
            last_played: None,
            play_count: 0,
            favorite: false,
            resume: None,
        });
        added += 1;
    }

    // Favourites and recently added ordering are more useful than raw walk order.
    new_items.sort_by(|a, b| {
        b.favorite
            .cmp(&a.favorite)
            .then(b.added_at.cmp(&a.added_at))
            .then(a.title.to_lowercase().cmp(&b.title.to_lowercase()))
    });

    let removed = old_items
        .keys()
        .filter(|k| !seen.contains(*k))
        .count();
    let total = new_items.len();

    let resume = st.resume.lock().clone();
    for item in &mut new_items {
        item.resume = resume.get(&item.path.to_lowercase()).map(|r| r.position);
    }

    {
        let mut lib = st.library.lock();
        lib.items = new_items;
        lib.last_scan = Some(now);
        lib.scanning = false;
    }
    st.save_library();

    let library = decorate_library(app);
    let _ = app.emit("library-updated", &library);
    let _ = app.emit("library-scanning", false);

    Ok(LibraryPayload {
        library,
        added,
        removed,
        total,
    })
}

pub fn add_library_folders(app: &AppHandle, paths: Vec<String>) -> Result<LibraryPayload, String> {
    {
        let st = app.state::<AppState>();
        let mut lib = st.library.lock();
        for p in paths {
            let pb = PathBuf::from(&p);
            if pb.is_dir() {
                let s = pb.to_string_lossy().to_string();
                if !lib.folders.iter().any(|f| f.eq_ignore_ascii_case(&s)) {
                    lib.folders.push(s);
                }
            }
        }
    }
    scan_library(app)
}

pub fn remove_library_folder(app: &AppHandle, folder: &str) -> Result<LibraryPayload, String> {
    {
        let st = app.state::<AppState>();
        let mut lib = st.library.lock();
        lib.folders.retain(|f| !f.eq_ignore_ascii_case(folder));
    }
    scan_library(app)
}

/// Remove items that live under a folder from the library without touching
/// the files themselves.
pub fn forget_items_under(app: &AppHandle, folder: &str) -> usize {
    let st = app.state::<AppState>();
    let prefix = folder.trim_end_matches(['\\', '/']).to_lowercase();
    let mut lib = st.library.lock();
    let before = lib.items.len();
    lib.items.retain(|i| {
        let p = i.path.to_lowercase();
        !(p == prefix || p.starts_with(&format!("{prefix}\\")) || p.starts_with(&format!("{prefix}/")))
    });
    let removed = before - lib.items.len();
    drop(lib);
    if removed > 0 {
        st.save_library();
        let _ = app.emit("library-updated", decorate_library(app));
    }
    removed
}

/// Save a cover path and duration discovered during playback for a library item.
pub fn update_item_after_playback(app: &AppHandle, id: &str, cover: Option<String>, duration: Option<f64>) {
    let st = app.state::<AppState>();
    let mut changed = false;
    {
        let mut lib = st.library.lock();
        if let Some(item) = lib.items.iter_mut().find(|i| i.id == id) {
            if let Some(c) = cover {
                if item.cover.as_deref() != Some(c.as_str()) {
                    item.cover = Some(c);
                    changed = true;
                }
            }
            if let Some(d) = duration {
                if d > 0.0 && item.duration.map(|old| (old - d).abs() > 1.0).unwrap_or(true) {
                    item.duration = Some(d);
                    // Keep the resume entry's duration in sync as well.
                    let mut resume = st.resume.lock();
                    if let Some(entry) = resume.get_mut(&item.path.to_lowercase()) {
                        entry.duration = d;
                    }
                    changed = true;
                }
            }
        }
    }
    if changed {
        st.save_library();
        let _ = app.emit("library-updated", decorate_library(app));
    }
}
