<div align="center">

<img src="assets/banner.svg" alt="Leafre Banner" width="100%" />

<br />

[![Latest Release](https://img.shields.io/github/v/release/Xyrai/leafre?style=for-the-badge&color=f58d0d&labelColor=232730)](https://github.com/Xyrai/leafre/releases/latest)
[![Downloads](https://img.shields.io/github/downloads/Xyrai/leafre/total?style=for-the-badge&color=3d98cc&labelColor=232730)](https://github.com/Xyrai/leafre/releases)
[![Built with Rust](https://img.shields.io/badge/Rust-Tauri_v2-8ec513?style=for-the-badge&logo=rust&logoColor=white&labelColor=232730)](https://tauri.app)
[![Platforms](https://img.shields.io/badge/Platform-Windows_%7C_macOS-556070?style=for-the-badge&labelColor=232730)](https://github.com/Xyrai/leafre/releases)

**Fast, self-contained desktop video and subtitle downloader powered by `yt-dlp` and `FFmpeg`.**

[Download Latest Release](https://github.com/Xyrai/leafre/releases/latest) · [Report a Bug](https://github.com/Xyrai/leafre/issues) · [Build from Source](#build-from-source)

</div>

---

<div align="center">
  <img src="assets/preview.png" alt="Leafre Desktop App Preview" width="840" />
</div>

---

## Features

| | Feature | Details |
| :---: | :--- | :--- |
| **🌐** | **Multi-Platform** | Downloads from YouTube, X / Twitter, TikTok, Instagram, Twitch, Reddit, and 1,000+ sites supported by `yt-dlp`. |
| **💬** | **Subtitles (CC)** | Capture manual or auto-generated closed captions with three delivery modes: permanent **Burn-in**, **Soft Track**, or separate `.vtt`/`.srt` file. |
| **🎨** | **Caption Styling** | Choose between Clean White, Dark Box, and Yellow styles with Small, Medium, and Large sizing plus a live preview. |
| **🎞️** | **Quality & Formats** | Target Best (up to 4K), 1080p, 720p, 480p, or audio-only downloads in `MP4`, `MKV`, `MP3`, or `M4A`. |
| **⚡** | **Native Speed** | Compiled in Rust with Tauri v2 using native OS webviews (WebView2 on Windows, WKWebView on macOS) for instant startup and tiny memory footprint. |
| **🍪** | **Browser Cookies** | Optional Edge, Chrome, or Firefox cookie support for age-restricted or login-gated videos. |
| **📁** | **Built-in Library** | Keeps track of downloaded files with one-click Play and Reveal in Folder buttons. |

## Quick Start

1. Make sure [`yt-dlp`](https://github.com/yt-dlp/yt-dlp) and [`FFmpeg`](https://ffmpeg.org) (with `libass` for burned-in subtitles) are installed on your machine.
2. Download the latest executable from the [Releases](https://github.com/Xyrai/leafre/releases/latest) page.
3. Paste any video URL, pick your quality and subtitle options, and click **DOWNLOAD**.

## Build from Source

Requires [Rust](https://rustup.rs) (`cargo`), `yt-dlp`, and `FFmpeg`.

```bash
git clone https://github.com/Xyrai/leafre.git
cd leafre
cargo build --release
```

Output binary:
- **Windows:** `target/release/leafre.exe`
- **macOS:** `target/release/leafre`

<details>
<summary><b>Project Structure</b></summary>

```text
leafre/
├── .github/workflows/release.yml   # Automated Windows & macOS release builds
├── assets/                         # README banner and preview screenshot
├── capabilities/default.json       # Tauri v2 window permissions
├── icons/                          # Windows (.ico), macOS (.icns), and PNG icons
├── src/main.rs                     # Rust backend (yt-dlp, FFmpeg, native dialogs)
├── ui/                             # Minimal HTML, CSS, and vanilla JS frontend
├── build.rs
├── Cargo.toml
└── tauri.conf.json
```

</details>
