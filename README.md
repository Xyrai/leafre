# Leafre

A lightweight native desktop video and subtitle downloader built with Rust and Tauri v2, powered by `yt-dlp` and `FFmpeg`. Works on Windows and macOS.

## Download

Grab the latest prebuilt binary from the [Releases](https://github.com/Xyrai/leafre/releases) page.

## Features

- Downloads videos from YouTube, X / Twitter, TikTok, Instagram, Twitch, Reddit, and 1,000+ supported sites.
- Link inspector for thumbnail preview, duration, max resolution, and available manual or auto-generated CC subtitle tracks.
- Resolution and format controls: Best (up to 4K), 1080p, 720p, 480p, or audio-only (`MP4`, `MKV`, `MP3`, `M4A`).
- Subtitle support with three modes:
  - **Burn-in:** Permanently renders captions into the video using FFmpeg with style and size options.
  - **Soft Track:** Embeds a toggleable subtitle track in the video container.
  - **Sub File:** Saves the `.vtt` or `.srt` file next to the video.
- Browser cookie selector (Edge, Chrome, Firefox) for age-restricted or login-gated videos.
- Download library with one-click play and reveal-in-folder actions.

## Requirements

- `yt-dlp`
- `FFmpeg` (with `libass` for subtitle burn-in)
- [Rust](https://rustup.rs) (`cargo`) if building from source

## Build from Source

```bash
cargo build --release
```

Output binary:
- **Windows:** `target/release/leafre.exe`
- **macOS:** `target/release/leafre`

## Project Structure

```
src/
  main.rs
ui/
  index.html
  styles.css
  app.js
icons/
capabilities/
Cargo.toml
tauri.conf.json
build.rs
```
