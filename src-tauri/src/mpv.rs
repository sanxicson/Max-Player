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
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{channel, sync_channel, Receiver, Sender, SyncSender};
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

#[cfg(windows)]
use std::os::windows::io::AsRawHandle;
#[cfg(windows)]
use std::os::windows::process::CommandExt;
#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

#[cfg(windows)]
#[link(name = "kernel32")]
extern "system" {
    fn PeekNamedPipe(
        h_named_pipe: *mut core::ffi::c_void,
        lp_buffer: *mut core::ffi::c_void,
        n_buffer_size: u32,
        lp_bytes_read: *mut u32,
        lp_total_bytes_avail: *mut u32,
        lp_bytes_left_this_message: *mut u32,
    ) -> i32;
}

/// Returns the number of bytes currently available to read from a Windows
/// named-pipe client without blocking.
#[cfg(windows)]
fn pipe_bytes_available(file: &File) -> std::io::Result<u32> {
    let mut available = 0u32;
    let ok = unsafe {
        PeekNamedPipe(
            file.as_raw_handle() as *mut core::ffi::c_void,
            core::ptr::null_mut(),
            0,
            core::ptr::null_mut(),
            &mut available,
            core::ptr::null_mut(),
        )
    };
    if ok == 0 {
        Err(std::io::Error::last_os_error())
    } else {
        Ok(available)
    }
}

#[cfg(not(windows))]
fn pipe_bytes_available(_file: &File) -> std::io::Result<u32> {
    Ok(0)
}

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
    outgoing: Mutex<Sender<String>>,
    pending: Arc<Mutex<HashMap<u64, SyncSender<Value>>>>,
    next_request_id: AtomicU64,
    shutdown: Arc<AtomicBool>,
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

        let pending: Arc<Mutex<HashMap<u64, SyncSender<Value>>>> =
            Arc::new(Mutex::new(HashMap::new()));
        let (event_tx, event_rx) = std::sync::mpsc::channel::<Value>();
        let (outgoing_tx, outgoing_rx) = channel::<String>();
        let shutdown = Arc::new(AtomicBool::new(false));

        // One I/O thread owns the synchronous pipe handle. Windows serializes
        // operations on a synchronous pipe file object, so a blocking read on a
        // duplicated handle can block writes from another thread. PeekNamedPipe
        // lets this single thread poll for input while also writing commands.
        let io_pending = pending.clone();
        let io_events = event_tx.clone();
        let io_shutdown = shutdown.clone();
        thread::Builder::new()
            .name(format!("mpv-io-{}", opts.id))
            .spawn(move || {
                let mut file = pipe;
                let mut incoming: Vec<u8> = Vec::with_capacity(16 * 1024);
                let mut read_buf = [0u8; 16 * 1024];

                'io: loop {
                    if io_shutdown.load(Ordering::SeqCst) {
                        break 'io;
                    }

                    // Prefer commands that are already queued, then block very
                    // briefly waiting for the next one.
                    match outgoing_rx.recv_timeout(Duration::from_millis(2)) {
                        Ok(line) => {
                            if file.write_all(line.as_bytes()).is_err() {
                                break 'io;
                            }
                        }
                        Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {}
                        Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => break 'io,
                    }
                    while let Ok(line) = outgoing_rx.try_recv() {
                        if file.write_all(line.as_bytes()).is_err() {
                            break 'io;
                        }
                    }

                    let available = match pipe_bytes_available(&file) {
                        Ok(n) => n as usize,
                        Err(_) => break 'io,
                    };
                    if available > 0 {
                        let to_read = available.min(read_buf.len());
                        match file.read(&mut read_buf[..to_read]) {
                            Ok(0) => break 'io,
                            Ok(n) => incoming.extend_from_slice(&read_buf[..n]),
                            Err(_) => break 'io,
                        }

                        while let Some(newline) = incoming.iter().position(|b| *b == b'\n') {
                            let line_bytes: Vec<u8> = incoming.drain(..=newline).collect();
                            let line = String::from_utf8_lossy(&line_bytes[..newline]);
                            let line = line.trim();
                            if line.is_empty() {
                                continue;
                            }
                            let value: Value = match serde_json::from_str(line) {
                                Ok(v) => v,
                                Err(_) => continue,
                            };
                            if let Some(request_id) =
                                value.get("request_id").and_then(Value::as_u64)
                            {
                                if let Some(tx) = io_pending.lock().remove(&request_id) {
                                    let _ = tx.try_send(value);
                                }
                            } else if let Some(event_name) =
                                value.get("event").and_then(Value::as_str)
                            {
                                if event_name != "property-change" {
                                }
                                let _ = io_events.send(value);
                            }
                        }
                    }
                }

                // Pipe closure usually means the mpv process went away.
                let _ = io_events.send(json!({ "event": "maxplayer-pipe-closed" }));
            })
            .map_err(|e| format!("could not start mpv I/O thread: {e}"))?;

        let handle = Arc::new(MpvHandle {
            id: opts.id,
            pid,
            exe: opts.exe.clone(),
            child: Mutex::new(Some(child)),
            outgoing: Mutex::new(outgoing_tx),
            pending,
            next_request_id: AtomicU64::new(1),
            shutdown,
        });

        Ok((handle, event_rx))
    }

    pub fn command(&self, command: Value) -> Result<Value, String> {
        if self.shutdown.load(Ordering::SeqCst) {
            return Err("mpv has been shut down".into());
        }
        let request_id = self.next_request_id.fetch_add(1, Ordering::SeqCst);
        let (tx, rx) = sync_channel::<Value>(1);
        self.pending.lock().insert(request_id, tx);
        let payload = format!("{}\n", json!({ "command": command, "request_id": request_id }));
        if let Err(e) = self.outgoing.lock().send(payload) {
            self.pending.lock().remove(&request_id);
            return Err(format!("mpv IPC writer is closed: {e}"));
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
        // The I/O thread observes the shutdown flag; killing mpv also causes
        // any pending pipe read to fail and the thread to exit.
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
