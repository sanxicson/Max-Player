# Max Player v0.1.0

First public release of Max Player — a Screenbox-inspired Windows media player built with Rust + Tauri, using **mpv as the primary engine** and **VLC as automatic fallback**.

## Downloads

- **`Max-Player_0.1.0_x64-setup.exe`** — per-user NSIS installer for Windows 10/11 x64. Includes mpv, VLC, file associations and WebView2 bootstrapper support.
- **`Max-Player-0.1.0-win64-portable.zip`** — portable build. Extract anywhere and run `Max-Player.exe`; keep the `engines` folder and `WebView2Loader.dll` next to the executable.

## Highlights

- Modern Fluent/Screenbox-style library: Home, Videos, Music, Playlists, Folders and Search.
- mpv primary engine with named-pipe JSON IPC, hardware decoding, tracks, chapters, subtitles, audio/video delays, A-B loop, frame stepping, screenshots, speed control and resume.
- Automatic VLC fallback when mpv cannot start, open or continue playback, with loopback HTTP control.
- Embedded video behind the transparent player UI; experimental VLC embedding.
- Queue, shuffle, repeat, playlists with M3U import/export, drag & drop and file associations.
- Configurable mpv/VLC arguments and built-in `mpv.conf` / `input.conf` editors.
- Light/dark themes, accent colours, keyboard shortcuts and persistent library/resume data.

## Startup-freeze fixes

The first release candidate could freeze after choosing a file. The final v0.1.0 build includes these fixes:

- Blocking playback and native-dialog commands run off the UI thread.
- mpv IPC uses one dedicated polling reader/writer thread, avoiding a Windows named-pipe synchronous-handle deadlock.
- The mpv event worker is activated before property observations are registered, so playback state, progress and track lists update correctly.
- Local media and subtitle paths are converted to `file:///` URIs for VLC.
- JSON state loading tolerates a UTF-8 BOM.
- The portable package includes `WebView2Loader.dll`.

## Engine versions

- mpv `v0.42.0-269-gafd386480c` (shinchiro Windows build `20261210`)
- VLC `3.0.24`

Engine binaries are not stored in Git. `scripts/fetch-engines.ps1` downloads and verifies them for source builds.

## Known scope

Max Player is a native front-end for the real mpv and VLC engines, not a re-implementation of either decoder. mpv exposes the full option/script surface through its configuration directory. VLC fallback covers core playback, seeking, speed, volume, aspect ratio, external subtitles, screenshots, queue and resume; VLC-specific dialogs and some track/chapter controls remain mpv-first. See [`FEATURES.md`](FEATURES.md) for the complete matrix and limitations.

Third-party engines and libraries remain under their own licences; see [`../THIRD_PARTY_NOTICES.md`](../THIRD_PARTY_NOTICES.md).
