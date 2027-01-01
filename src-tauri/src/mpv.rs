//! mpv process management and JSON IPC client.
//!
//! mpv is launched with `--input-ipc-server` on a private named pipe. The
//! engine is controlled exclusively through IPC, giving us the full mpv
//! command/property surface rather than a limited wrapper.

use crate::models::Settings;
use crate::store::split_command_line;
use parking_lot::Mutex;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::fs::{File, OpenOptions};
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{sync_channel, Receiver, SyncSender};
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

#[cfg(windows)]
use std::os::windows::process::CommandExt;
#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// Properties that Max Player observes for the unified player state.
pub const OBSERVED_PROPERTIES: &[(&str, &str)] = &[
    ("time-pos", "timePos"),
    ("duration", "duration"),
    ("pause", "pause"),
    ("volume", "volume"),
    ("mute", "mute"),
    ("speed", "speed"),
    ("media-title", "mediaTitle"),
    ("track-list", "trackList"),
    ("chapter-list", "chapterList"),
    ("sub-delay", "subDelay"),
    ("audio-delay", "audioDelay"),
    ("video-aspect-override", "aspect"),
    ("video-zoom", "videoZoom"),
    ("video-params", "videoParams"),
    ("hwdec-current", "hwdecCurrent"),
    ("video-codec", "videoCodec"),
    ("audio-codec-name", "audioCodec"),
    ("estimated-vf-fps", "estimatedFps"),
    ("ab-loop-a", "abLoopA"),
    ("ab-loop-b", "abLoopB"),
    ("paused-for-cache", "pausedForCache"),
    ("cache-buffering-state", "cacheBufferingState"),
    ("seekable", "seekable"),
    ("eof-reached", "eofReached"),
    ("path", "mpvPath"),
];

pub struct MpvSpawnOptions {
    pub id: u64,
    pub exe: PathBuf,
    pub hwnd: isize,
    pub embedded: bool,
    pub settings: Settings,
    pub config_dir: PathBuf,
    pub log_dir: PathBuf,
    pub screenshot_dir: PathBuf,
}

pub struct MpvHandle {
    pub id: u64,
    pub pid: u32,
    pub exe: PathBuf,
    child: Mutex<Option<Child>>,
    writer: Mutex<Option<File>>,
    pending: Arc<Mutex<HashMap<u64, SyncSender<Value>>>>,
    next_request_id: AtomicU64,
    shutdown: AtomicBool,
}

impl MpvHandle {
    pub fn spawn(opts: MpvSpawnOptions) -> Result<(Arc<MpvHandle>, Receiver<Value>), String> {
        let _ = std::fs::create_dir_all(&opts.config_dir);
        let _ = std::fs::create_dir_all(&opts.log_dir);
        let _ = std::fs::create_dir_all(&opts.screenshot_dir);

        let pipe_name = format!("maxplayer-mpv-{}-{}", std::process::id(), opts.id);
        let pipe_path = format!(r"\\.\pipe\{pipe_name}");
        let mut args: Vec<std::ffi::OsString> = Vec::new();
        let mut push = |s: String| args.push(s.into());

        push(format!("--config-dir={}", opts.config_dir.to_string_lossy()));
        push("--idle=yes".into());
        push("--keep-open=yes".into());
        push("--force-window=yes".into());
        push(format!("--input-ipc-server={pipe_path}"));
        push("--no-input-terminal".into());
        push("--load-scripts=yes".into());
        push("--save-position-on-quit=no".into());
        push("--resume-playback=no".into());
        push("--audio-display=no".into());
        push("--osd-level=1".into());
        push("--osd-on-seek=no".into());
        push("--msg-level=all=info".into());
        push(format!("--log-file={}", opts.log_dir.join("mpv.log").to_string_lossy()));
        push(format!(
            "--screenshot-directory={}",
            opts.screenshot_dir.to_string_lossy()
        ));
        push("--screenshot-template=maxplayer-%F-%03n".into());

        if opts.embedded && opts.hwnd != 0 {
            push("--osc=no".into());
            push("--input-default-bindings=no".into());
            push(format!("--wid={}", opts.hwnd));
            push("--vo=gpu-next".into());
        } else {
            push("--osc=yes".into());
            push("--force-window=immediate".into());
            push("--vo=gpu-next".into());
        }

        let hwdec = if opts.settings.hardware_decoding {
            match opts.settings.hwdec.as_str() {
                "auto" | "auto-safe" | "auto-copy" | "d3d11va" | "d3d11va-copy" | "dxva2"
                | "dxva2-copy" | "none" => opts.settings.hwdec.as_str(),
                _ => "auto-safe",
            }
        } else {
            "no"
        };
        push(format!("--hwdec={hwdec}"));

        match opts.settings.gpu_api.as_str() {
            "d3d11" => {
                push("--gpu-api=d3d11".into());
                push("--gpu-context=d3d11".into());
            }
            "vulkan" => {
                push("--gpu-api=vulkan".into());
            }
            _ => {}
        }

        push(format!("--volume={}", opts.settings.volume.clamp(0.0, 150.0)));
        push(format!(
            "--mute={}",
            if opts.settings.muted { "yes" } else { "no" }
        ));
        push(format!(
            "--speed={}",
            opts.settings.playback_speed.clamp(0.01, 100.0)
        ));

        if !opts.settings.audio_device.trim().is_empty() {
            push(format!("--audio-device={}", opts.settings.audio_device.trim()));
        }

        // User supplied extra arguments are appended last so advanced users can
        // override defaults where mpv allows it.
        for a in split_command_line(&opts.settings.extra_mpv_args.join(" ")) {
            args.push(a.into());
        }

        let mut cmd = Command::new(&opts.exe);
        if let Some(dir) = opts.exe.parent() {
            cmd.current_dir(dir);
        }
        cmd.args(&args)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        #[cfg(windows)]
        cmd.creation_flags(CREATE_NO_WINDOW);

        let mut child = cmd
            .spawn()
            .map_err(|e| format!("could not start mpv ({}): {e}", opts.exe.display()))?;
        let pid = child.id();

        // Wait for mpv to create the IPC pipe.
        let deadline = Instant::now() + Duration::from_secs(10);
        let pipe = loop {
            match OpenOptions::new().read(true).write(true).open(&pipe_path) {
                Ok(f) => break f,
                Err(e) => {
                    if let Ok(Some(status)) = child.try_wait() {
                        return Err(format!("mpv exited before IPC was ready ({status})"));
                    }
                    if Instant::now() >= deadline {
                        let _ = child.kill();
                        let _ = child.wait();
                        return Err(format!("timed out waiting for mpv IPC ({e})"));
                    }
                    thread::sleep(Duration::from_millis(40));
                }
            }
        };

        let reader_file = pipe
            .try_clone()
            .map_err(|e| format!("could not clone mpv IPC handle: {e}"))?;

        let pending: Arc<Mutex<HashMap<u64, SyncSender<Value>>>> =
            Arc::new(Mutex::new(HashMap::new()));
        let (event_tx, event_rx) = std::sync::mpsc::channel::<Value>();

        let handle = Arc::new(MpvHandle {
            id: opts.id,
            pid,
            exe: opts.exe.clone(),
            child: Mutex::new(Some(child)),
            writer: Mutex::new(Some(pipe)),
            pending: pending.clone(),
            next_request_id: AtomicU64::new(1),
            shutdown: AtomicBool::new(false),
        });

        // Reader thread: routes responses to waiting commands and forwards
        // unsolicited events to the player worker.
        let reader_pending = pending;
        let reader_tx = event_tx.clone();
        thread::Builder::new()
            .name(format!("mpv-reader-{}", opts.id))
            .spawn(move || {
                let reader = BufReader::new(reader_file);
                for line in reader.lines() {
                    let line = match line {
                        Ok(l) => l,
                        Err(_) => break,
                    };
                    if line.trim().is_empty() {
                        continue;
                    }
                    let value: Value = match serde_json::from_str(&line) {
                        Ok(v) => v,
                        Err(_) => continue,
                    };
                    if let Some(request_id) = value.get("request_id").and_then(Value::as_u64) {
                        if let Some(tx) = reader_pending.lock().remove(&request_id) {
                            let _ = tx.try_send(value);
                        }
                    } else if value.get("event").is_some() {
                        let _ = reader_tx.send(value);
                    }
                }
                // EOF on the pipe means the mpv process went away.
                let _ = reader_tx.send(json!({ "event": "maxplayer-pipe-closed" }));
            })
            .map_err(|e| format!("could not start mpv reader thread: {e}"))?;

        Ok((handle, event_rx))
    }

    pub fn command(&self, command: Value) -> Result<Value, String> {
        if self.shutdown.load(Ordering::SeqCst) {
            return Err("mpv has been shut down".into());
        }
        let request_id = self.next_request_id.fetch_add(1, Ordering::SeqCst);
        let (tx, rx) = sync_channel::<Value>(1);
        self.pending.lock().insert(request_id, tx);
        let payload = json!({ "command": command, "request_id": request_id });
        {
            let mut guard = self.writer.lock();
            let writer = guard.as_mut().ok_or_else(|| "mpv IPC is closed".to_string())?;
            let line = format!("{payload}\n");
            if let Err(e) = writer.write_all(line.as_bytes()).and_then(|_| writer.flush()) {
                self.pending.lock().remove(&request_id);
                return Err(format!("mpv IPC write failed: {e}"));
            }
        }
        match rx.recv_timeout(Duration::from_secs(8)) {
            Ok(value) => {
                let error = value
                    .get("error")
                    .and_then(Value::as_str)
                    .unwrap_or("success");
                if error == "success" {
                    Ok(value.get("data").cloned().unwrap_or(Value::Null))
                } else {
                    Err(format!("mpv command failed: {error}"))
                }
            }
            Err(_) => {
                self.pending.lock().remove(&request_id);
                Err("mpv IPC request timed out".into())
            }
        }
    }

    pub fn set_property(&self, name: &str, value: Value) -> Result<Value, String> {
        self.command(json!(["set_property", name, value]))
    }

    pub fn get_property(&self, name: &str) -> Result<Value, String> {
        self.command(json!(["get_property", name]))
    }

    pub fn observe_property(&self, id: u64, name: &str) {
        let _ = self.command(json!(["observe_property", id, name]));
    }

    pub fn is_alive(&self) -> bool {
        if self.shutdown.load(Ordering::SeqCst) {
            return false;
        }
        let mut guard = self.child.lock();
        match guard.as_mut() {
            Some(child) => match child.try_wait() {
                Ok(None) => true,
                _ => false,
            },
            None => false,
        }
    }

    pub fn shutdown(&self) {
        if self.shutdown.swap(true, Ordering::SeqCst) {
            return;
        }
        // Closing the writer lets the reader finish once mpv exits.
        self.writer.lock().take();
        if let Some(mut child) = self.child.lock().take() {
            let _ = child.kill();
            let _ = child.wait();
        }
        self.pending.lock().clear();
    }
}

impl Drop for MpvHandle {
    fn drop(&mut self) {
        self.shutdown();
    }
}

/// Returns true if the given path looks like an executable we can launch.
#[allow(dead_code)]
pub fn validate_exe(exe: &Path) -> bool {
    exe.is_file()
}
