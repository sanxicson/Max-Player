# Max Player

**A Screenbox-inspired Windows media player built in Rust, powered by mpv and
with automatic VLC fallback.**

Max Player pairs a modern, Fluent-style media centre interface with the two
most capable open-source playback engines on Windows. mpv does the heavy
lifting; if mpv cannot start, cannot open the file or crashes, VLC takes over
automatically from the same position, so playback keeps going.

<p align="center">
  <img src="src/app-icon.png" width="112" alt="Max Player icon">
</p>

## Highlights

- **Beautiful library**: Home with continue watching, recently added,
  favourites; Videos with filters/sorting; Music with songs, albums, artists
  and cover art; playlists with M3U import/export; folder management; global
  search.
- **mpv first, VLC as a safety net**: named-pipe JSON IPC for mpv (status,
  tracks, chapters, properties) and VLC's HTTP interface for fallback. The
  active engine is shown in the player, and fallbacks are announced with a
  toast.
- **Embedded video**: mpv renders behind the transparent WebView inside the
  Max Player window (`--wid`), with the whole player UI layered on top. VLC
  embedding via `--drawable-hwnd` is available as an experimental option.
- **Player panels**: queue, subtitles (tracks, external files, delay), audio
  tracks & delay, video track, aspect ratio, A-B loop, frame stepping,
  screenshots, chapters, stream information, playback speed, always-on-top,
  fullscreen and resume playback.
- **Network & devices**: HTTP(S)/HLS/DASH/RTSP/RTMP/SMB/FTP streams with recent
  history, optical discs (DVD, Blu-ray, VCD, Audio CD) and desktop capture.
- **Configurable engines**: mpv hardware decoding and GPU API selectors, extra
  command-line arguments for both engines, and full `mpv.conf` / `input.conf`
  editors in Settings. Custom mpv scripts can be dropped into
  `%APPDATA%\MaxPlayer\mpv\scripts`.
- **Light & dark themes**, six accent colours plus custom accent, keyboard
  shortcuts, drag & drop, file associations and single-instance file forwarding.
- **Portable or installed**: a portable folder/zip next to the exe with the
  engines included, and an NSIS installer for per-user installation.

For a precise feature breakdown — including an honest matrix of what is native
in Max Player, what is delegated to mpv/VLC, and current limitations — read
[`docs/FEATURES.md`](docs/FEATURES.md).

## Screenshots

Screenshots are published with each release. The interface follows a
Screenbox-like dark media-centre layout with a custom title bar, sidebar
navigation, hero area, media rails, playlist mosaics and a full-window
now-playing overlay.

## Engine policy (read this first)

Max Player is a **native Rust/Tauri front-end for mpv and VLC**, not a
re-implementation of either engine's decoder or feature set:

- **mpv** is launched as a real process with your `mpv.conf` and `input.conf`.
  Every mpv option, filter, shader, profile, script and network protocol is
  therefore available, and the most-used controls are exposed directly in the
  interface.
- **VLC** is launched as a real process and controlled via its HTTP interface.
  Max Player's fallback supports core playback, seeking, speed, volume, aspect
  ratio, external subtitles, screenshots, queue and resume. VLC-only dialogs
  and VLC's track/chapter APIs are **not** re-implemented in Max Player's
  panels; extra VLC options can be passed through "Extra VLC arguments".
- VLC embedding is experimental and can be disabled in Settings.
- Blu-ray menus/DVD navigation are not supported in the embedded stage.

See [`docs/FEATURES.md`](docs/FEATURES.md) for the full matrix.

## Installation

Download the latest release from the
[Releases](../../releases) page:

| Asset | Description |
| --- | --- |
| `Max-Player-<version>-win64-portable.zip` | Extract anywhere. Run `Max-Player.exe`; the `engines` folder must stay next to it. No installation required. |
| `Max-Player_<version>_x64-setup.exe` | NSIS installer (per user). Installs the app, engines, file associations and Start Menu entry. |

The bundled engines are mpv `v0.42.0-269-gafd386480c` (shinchiro build) and VLC
`3.0.24`. Windows 10/11 x64 with WebView2 is required (the installer can
download the WebView2 bootstrapper if it is missing).

## Building from source

### Prerequisites

- Windows 10/11 x64
- Rust (stable). Either the MSVC toolchain with Visual Studio Build Tools or the
  GNU toolchain `x86_64-pc-windows-gnu` with MinGW-w64 works. This repository
  was developed and built with `stable-x86_64-pc-windows-gnu` and the Tauri CLI
  2.x.
- Tauri CLI 2 (`cargo install tauri-cli --version "^2"` or the npm wrapper)
- 7-Zip (only for fetching engines)

Frontend: plain HTML/CSS/JS — **no Node.js build step** is required. Tauri
serves `src/` directly (`frontendDist: "../src"`).

### 1. Fetch the engines

Engine binaries are large (mpv.exe alone is ~118 MB and the VLC tree ~190 MB)
and are **not committed to git**. Download them with:

```powershell
powershell -ExecutionPolicy Bypass -File scripts\fetch-engines.ps1
```

This downloads the pinned mpv build from `shinchiro/mpv-winbuild-cmake` and VLC
3.0.24 from `get.videolan.org`, verifies VLC's SHA-256, and extracts them to
`src-tauri/resources/engines/mpv` and `src-tauri/resources/engines/vlc`.

You can also point Max Player at system-installed engines with the
`MAXPLAYER_MPV` / `MAXPLAYER_VLC` environment variables or by having them on
`PATH` / in the default install locations.

### 2. Run in development

```powershell
# with the Tauri CLI on PATH
tauri dev
# or
cargo tauri dev
```

### 3. Build release + installer

With the default (MSVC) toolchain:

```powershell
tauri build --bundles nsis
```

With the GNU toolchain used during development:

```powershell
$env:RUSTUP_TOOLCHAIN = 'stable-x86_64-pc-windows-gnu'
tauri build --target x86_64-pc-windows-gnu --bundles nsis
```

Artifacts:

- `target/release/max-player.exe` (or under `$env:CARGO_TARGET_DIR`)
- `target/x86_64-pc-windows-gnu/release/bundle/nsis/Max Player_<version>_x64-setup.exe`

The Tauri resource mapping copies `src-tauri/resources/engines/mpv` and
`.../vlc` into `engines/` next to the installed executable.

### Portable build

The release workflow additionally assembles a portable zip:

```
Max-Player-<version>-win64-portable/
  Max-Player.exe          (renamed from max-player.exe)
  engines/mpv/...
  engines/vlc/...
  README.md
  LICENSE
  THIRD_PARTY_NOTICES.md
  docs/FEATURES.md
```

Keep `engines/` next to the exe. Nothing else is needed.

## Repository layout

```
src/                     frontend assets (served directly by Tauri)
src-tauri/               Rust crate and Tauri configuration
  resources/engines/     downloaded engines (git-ignored, fetched by script)
scripts/fetch-engines.ps1
scripts/make-icons.ps1
docs/FEATURES.md         detailed feature guide, engine matrix, limitations
THIRD_PARTY_NOTICES.md
.github/workflows/       CI release build (Windows)
```

## Data & privacy

Everything Max Player stores stays on your PC under
`%APPDATA%\MaxPlayer\`: settings, library index, playlists, resume positions,
cover cache, engine logs, `mpv.conf` and `input.conf`. Network streams are
played directly by the engines; Max Player itself makes no network requests
other than the local mpv IPC pipe and the loopback VLC HTTP interface.

## Credits & licence

- Max Player source code: **MIT** — see [`LICENSE`](LICENSE).
- Playback engines and libraries are third-party software under their own
  licences — see [`THIRD_PARTY_NOTICES.md`](THIRD_PARTY_NOTICES.md).
- Inspired by the look and feel of [Screenbox](https://github.com/huynhsown/screenbox)
  and modern Fluent Design. Max Player is not affiliated with Screenbox, mpv
  or VideoLAN.
