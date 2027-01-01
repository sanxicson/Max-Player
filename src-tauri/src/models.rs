use serde::{Deserialize, Serialize};
use std::collections::HashMap;

/* ------------------------------------------------------------------ */
/* Settings                                                            */
/* ------------------------------------------------------------------ */

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase", default)]
pub struct Settings {
    /// system | dark | light
    pub theme: String,
    /// Accent colour as #rrggbb
    pub accent: String,
    /// auto | mpv | vlc
    pub engine_preference: String,
    /// Fall back to VLC automatically when mpv cannot start or cannot play a file.
    pub auto_fallback: bool,
    /// Embed mpv video under the Max Player interface.
    pub embedded_video: bool,
    /// Embed VLC video under the Max Player interface when VLC is used.
    pub embed_vlc: bool,
    /// auto-safe | auto | d3d11va | dxva2 | none
    pub hwdec: String,
    /// auto | d3d11 | vulkan
    pub gpu_api: String,
    pub volume: f64,
    pub muted: bool,
    pub playback_speed: f64,
    pub remember_position: bool,
    pub resume_min_secs: f64,
    /// Do not offer to resume in the last 5% of a video.
    pub resume_end_margin: f64,
    /// Empty means Pictures/Max Player.
    pub screenshot_dir: String,
    pub auto_load_subtitles: bool,
    pub subtitle_language: String,
    pub subtitle_font_size: u32,
    /// Additional command line options passed to mpv on every launch.
    pub extra_mpv_args: Vec<String>,
    /// Additional command line options passed to VLC on every launch.
    pub extra_vlc_args: Vec<String>,
    /// Empty means mpv's default audio output.
    pub audio_device: String,
    pub always_on_top: bool,
    pub hardware_decoding: bool,
    /// Recently opened network streams (newest first).
    pub recent_streams: Vec<String>,
    pub show_engine_badge: bool,
    pub seek_step_secs: f64,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            theme: "dark".into(),
            accent: "#7c5cff".into(),
            engine_preference: "auto".into(),
            auto_fallback: true,
            embedded_video: true,
            embed_vlc: true,
            hwdec: "auto-safe".into(),
            gpu_api: "auto".into(),
            volume: 80.0,
            muted: false,
            playback_speed: 1.0,
            remember_position: true,
            resume_min_secs: 15.0,
            resume_end_margin: 0.95,
            screenshot_dir: String::new(),
            auto_load_subtitles: true,
            subtitle_language: "en,eng,english".into(),
            subtitle_font_size: 44,
            extra_mpv_args: Vec::new(),
            extra_vlc_args: Vec::new(),
            audio_device: String::new(),
            always_on_top: false,
            hardware_decoding: true,
            recent_streams: Vec::new(),
            show_engine_badge: true,
            seek_step_secs: 5.0,
        }
    }
}

/* ------------------------------------------------------------------ */
/* Library                                                             */
/* ------------------------------------------------------------------ */

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct MediaItem {
    pub id: String,
    pub path: String,
    pub title: String,
    /// video | audio
    pub kind: String,
    pub ext: String,
    pub size: u64,
    pub modified: u64,
    pub duration: Option<f64>,
    pub artist: Option<String>,
    pub album: Option<String>,
    pub year: Option<u32>,
    pub genre: Option<String>,
    pub folder: Option<String>,
    /// Absolute path to a cached cover image (embedded art or sidecar image).
    pub cover: Option<String>,
    pub added_at: i64,
    pub last_played: Option<i64>,
    pub play_count: u32,
    pub favorite: bool,
    /// Last known playback position in seconds.
    pub resume: Option<f64>,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct Library {
    pub items: Vec<MediaItem>,
    pub folders: Vec<String>,
    pub last_scan: Option<i64>,
    pub scanning: bool,
}

/* ------------------------------------------------------------------ */
/* Playlists                                                           */
/* ------------------------------------------------------------------ */

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct Playlist {
    pub id: String,
    pub name: String,
    /// Paths, URLs or MRLs.
    pub items: Vec<String>,
    pub created_at: i64,
    pub updated_at: i64,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct PlaylistsFile {
    pub playlists: Vec<Playlist>,
}

/* ------------------------------------------------------------------ */
/* Resume state                                                        */
/* ------------------------------------------------------------------ */

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct ResumeEntry {
    pub position: f64,
    pub duration: f64,
    pub updated_at: i64,
}

pub type ResumeMap = HashMap<String, ResumeEntry>;

/* ------------------------------------------------------------------ */
/* Player                                                              */
/* ------------------------------------------------------------------ */

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct QueueItem {
    /// Path, URL or MRL passed to the playback engine.
    pub path: String,
    pub title: String,
    /// video | audio | stream | disc
    pub kind: String,
    /// local | url | dvd | bluray | audio-cd | screen
    pub source: String,
    /// Library id when the item came from the library.
    pub media_id: Option<String>,
    pub duration: Option<f64>,
    pub artist: Option<String>,
    pub album: Option<String>,
    pub cover: Option<String>,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct TrackInfo {
    pub id: i64,
    /// audio | video | sub
    pub kind: String,
    pub title: Option<String>,
    pub lang: Option<String>,
    pub codec: Option<String>,
    pub selected: bool,
    pub external: bool,
    pub default: bool,
    pub forced: bool,
    pub channels: Option<u32>,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct Chapter {
    pub index: usize,
    pub title: String,
    pub time: f64,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase", default)]
pub struct PlayerState {
    /// Stopped at startup; after the first play: stopped | loading | playing | paused | buffering | error
    pub status: String,
    /// mpv | vlc | "" (nothing started yet)
    pub engine: String,
    /// True when VLC was started because mpv failed.
    pub fallback_active: bool,
    /// True when mpv/VLC video is rendered inside the Max Player window.
    pub embedded: bool,
    pub paused: bool,
    pub ended: bool,
    pub position: f64,
    pub duration: f64,
    pub volume: f64,
    pub muted: bool,
    pub rate: f64,
    pub title: String,
    pub path: String,
    /// video | audio | stream | disc | ""
    pub kind: String,
    pub media_id: Option<String>,
    pub artist: Option<String>,
    pub album: Option<String>,
    pub cover: Option<String>,
    pub queue: Vec<QueueItem>,
    pub queue_index: Option<usize>,
    pub shuffle: bool,
    /// off | one | all
    pub repeat_mode: String,
    pub audio_tracks: Vec<TrackInfo>,
    pub video_tracks: Vec<TrackInfo>,
    pub subtitle_tracks: Vec<TrackInfo>,
    pub current_audio: Option<i64>,
    pub current_video: Option<i64>,
    pub current_subtitle: Option<i64>,
    pub chapters: Vec<Chapter>,
    pub subtitle_delay: f64,
    pub audio_delay: f64,
    /// "auto" or a ratio such as "16:9"
    pub aspect: String,
    /// "auto" or mpv's --video-crop string
    pub crop: String,
    pub hwdec_current: String,
    pub video_codec: Option<String>,
    pub audio_codec: Option<String>,
    pub resolution: Option<String>,
    pub fps: Option<f64>,
    pub ab_loop_a: Option<f64>,
    pub ab_loop_b: Option<f64>,
    pub buffering: bool,
    pub buffering_percent: Option<f64>,
    pub seekable: bool,
    pub fullscreen: bool,
    pub always_on_top: bool,
    pub message: Option<String>,
    /// Playback rate/settings active for this session
    pub volume_before_mute: f64,
}

impl Default for PlayerState {
    fn default() -> Self {
        Self {
            status: "stopped".into(),
            engine: String::new(),
            fallback_active: false,
            embedded: false,
            paused: false,
            ended: false,
            position: 0.0,
            duration: 0.0,
            volume: 80.0,
            muted: false,
            rate: 1.0,
            title: String::new(),
            path: String::new(),
            kind: String::new(),
            media_id: None,
            artist: None,
            album: None,
            cover: None,
            queue: Vec::new(),
            queue_index: None,
            shuffle: false,
            repeat_mode: "off".into(),
            audio_tracks: Vec::new(),
            video_tracks: Vec::new(),
            subtitle_tracks: Vec::new(),
            current_audio: None,
            current_video: None,
            current_subtitle: None,
            chapters: Vec::new(),
            subtitle_delay: 0.0,
            audio_delay: 0.0,
            aspect: "auto".into(),
            crop: "auto".into(),
            hwdec_current: String::new(),
            video_codec: None,
            audio_codec: None,
            resolution: None,
            fps: None,
            ab_loop_a: None,
            ab_loop_b: None,
            buffering: false,
            buffering_percent: None,
            seekable: true,
            fullscreen: false,
            always_on_top: false,
            message: None,
            volume_before_mute: 80.0,
        }
    }
}

/* ------------------------------------------------------------------ */
/* Engines                                                             */
/* ------------------------------------------------------------------ */

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
#[serde(rename_all = "camelCase")]
pub struct EngineInfo {
    pub id: String,
    pub name: String,
    pub available: bool,
    pub version: Option<String>,
    pub path: Option<String>,
    pub bundled: bool,
    pub role: String,
    pub description: String,
}

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Bootstrap {
    pub settings: Settings,
    pub library: Library,
    pub playlists: Vec<Playlist>,
    pub player: PlayerState,
    pub engines: Vec<EngineInfo>,
    pub app_version: String,
    pub data_dir: String,
    pub mpv_conf: String,
    pub mpv_input_conf: String,
    pub resume_count: usize,
    pub os: String,
}

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct LibraryPayload {
    pub library: Library,
    pub added: usize,
    pub removed: usize,
    pub total: usize,
}

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct PathsPayload {
    pub data_dir: String,
    pub mpv_conf: String,
    pub mpv_input_conf: String,
    pub screenshot_dir: String,
    pub log_dir: String,
}

#[derive(Deserialize, Clone, Debug, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct PlayOptions {
    pub start_index: Option<usize>,
    pub start_seconds: Option<f64>,
    pub shuffle: Option<bool>,
    pub title: Option<String>,
}

#[derive(Deserialize, Debug, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct QueueAddOptions {
    pub next: bool,
}
