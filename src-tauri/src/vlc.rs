//! VLC fallback engine driven through VLC's built-in HTTP interface.
//!
//! VLC is launched with `--extraintf=http` on a random loopback port and
//! controlled through `/requests/status.xml`, polled for state. When embedded
//! it runs with `--intf=dummy --drawable-hwnd=<hwnd>` so its video output is
//! rendered directly into the Max Player host window.

use crate::models::{Chapter, Settings, TrackInfo};
use crate::store::split_command_line;
use base64::Engine as _;
use parking_lot::Mutex;
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

#[cfg(windows)]
use std::os::windows::process::CommandExt;
#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

pub struct VlcSpawnOptions {
    pub id: u64,
    pub exe: PathBuf,
    pub hwnd: isize,
    pub embedded: bool,
    pub settings: Settings,
    pub log_dir: PathBuf,
}

pub struct VlcHandle {
    pub id: u64,
    pub pid: u32,
    pub port: u16,
    password: String,
    child: Mutex<Option<Child>>,
    shutdown: AtomicBool,
    agent: ureq::Agent,
}

#[derive(Clone, Debug, Default)]
pub struct VlcStatus {
    pub state: String,
    pub time: f64,
    pub length: f64,
    pub volume: f64,
    pub rate: f64,
    pub title: Option<String>,
    pub artist: Option<String>,
    pub album: Option<String>,
    pub video_codec: Option<String>,
    pub audio_codec: Option<String>,
    pub resolution: Option<String>,
    pub filename: Option<String>,
}

fn pick_free_port() -> u16 {
    if let Ok(listener) = std::net::TcpListener::bind("127.0.0.1:0") {
        if let Ok(addr) = listener.local_addr() {
            return addr.port();
        }
    }
    18080
}

fn random_password() -> String {
    // No cryptography required: the HTTP interface is bound to loopback and
    // only lives as long as the app.
    let mut seed = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos() as u64)
        .unwrap_or(0)
        ^ ((std::process::id() as u64) << 32);
    const ALPHABET: &[u8] = b"abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789";
    let mut out = String::new();
    for _ in 0..28 {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        out.push(ALPHABET[(seed as usize) % ALPHABET.len()] as char);
    }
    out
}

impl VlcHandle {
    pub fn spawn(opts: VlcSpawnOptions) -> Result<Arc<VlcHandle>, String> {
        let _ = std::fs::create_dir_all(&opts.log_dir);
        let port = pick_free_port();
        let password = random_password();

        let mut args: Vec<String> = vec![
            "--ignore-config".into(),
            "--extraintf=http".into(),
            "--http-host=127.0.0.1".into(),
            format!("--http-port={port}"),
            format!("--http-password={password}"),
            "--no-video-title-show".into(),
            "--no-snapshot-preview".into(),
            "--no-qt-privacy-ask".into(),
            "--no-qt-updates-notif".into(),
            "--no-qt-error-dialogs".into(),
            "--no-metadata-network-access".into(),
            "--no-qt-system-tray".into(),
            "--file-logging".into(),
            format!("--logfile={}", opts.log_dir.join("vlc.log").to_string_lossy()),
            "--verbose=1".into(),
        ];

        if opts.embedded && opts.hwnd != 0 {
            // No Qt interface: VLC becomes a headless engine whose video
            // output is drawn directly into the Max Player host window, while
            // the extra HTTP interface keeps it controllable.
            args.push("--intf=dummy".into());
            args.push(format!("--drawable-hwnd={}", opts.hwnd));
        }

        if opts.settings.hardware_decoding {
            let hw = match opts.settings.hwdec.as_str() {
                "none" => "none",
                "dxva2" | "dxva2-copy" => "dxva2",
                _ => "any",
            };
            args.push(format!("--avcodec-hw={hw}"));
        } else {
            args.push("--avcodec-hw=none".into());
        }

        for a in split_command_line(&opts.settings.extra_vlc_args.join(" ")) {
            args.push(a);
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

        let child = cmd
            .spawn()
            .map_err(|e| format!("could not start VLC ({}): {e}", opts.exe.display()))?;
        let pid = child.id();

        let agent = ureq::AgentBuilder::new()
            .timeout_connect(Duration::from_millis(1200))
            .timeout_read(Duration::from_millis(1800))
            .timeout_write(Duration::from_millis(1200))
            .build();

        let handle = Arc::new(VlcHandle {
            id: opts.id,
            pid,
            port,
            password,
            child: Mutex::new(Some(child)),
            shutdown: AtomicBool::new(false),
            agent,
        });

        // Wait for the HTTP interface and start-up before returning.
        let deadline = Instant::now() + Duration::from_secs(15);
        loop {
            if handle.http_status_raw().is_ok() {
                break;
            }
            if !handle.is_alive() {
                return Err("VLC exited before its control interface was ready".into());
            }
            if Instant::now() >= deadline {
                handle.shutdown();
                return Err("timed out waiting for VLC's HTTP interface".into());
            }
            std::thread::sleep(Duration::from_millis(150));
        }

        handle.set_volume(opts.settings.volume);
        let _ = handle.command("audiomute", &[("val", if opts.settings.muted { "1" } else { "0" })]);
        Ok(handle)
    }

    fn auth_header(&self) -> String {
        let token = base64::engine::general_purpose::STANDARD.encode(format!(":{}", self.password));
        format!("Basic {token}")
    }

    fn http_status_raw(&self) -> Result<String, String> {
        let url = format!("http://127.0.0.1:{}/requests/status.xml", self.port);
        let resp = self
            .agent
            .get(&url)
            .set("Authorization", &self.auth_header())
            .call()
            .map_err(|e| format!("VLC HTTP error: {e}"))?;
        resp.into_string()
            .map_err(|e| format!("VLC HTTP response error: {e}"))
    }

    pub fn command(&self, command: &str, params: &[(&str, &str)]) -> Result<String, String> {
        let mut url = format!(
            "http://127.0.0.1:{}/requests/status.xml?command={}",
            self.port,
            urlencoding::encode(command)
        );
        for (k, v) in params {
            url.push('&');
            url.push_str(k);
            url.push('=');
            url.push_str(&urlencoding::encode(v));
        }
        let resp = self
            .agent
            .get(&url)
            .set("Authorization", &self.auth_header())
            .call()
            .map_err(|e| format!("VLC command '{command}' failed: {e}"))?;
        resp.into_string()
            .map_err(|e| format!("VLC command response error: {e}"))
    }

    pub fn status(&self) -> Result<VlcStatus, String> {
        let xml = self.http_status_raw()?;
        parse_status(&xml)
    }

    pub fn play(&self, input: &str, audio_only: bool) -> Result<(), String> {
        let _ = self.command("pl_stop", &[]);
        let _ = self.command("pl_empty", &[]);
        let _ = self.command(
            if audio_only { "videooff" } else { "videoon" },
            &[],
        );
        self.command("in_play", &[("input", input)])?;
        Ok(())
    }

    pub fn toggle_pause(&self) -> Result<(), String> {
        self.command("pl_pause", &[]).map(|_| ())
    }

    pub fn set_volume(&self, percent: f64) -> Result<(), String> {
        // VLC's HTTP volume range is 0..512 where 256 = 100%.
        let val = (percent.clamp(0.0, 200.0) * 2.56).round() as i64;
        self.command("volume", &[("val", &val.to_string())]).map(|_| ())
    }

    pub fn set_mute(&self, muted: bool) -> Result<(), String> {
        self.command("audiomute", &[("val", if muted { "1" } else { "0" })])
            .map(|_| ())
    }

    pub fn seek(&self, seconds: f64) -> Result<(), String> {
        let secs = seconds.max(0.0).round() as i64;
        self.command("seek", &[("val", &secs.to_string())]).map(|_| ())
    }

    pub fn set_rate(&self, rate: f64) -> Result<(), String> {
        let r = format!("{:.3}", rate.clamp(0.05, 16.0));
        self.command("rate", &[("val", &r)]).map(|_| ())
    }

    pub fn set_fullscreen(&self) -> Result<(), String> {
        self.command("fullscreen", &[]).map(|_| ())
    }

    pub fn snapshot(&self) -> Result<(), String> {
        self.command("snapshot", &[]).map(|_| ())
    }

    pub fn stop(&self) {
        let _ = self.command("pl_stop", &[]);
        let _ = self.command("pl_empty", &[]);
    }

    pub fn is_alive(&self) -> bool {
        if self.shutdown.load(Ordering::SeqCst) {
            return false;
        }
        let mut guard = self.child.lock();
        match guard.as_mut() {
            Some(child) => matches!(child.try_wait(), Ok(None)),
            None => false,
        }
    }

    pub fn shutdown(&self) {
        if self.shutdown.swap(true, Ordering::SeqCst) {
            return;
        }
        let _ = self.command("pl_stop", &[]);
        if let Some(mut child) = self.child.lock().take() {
            let _ = child.kill();
            let _ = child.wait();
        }
    }
}

impl Drop for VlcHandle {
    fn drop(&mut self) {
        self.shutdown();
    }
}

fn parse_f64(text: Option<&str>, default: f64) -> f64 {
    text.and_then(|t| t.trim().parse::<f64>().ok()).unwrap_or(default)
}

pub fn parse_status(xml: &str) -> Result<VlcStatus, String> {
    let doc = roxmltree::Document::parse(xml).map_err(|e| format!("invalid VLC status XML: {e}"))?;
    let root = doc.root_element();
    let mut st = VlcStatus {
        state: "stopped".into(),
        rate: 1.0,
        volume: 100.0,
        ..VlcStatus::default()
    };

    for node in root.children().filter(|n| n.is_element()) {
        let name = node.tag_name().name();
        let text = node.text().map(|t| t.trim().to_string());
        match name {
            "state" => {
                if let Some(t) = text {
                    st.state = t;
                }
            }
            "time" => st.time = parse_f64(text.as_deref(), 0.0),
            "length" => st.length = parse_f64(text.as_deref(), 0.0),
            "volume" => {
                let raw = parse_f64(text.as_deref(), 256.0);
                st.volume = raw / 2.56;
            }
            "rate" => st.rate = parse_f64(text.as_deref(), 1.0),
            "information" => {
                for cat in node.children().filter(|n| n.is_element() && n.tag_name().name() == "category") {
                    let cat_name = cat.attribute("name").unwrap_or("");
                    for info in cat.children().filter(|n| n.is_element() && n.tag_name().name() == "info") {
                        let key = info.attribute("name").unwrap_or("");
                        let value = info.text().map(|t| t.trim().to_string()).filter(|t| !t.is_empty());
                        let Some(value) = value else { continue };
                        match (cat_name, key) {
                            ("meta", "title") => st.title = Some(value),
                            ("meta", "artist") => st.artist = Some(value),
                            ("meta", "album") => st.album = Some(value),
                            ("meta", "filename") => st.filename = Some(value),
                            ("Stream 0", "Codec") => st.video_codec = Some(value),
                            ("Stream 0", "Resolution") => st.resolution = Some(value),
                            ("Stream 1", "Codec") => st.audio_codec = Some(value),
                            _ => {}
                        }
                    }
                }
            }
            _ => {}
        }
    }
    Ok(st)
}

/* ------------------------------------------------------------------ */
/* Placeholder track/chapter helpers                                   */
/* ------------------------------------------------------------------ */

/// VLC's public HTTP interface does not expose the track list. These helpers
/// keep the state shape consistent for both engines.
pub fn vlc_tracks() -> (Vec<TrackInfo>, Vec<TrackInfo>, Vec<TrackInfo>) {
    (Vec::new(), Vec::new(), Vec::new())
}

pub fn vlc_chapters() -> Vec<Chapter> {
    Vec::new()
}
