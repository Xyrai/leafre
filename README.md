# Leafre

A lightweight native desktop video and subtitle downloader built with Rust and Tauri v2, powered by `yt-dlp` and `FFmpeg`. Works on Windows and macOS.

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

- [Rust](https://rustup.rs) (`cargo`)
- `yt-dlp`
- `FFmpeg` (with `libass` for subtitle burn-in)

## Build

```bash
cd src-tauri
cargo build --release
```

Output binaries:
- **Windows:** `src-tauri/target/release/leafre.exe`
- **macOS:** `src-tauri/target/release/leafre` (or run `cargo tauri build` to create a `.app` / `.dmg` bundle)

## Project Structure

```
src-tauri/
  Cargo.toml
  tauri.conf.json
  build.rs
  capabilities/default.json
  icons/
  src/main.rs
ui/
  index.html
  styles.css
  app.js
```
