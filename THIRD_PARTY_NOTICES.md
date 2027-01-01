# Third-party notices

Max Player's own source code is licensed under the MIT License (see `LICENSE`).
The distributed Windows builds bundle two independent media engines. They are
not part of Max Player's source repository and remain under their own licences.

| Component | Version bundled | Project | Licence |
| --- | --- | --- | --- |
| **mpv** | `v0.42.0-269-gafd386480c` (shinchiro winbuild, release `20261210`) | https://mpv.io / https://github.com/shinchiro/mpv-winbuild-cmake | GPL-2.0-or-later (build also contains LGPL/BSD/MIT components; see `mpv/doc` and the project's copyright file) |
| **VLC media player** | `3.0.24` (win64) | https://www.videolan.org/vlc/ | GPL-2.0-or-later / LGPL-2.1-or-later (see `engines/vlc/COPYING.txt` in the distribution) |
| **FFmpeg** | as bundled inside mpv / VLC | https://ffmpeg.org | LGPL/GPL depending on build configuration |
| **libplacebo**, **libass**, **harfbuzz**, **fontconfig**, **FreeType** and other libraries | as bundled inside mpv | see mpv's documentation | respective licences, shipped with the engine |
| **VLC plugins and libraries** | as bundled inside VLC | https://www.videolan.org | GPL/LGPL and other licences, listed in the VLC distribution (`COPYING.txt`, `AUTHORS.txt`, `README.txt`) |

Max Player starts these engines as separate processes and controls them through
their public automation interfaces (mpv JSON IPC and VLC's HTTP interface).
The engine binaries are downloaded at build time by `scripts/fetch-engines.ps1`
and are not committed to this repository.

Max Player is not affiliated with, endorsed by, or sponsored by mpv, VideoLAN,
or Screenbox.

## Rust crates

Max Player is built with open-source Rust crates (Tauri, serde, lofty, walkdir,
windows, parking_lot, ureq and others). Their licences are recorded in
`src-tauri/Cargo.lock` and in each crate's manifest on crates.io.
