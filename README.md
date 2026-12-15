# yt-dlp GUI

A macOS desktop GUI for [yt-dlp](https://github.com/yt-dlp/yt-dlp), written in Rust with [GPUI](https://github.com/zed-industries/gpui).
Fetches metadata from video or playlist URLs and manages downloads in a queue.

## Features

- Download single videos and playlists
- Format selection (video+audio / audio only)
- Download queue with real-time progress
- Configurable output directory, concurrency, and playlist item limit

## Requirements

- macOS 26 or later
- [yt-dlp](https://github.com/yt-dlp/yt-dlp)
- [ffmpeg](https://ffmpeg.org/)

```bash
brew install yt-dlp ffmpeg
```

Both are looked up on launch in PATH, then in `/opt/homebrew/bin`, `/usr/local/bin`, and `/usr/bin`.
If yt-dlp is missing, the app shows an error screen instead of the main window.

Settings are stored in `~/.yt-dlp-gui/data/settings.json`. Logs are written to `~/Library/Logs/cc.tk37.yt-dlp-gui/`.

## Development

### Prerequisites

- [Rust](https://www.rust-lang.org/) 1.100 or later
- [cargo-bundle](https://github.com/burtonageo/cargo-bundle) to build the `.app`: `cargo install cargo-bundle`

The Metal toolchain is not required: shaders are compiled at runtime.

### Run

```bash
cargo run -p yt-dlp-gui
```

The app name in the menu bar and the Dock icon only appear as in the shipped app when it runs from a bundle:

```bash
cd crates/app
MACOSX_DEPLOYMENT_TARGET=26.0 cargo bundle --format osx
open "../../target/debug/bundle/osx/yt-dlp GUI.app"
```

### Build

```bash
make release
```

The app is written to `target/release/bundle/osx/yt-dlp GUI.app`. `make clean` removes `target/`.

### Test & Lint

```bash
make test
cargo clippy --workspace --all-targets -- -D warnings
cargo fmt --all
```

## Project Layout

| Crate | Contents |
|-------|----------|
| `crates/core` (`yt-dlp-core`) | yt-dlp process management, progress parsing, job queue, settings. No UI dependency |
| `crates/app` (`yt-dlp-gui`) | GPUI windows and views, menus, theme, and macOS integration (accent color, folder panel) |

## Tech Stack

- **UI**: GPUI 0.3 + gpui-component 1.0
- **Async runtime**: Tokio, bridged to GPUI through a progress channel
- **Process management**: yt-dlp as a child process, stdout JSON parsing
- **Icons**: [Phosphor Icons](https://phosphoricons.com/) (MIT, `crates/app/assets/icons/LICENSE`)
