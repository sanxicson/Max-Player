# Max Player — feature guide and honest scope

Max Player is a **native Rust + Tauri front end for mpv and VLC**. It does not
re-implement a media decoder. Instead it drives the real engines as background
processes and draws a modern, Screenbox-inspired interface on top of their
video output.

* **mpv is the primary engine.** Every normal play request starts mpv.
* **VLC is the safety net.** If mpv cannot start, cannot open the media, or
  crashes during playback, Max Player automatically starts VLC on the same item
  (at the last known position) and shows a "Switched to VLC" notice.
* You can also force VLC in Settings → Engines & fallback.

This document states plainly what is exposed in the interface and what is
delegated to the engines, because "every feature of mpv and VLC" means very
different things for each engine.

---

## 1. What the interface offers

### Library
- Add any number of folders (local drives, external drives, network shares
  mapped to a drive letter) and scan them for video and audio.
- Automatic categorisation into Videos and Music, with title / artist / album /
  genre / year tags read from audio files (lofty), embedded cover art extracted
  and cached, and sidecar images (folder.jpg, cover.png, poster.jpg, …) used for
  videos.
- **Home**: Continue watching (backed by the resume store), Recently added,
  Favourites and recently added music.
- **Videos**: In progress / Favourites / Not started filters, sort by title,
  date added, last played, duration or file size, Play all and Shuffle.
- **Music**: Songs table, Albums and Artists browsing, per-album/artist play and
  shuffle, cover mosaics.
- **Playlists**: create, rename, delete, add files, reorder, remove entries,
  import `.m3u`/`.m3u8`/`.pls` and export `.m3u`. Stored as plain lists of
  paths in `%APPDATA%\MaxPlayer\playlists.json`.
- **Folders**: see indexed counts per folder, play a folder, reveal in Explorer,
  remove a folder (files are never deleted or modified), or forget indexed items
  of a folder while keeping it watched.
- **Search** across title, artist, album, genre and path.
- Open files directly (file dialog, drag & drop, "Open with", file associations,
  second-instance forwarding) without adding them to the library; they are still
  remembered for resume and have generated thumbnails.

### Playback overlay (mpv)
The player is a full-window overlay. When mpv video is embedded, the native
mpv child window renders **behind** the transparent WebView, so the HTML
controls sit on top of the real video output.
- Seek bar with buffered indicator, click/drag seeking, live time preview.
- Play/pause, previous/next, −10 s / +10 s buttons, playback speed cycling
  (0.25×–4×) and fine `[` / `]` steps.
- Volume slider 0–150 %, mute, shuffle, repeat off/all/one.
- **Queue panel (Q)**: add files, play any entry, reorder with up/down, remove,
  clear. The backend owns the queue; mpv is sent one file at a time. Shuffle and
  repeat are applied by Max Player.
- **Subtitles panel (B)**: list embedded and external tracks, switch track or
  turn subtitles off, load an external subtitle file, adjust subtitle delay in
  0.5 s steps, and jump to the subtitle settings in Settings.
- **Audio panel (A)**: list audio tracks, switch track or disable audio, adjust
  audio delay.
- **Video & tools panel (V)**: switch video track or disable video, aspect
  ratio presets (auto, 16:9, 4:3, 21:9, 2.35:1, 1:1, 9:16), A-B loop (set A,
  set B, clear), previous/next frame, screenshot, always-on-top toggle, and a
  stream information sheet (engine, resolution, codecs, frame rate, active
  hardware decoder, buffering, file path/URL).
- **Chapters panel (C)**: jump to chapters and step to previous/next chapter.
- **Engine badge** showing which engine is active, plus a **VLC fallback** badge.
- Fullscreen, always-on-top, auto-hiding controls, audio mode with blurred cover
  backdrop and large artwork.
- Resume playback: position is stored per file and offered when you play the
  file again; the "continue watching" threshold and end margin are configurable.

### Network, discs and capture
- Open HTTP(S), HLS/DASH, RTSP, RTMP, UDP, SMB, FTP and any other URL mpv or
  VLC supports; recently opened streams are remembered.
- Optical disc playback through mpv: DVD video, Blu-ray (unencrypted or with
  the appropriate libaacs/libbdplus libraries in the engine), Video CD and
  Audio CD.
- Screen capture through mpv's `gdigrab` input (`av://gdigrab:desktop`). Audio
  loopback capture depends on the Windows audio device and engine support.

### Settings
- Theme (System / Dark / Light), six accent swatches plus a custom colour picker.
- Preferred engine (Auto / mpv / VLC), automatic VLC fallback toggle, embed mpv
  video toggle, experimental embed VLC toggle, engine badge visibility.
- mpv hardware decoding mode (auto-safe, auto, d3d11va, d3d11va-copy, dxva2,
  dxva2-copy, none) and GPU rendering API (auto, d3d11, vulkan).
- Extra command-line arguments for mpv and VLC.
- Resume behaviour, arrow-key seek step, screenshot folder picker (defaults to
  `Pictures\Max Player`), audio output device override.
- Subtitle auto-loading, preferred languages and font size.
- **mpv.conf and input.conf editors** with Save / Reload / Reset. The files live
  in `%APPDATA%\MaxPlayer\mpv\` and are loaded by mpv via `--config-dir`. Put
  custom mpv scripts in `%APPDATA%\MaxPlayer\mpv\scripts`.
- Engine status card listing both engines, versions and paths, with Refresh.
- Keyboard shortcut reference, data/log/screenshot folder shortcuts, reset
  settings.

### Window & integration
- Custom title bar with minimise / maximise / restore / close.
- Window state, fullscreen and always-on-top handled on the Rust side.
- Drag & drop files anywhere: media is played, subtitle files are attached to
  the current video.
- `Alt+Enter`-style file association entries and command-line opening for
  single or multiple files (second launch forwards arguments to the running
  instance).

---

## 2. Engine feature matrix

Legend: ✅ first-class in the interface · ⚙️ available through mpv.conf /
input.conf / mpv scripts (all mpv options and scripts work because the real
mpv process is used) · ◐ available through the real VLC process but not exposed
in Max Player's panels · ❌ not provided.

| Capability | mpv (primary) | VLC (fallback) |
| --- | --- | --- |
| Core playback, seeking, speed, volume | ✅ | ✅ |
| Queue, shuffle, repeat | ✅ (controlled by Max Player) | ✅ (controlled by Max Player) |
| Resume / continue watching | ✅ | ✅ |
| Embedded video behind the UI | ✅ (`--wid`) | ✅ experimental (`--intf=dummy --drawable-hwnd`); disable if it misbehaves |
| Track listing & switching (audio/video/subtitles), disable tracks | ✅ | ❌ panels show an explanatory note; VLC manages tracks in its own engine |
| Load external subtitle file | ✅ | ✅ (`addsubtitle`) |
| Subtitle / audio delay | ✅ | ❌ (mpv-only error) |
| Chapters list | ✅ | ❌ (mpv-only; VLC chapters not exposed) |
| Aspect ratio presets | ✅ | ✅ |
| A-B loop | ✅ | ❌ (mpv-only error) |
| Frame stepping | ✅ | ❌ (mpv-only error) |
| Screenshots | ✅ | ✅ (VLC snapshot to configured folder) |
| Hardware decoding | ✅ | ✅ (VLC decides; `avcodec-hw` via extra args) |
| Filters, shaders, libplacebo, debanding, interpolation, colour management | ⚙️ via mpv.conf / extra args | ◐ via VLC's video filters in extra args / VLC GUI |
| ASS/SSA styling, subtitle fonts, shadows, fonts.config | ⚙️ via mpv.conf | ◐ via VLC preferences |
| Lua / JavaScript mpv scripts, auto-profiles, on-screen controller | ⚙️ via config dir `scripts/` | ◐ VLC Lua extensions |
| Network streams (HTTP, HLS, DASH, RTSP, RTMP, SMB, FTP, UDP…) | ✅ (per FFmpeg/mpv) | ✅ (fallback and per VLC) |
| Optical discs (DVD, BD, VCD, CD) | ✅ | ✅ (VLC also handles copy-protected DVDs) |
| Screen capture | ✅ gdigrab | ◐ `screen://` |
| Blu-ray menus / DVD menus / interactive navigation | ❌ | ◐ VLC supports menus when it has its own window, but Max Player starts VLC without its full GUI |
| VLC advanced preferences, skins, extensions, equaliser UI, video effects dialog, record stream | ❌ | ◐ use VLC's own options via "Extra VLC arguments" or the system VLC |
| Media conversion / streaming wizard / capture devices UI | ❌ | ❌ |

### What "every feature" honestly means

* **mpv**: mpv is famous for being configured by a text file. Max Player runs
  the genuine mpv binary with your `mpv.conf` and `input.conf` loaded, so every
  mpv option, filter chain, shader, profile, auto-profile, script and protocol
  is available — either through the interface, through the Settings editors, or
  through files you drop into `mpv/scripts`. Max Player's own command-line
  arguments (window embedding, IPC, hardware decode, audio device, volume)
  take precedence over conflicting values in `mpv.conf`.
* **VLC**: Max Player runs the genuine VLC 3.0.24 binary and drives it through
  its HTTP interface. Playback, seeking, rate, volume, aspect ratio, external
  subtitles, screenshots and queue/resume work. VLC-specific dialogs (effects,
  equaliser, advanced preferences, extensions, recorder) and VLC's chapter /
  track APIs are **not** re-implemented in Max Player's panels; VLC's extensive
  options can still be passed through "Extra VLC arguments". VLC is a fallback
  engine, not a second fully skinned VLC.
* **Embedding VLC** runs VLC headless (`--intf=dummy`) with `--drawable-hwnd`,
  which is sensitive to VLC's video output module and Windows version. It is
  marked experimental and can be turned off; Max Player then shows a "Playing
  in a separate engine window" note while its own controls keep working.
* **Blu-ray menus and interactive DVD navigation** are not supported in the
  embedded stage. Playback of the main title works.

---

## 3. Keyboard shortcuts (player open)

| Key | Action |
| --- | --- |
| Space | Play / pause |
| ← / → | Seek back / forward by the configured step (default 5 s) |
| ↑ / ↓ | Volume up / down by 5 |
| F | Toggle fullscreen |
| M | Mute |
| S | Screenshot |
| N / P | Next / previous queue item |
| [ / ] | Decrease / increase playback speed by 0.25× |
| , / . | Previous / next frame (mpv) |
| B | Subtitles panel |
| A | Audio track panel |
| V | Video & tools panel |
| C | Chapters panel |
| Q | Queue panel |
| R | Toggle shuffle |
| L | Cycle repeat off → all → one |
| Esc | Close panel → exit fullscreen → stop and go back |
| Ctrl+K | Focus the search box (anywhere) |
| Ctrl+O | Open files (anywhere) |

While typing in a text field, keyboard shortcuts are ignored (except
Ctrl+K / Ctrl+O / Esc in modals and search).

---

## 4. Architecture

```
src/                    static frontend (HTML/CSS/plain JS, no bundler)
  index.html            application shell + SVG icon sprite
  styles.css            Screenbox-inspired theme (dark & light)
  js/core.js            state, helpers, toasts, theme
  js/cards.js           card / rail / track table builders
  js/views.js           Home, Videos, Music, Playlists, Folders, Network, Search
  js/settings.js        Settings view
  js/player.js          now-playing overlay, panels, transport helpers
  js/ui.js              context menus, modals, dialogs
  js/actions.js         data-action handlers
  js/app.js             boot, events, keyboard, drag & drop
src-tauri/              Rust backend (Tauri 2)
  src/models.rs         serialised data contracts
  src/store.rs          %APPDATA%\MaxPlayer persistence, mpv.conf templates
  src/engines.rs        engine discovery (bundled, PATH, common install dirs)
  src/mpv.rs            mpv process + named-pipe JSON IPC + property observer
  src/vlc.rs            VLC process + loopback HTTP interface (status.xml)
  src/win.rs            Win32 child window helpers
  src/player.rs         playback orchestration, queue, fallback, resume
  src/library.rs        recursive scanning, tag reading, cover caching
  src/commands.rs       Tauri command surface
  src/lib.rs            app wiring, single instance, CLI opening
scripts/
  fetch-engines.ps1     downloads mpv + VLC into src-tauri/resources/engines
  make-icons.ps1        generates the icon set
docs/FEATURES.md        this document
```

### Fallback flow

1. A play request builds the queue item(s) in Rust.
2. mpv is spawned with `--idle --force-window --wid=<main HWND>`,
   `--input-ipc-server=\\.\pipe\maxplayer-mpv-…`, hardware decode and config
   dir options, then receives `loadfile`.
3. A watcher thread reads mpv events. If mpv exits unexpectedly, fails to start
   the file within the load timeout, reports a fatal error while nothing is
   playing, or its process disappears, the backend calls `fallback_from_mpv`.
4. `fallback_from_mpv` shuts the mpv handle down, wakes VLC (or spawns it) with
   the same item, position and path, sets `fallbackActive = true`, and emits
   `player-fallback`; the UI shows a toast and a badge.
5. When VLC also fails, the state becomes `error` with the engine's message.

### Where data lives

`%APPDATA%\MaxPlayer\` (roaming):

| File / folder | Purpose |
| --- | --- |
| `settings.json` | all preferences |
| `library.json` | indexed media, watched folders, scan timestamp |
| `playlists.json` | user playlists |
| `resume.json` | per-file playback positions |
| `covers/` | cached cover art / generated video thumbnails |
| `logs/` | mpv and VLC logs (`mpv.log`, `vlc.log`) |
| `mpv/mpv.conf`, `mpv/input.conf` | engine configuration loaded by mpv |
| `mpv/scripts/` | optional mpv user scripts |

---

## 5. Known limitations

- Windows only (the embedding layer and engine bundling target Win64).
- The UI is a static HTML/CSS/JS app served by Tauri; there is no Node build
  step and no frontend framework.
- VLC fallback exposes core playback only in the Max Player panels (see the
  matrix). Track lists, delays, chapters, A-B loop and frame stepping are
  mpv-only.
- VLC embedding is experimental. If VLC opens in its own window, playback still
  works and Max Player's controls remain functional.
- Protected Blu-ray discs require libaacs/libbdplus and key files, which are not
  bundled.
- Hardware decoding depends on GPU drivers; `auto-safe` is the default because
  it is the most compatible.
- First playback of a file triggers cover/thumbnail extraction and may briefly
  use CPU; video thumbnails are generated from the first seconds of the file.
- Engine binaries are not part of the git repository; run
  `scripts/fetch-engines.ps1` before building.
