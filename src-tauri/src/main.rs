#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::{BTreeSet, HashMap};
use std::fs;
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};
use tauri::State;
use uuid::Uuid;

#[cfg(windows)]
fn no_window(cmd: &mut Command) -> &mut Command {
    use std::os::windows::process::CommandExt;
    cmd.creation_flags(0x08000000)
}

#[cfg(not(windows))]
fn no_window(cmd: &mut Command) -> &mut Command {
    cmd
}

#[derive(Clone, Debug, Serialize, Deserialize)]
struct AppConfig {
    output_dir: String,
    default_quality: String,
    default_format: String,
    default_subtitles_enabled: bool,
    default_subtitle_mode: String,
    default_subtitle_style: String,
    default_subtitle_size: String,
    default_cookies_browser: String,
}

impl Default for AppConfig {
    fn default() -> Self {
        let dl = dirs::download_dir()
            .unwrap_or_else(|| PathBuf::from("."))
            .join("Leafre");
        let _ = fs::create_dir_all(&dl);
        Self {
            output_dir: dl.to_string_lossy().to_string(),
            default_quality: "1080".to_string(),
            default_format: "mp4".to_string(),
            default_subtitles_enabled: true,
            default_subtitle_mode: "burn".to_string(),
            default_subtitle_style: "cinema".to_string(),
            default_subtitle_size: "medium".to_string(),
            default_cookies_browser: "none".to_string(),
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
struct HistoryEntry {
    id: String,
    title: String,
    uploader: String,
    platform: String,
    url: String,
    thumbnail: Option<String>,
    file_path: String,
    file_name: String,
    file_size: u64,
    quality: String,
    format: String,
    subtitles: String,
    created_at: u64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
struct JobState {
    id: String,
    status: String,
    stage: String,
    percent: f64,
    speed: String,
    eta: String,
    detail: String,
    error: Option<String>,
    result: Option<HistoryEntry>,
    #[serde(skip)]
    cancel_requested: bool,
    #[serde(skip)]
    child_pid: Option<u32>,
}

#[derive(Clone, Debug, Deserialize)]
struct DownloadPayload {
    url: String,
    quality: Option<String>,
    format: Option<String>,
    subtitles_enabled: Option<bool>,
    subtitle_mode: Option<String>,
    subtitle_lang: Option<String>,
    #[serde(rename = "subtitle_auto")]
    _subtitle_auto: Option<bool>,
    subtitle_style: Option<String>,
    subtitle_size: Option<String>,
    cookies_browser: Option<String>,
    output_dir: Option<String>,
}

struct AppState {
    jobs: Arc<Mutex<HashMap<String, JobState>>>,
}

fn data_dir() -> PathBuf {
    let dir = dirs::data_local_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("Leafre");
    let _ = fs::create_dir_all(&dir);
    dir
}

fn config_file() -> PathBuf {
    data_dir().join("config.json")
}

fn history_file() -> PathBuf {
    data_dir().join("history.json")
}

fn load_config() -> AppConfig {
    let mut cfg = AppConfig::default();
    if let Ok(raw) = fs::read_to_string(config_file()) {
        if let Ok(parsed) = serde_json::from_str::<Value>(&raw) {
            if let Some(v) = parsed.get("output_dir").and_then(|x| x.as_str()) {
                if !v.is_empty() {
                    cfg.output_dir = v.to_string();
                }
            }
            if let Some(v) = parsed.get("default_quality").and_then(|x| x.as_str()) {
                cfg.default_quality = v.to_string();
            }
            if let Some(v) = parsed.get("default_format").and_then(|x| x.as_str()) {
                cfg.default_format = v.to_string();
            }
            if let Some(v) = parsed.get("default_subtitles_enabled").and_then(|x| x.as_bool()) {
                cfg.default_subtitles_enabled = v;
            }
            if let Some(v) = parsed.get("default_subtitle_mode").and_then(|x| x.as_str()) {
                cfg.default_subtitle_mode = v.to_string();
            }
            if let Some(v) = parsed.get("default_subtitle_style").and_then(|x| x.as_str()) {
                cfg.default_subtitle_style = v.to_string();
            }
            if let Some(v) = parsed.get("default_subtitle_size").and_then(|x| x.as_str()) {
                cfg.default_subtitle_size = v.to_string();
            }
            if let Some(v) = parsed.get("default_cookies_browser").and_then(|x| x.as_str()) {
                cfg.default_cookies_browser = v.to_string();
            }
        }
    }
    cfg
}

fn save_config_struct(cfg: &AppConfig) {
    if let Ok(s) = serde_json::to_string_pretty(cfg) {
        let _ = fs::write(config_file(), s);
    }
}

fn load_history() -> Vec<HistoryEntry> {
    if let Ok(raw) = fs::read_to_string(history_file()) {
        if let Ok(items) = serde_json::from_str::<Vec<HistoryEntry>>(&raw) {
            return items;
        }
    }
    Vec::new()
}

fn save_history(items: &[HistoryEntry]) {
    let slice = if items.len() > 100 { &items[..100] } else { items };
    if let Ok(s) = serde_json::to_string_pretty(slice) {
        let _ = fs::write(history_file(), s);
    }
}

fn add_history_entry(entry: HistoryEntry) {
    let mut items = load_history();
    items.insert(0, entry);
    save_history(&items);
}

fn which_on_path(bin: &str) -> Option<PathBuf> {
    let path_var = std::env::var_os("PATH")?;
    for dir in std::env::split_paths(&path_var) {
        let cand = dir.join(bin);
        if cand.is_file() {
            return Some(cand);
        }
        #[cfg(windows)]
        {
            let exe = dir.join(format!("{bin}.exe"));
            if exe.is_file() {
                return Some(exe);
            }
        }
    }
    None
}

#[derive(Clone)]
enum YtDlpBin {
    Direct(PathBuf),
    PythonModule(PathBuf),
}

impl YtDlpBin {
    fn command(&self) -> Command {
        match self {
            YtDlpBin::Direct(p) => Command::new(p),
            YtDlpBin::PythonModule(py) => {
                let mut c = Command::new(py);
                c.args(["-m", "yt_dlp"]);
                c
            }
        }
    }
}

fn find_ytdlp() -> Option<YtDlpBin> {
    if let Some(p) = which_on_path("yt-dlp") {
        return Some(YtDlpBin::Direct(p));
    }

    #[cfg(windows)]
    {
        if let Ok(appdata) = std::env::var("APPDATA") {
            let py_root = PathBuf::from(appdata).join("Python");
            if let Ok(entries) = fs::read_dir(&py_root) {
                for ent in entries.flatten() {
                    let cand = ent.path().join("Scripts").join("yt-dlp.exe");
                    if cand.is_file() {
                        return Some(YtDlpBin::Direct(cand));
                    }
                }
            }
        }
        if let Ok(local) = std::env::var("LOCALAPPDATA") {
            let link = PathBuf::from(&local)
                .join("Microsoft")
                .join("WinGet")
                .join("Links")
                .join("yt-dlp.exe");
            if link.is_file() {
                return Some(YtDlpBin::Direct(link));
            }
        }
        if let Some(py) = which_on_path("python") {
            return Some(YtDlpBin::PythonModule(py));
        }
    }

    #[cfg(not(windows))]
    {
        for p in ["/opt/homebrew/bin/yt-dlp", "/usr/local/bin/yt-dlp"] {
            let pb = PathBuf::from(p);
            if pb.is_file() {
                return Some(YtDlpBin::Direct(pb));
            }
        }
        if let Some(py) = which_on_path("python3").or_else(|| which_on_path("python")) {
            return Some(YtDlpBin::PythonModule(py));
        }
    }

    None
}

#[derive(Clone)]
struct FfmpegInfo {
    available: bool,
    dir: Option<PathBuf>,
    ffmpeg: Option<PathBuf>,
    ffprobe: Option<PathBuf>,
    version: Option<String>,
}

fn find_ffmpeg_dir() -> Option<PathBuf> {
    if let Some(p) = which_on_path("ffmpeg") {
        return p.parent().map(|x| x.to_path_buf());
    }

    #[cfg(windows)]
    {
        if let Ok(local) = std::env::var("LOCALAPPDATA") {
            let pkgs = PathBuf::from(&local)
                .join("Microsoft")
                .join("WinGet")
                .join("Packages");
            if let Ok(entries) = fs::read_dir(&pkgs) {
                for ent in entries.flatten() {
                    let name = ent.file_name().to_string_lossy().to_lowercase();
                    if name.contains("ffmpeg") {
                        if let Ok(subs) = fs::read_dir(ent.path()) {
                            for sub in subs.flatten() {
                                let bin = sub.path().join("bin").join("ffmpeg.exe");
                                if bin.is_file() {
                                    return bin.parent().map(|x| x.to_path_buf());
                                }
                            }
                        }
                        let direct = ent.path().join("bin").join("ffmpeg.exe");
                        if direct.is_file() {
                            return direct.parent().map(|x| x.to_path_buf());
                        }
                    }
                }
            }
            let link = PathBuf::from(&local)
                .join("Microsoft")
                .join("WinGet")
                .join("Links")
                .join("ffmpeg.exe");
            if link.is_file() {
                return link.parent().map(|x| x.to_path_buf());
            }
        }
        for c in [r"C:\ffmpeg\bin", r"C:\Program Files\ffmpeg\bin"] {
            let p = PathBuf::from(c).join("ffmpeg.exe");
            if p.is_file() {
                return Some(PathBuf::from(c));
            }
        }
    }

    #[cfg(not(windows))]
    {
        for c in ["/opt/homebrew/bin", "/usr/local/bin", "/usr/bin"] {
            let p = PathBuf::from(c).join("ffmpeg");
            if p.is_file() {
                return Some(PathBuf::from(c));
            }
        }
    }

    None
}

fn get_ffmpeg_info() -> FfmpegInfo {
    let Some(dir) = find_ffmpeg_dir() else {
        return FfmpegInfo {
            available: false,
            dir: None,
            ffmpeg: None,
            ffprobe: None,
            version: None,
        };
    };

    #[cfg(windows)]
    let (ff_name, fp_name) = ("ffmpeg.exe", "ffprobe.exe");
    #[cfg(not(windows))]
    let (ff_name, fp_name) = ("ffmpeg", "ffprobe");

    let ffmpeg = dir.join(ff_name);
    let ffprobe = dir.join(fp_name);
    let mut version = Some("OK".to_string());

    let mut cmd = Command::new(&ffmpeg);
    cmd.arg("-version");
    no_window(&mut cmd);
    if let Ok(out) = cmd.output() {
        let text = String::from_utf8_lossy(&out.stdout);
        if let Some(first) = text.lines().next() {
            if let Some(rest) = first.strip_prefix("ffmpeg version ") {
                let ver_token = rest.split_whitespace().next().unwrap_or("OK");
                let clean: String = ver_token
                    .chars()
                    .take_while(|c| c.is_ascii_digit() || *c == '.')
                    .collect();
                if !clean.is_empty() {
                    version = Some(clean);
                }
            }
        }
    }

    FfmpegInfo {
        available: ffmpeg.is_file(),
        dir: Some(dir),
        ffmpeg: if ffmpeg.is_file() { Some(ffmpeg) } else { None },
        ffprobe: if ffprobe.is_file() { Some(ffprobe) } else { None },
        version,
    }
}

fn get_ytdlp_version() -> Option<String> {
    let bin = find_ytdlp()?;
    let mut cmd = bin.command();
    cmd.arg("--version");
    no_window(&mut cmd);
    let out = cmd.output().ok()?;
    if !out.status.success() {
        return None;
    }
    let v = String::from_utf8_lossy(&out.stdout).trim().to_string();
    if v.is_empty() { None } else { Some(v) }
}

fn detect_platform(url: &str, extractor: &str) -> String {
    let low = if !extractor.is_empty() {
        extractor.to_lowercase()
    } else {
        url.to_lowercase()
    };
    if low.contains("youtube") || low.contains("youtu.be") {
        "youtube".to_string()
    } else if low.contains("twitter") || low.contains("x.com") {
        "twitter".to_string()
    } else if low.contains("tiktok") {
        "tiktok".to_string()
    } else if low.contains("instagram") {
        "instagram".to_string()
    } else if low.contains("twitch") {
        "twitch".to_string()
    } else if low.contains("reddit") {
        "reddit".to_string()
    } else {
        "other".to_string()
    }
}

fn sanitize_filename(name: &str) -> String {
    let forbidden = ['<', '>', ':', '"', '/', '\\', '|', '?', '*'];
    let mut cleaned: String = name
        .chars()
        .filter(|c| !forbidden.contains(c) && !c.is_control())
        .collect();
    cleaned = cleaned.split_whitespace().collect::<Vec<_>>().join(" ");
    cleaned = cleaned.trim_matches(|c| c == ' ' || c == '.').to_string();
    if cleaned.is_empty() {
        cleaned = "video".to_string();
    }
    if cleaned.chars().count() > 110 {
        cleaned = cleaned.chars().take(110).collect::<String>();
        cleaned = cleaned.trim_matches(|c| c == ' ' || c == '.').to_string();
    }
    cleaned
}

fn unique_path(dir: &Path, stem: &str, ext: &str) -> PathBuf {
    let _ = fs::create_dir_all(dir);
    let first = dir.join(format!("{stem}.{ext}"));
    if !first.exists() {
        return first;
    }
    let mut idx = 2u32;
    loop {
        let cand = dir.join(format!("{stem} ({idx}).{ext}"));
        if !cand.exists() {
            return cand;
        }
        idx += 1;
    }
}

fn move_file_cross_device(src: &Path, dst: &Path) -> Result<(), String> {
    if fs::rename(src, dst).is_ok() {
        return Ok(());
    }
    fs::copy(src, dst).map_err(|e| format!("Failed to save output file: {e}"))?;
    let _ = fs::remove_file(src);
    Ok(())
}

fn probe_video_meta(ffprobe: Option<&PathBuf>, video_path: &Path) -> (u32, u32, f64) {
    let Some(fp) = ffprobe else {
        return (1920, 1080, 0.0);
    };
    let mut cmd = Command::new(fp);
    cmd.args([
        "-v",
        "error",
        "-select_streams",
        "v:0",
        "-show_entries",
        "stream=width,height:format=duration",
        "-of",
        "json",
    ])
    .arg(video_path);
    no_window(&mut cmd);
    let Ok(out) = cmd.output() else {
        return (1920, 1080, 0.0);
    };
    let Ok(val) = serde_json::from_slice::<Value>(&out.stdout) else {
        return (1920, 1080, 0.0);
    };
    let w = val
        .pointer("/streams/0/width")
        .and_then(|x| x.as_u64())
        .unwrap_or(1920) as u32;
    let h = val
        .pointer("/streams/0/height")
        .and_then(|x| x.as_u64())
        .unwrap_or(1080) as u32;
    let dur = val
        .pointer("/format/duration")
        .and_then(|x| x.as_str())
        .and_then(|s| s.parse::<f64>().ok())
        .unwrap_or(0.0);
    (w, h, dur)
}

fn build_force_style(style_preset: &str, size_preset: &str, is_vertical: bool) -> String {
    let font_size = match size_preset {
        "small" => if is_vertical { 10 } else { 12 },
        "large" => if is_vertical { 14 } else { 18 },
        _ => if is_vertical { 12 } else { 15 },
    };
    let margin_v = if is_vertical { 24 } else { 8 };
    let margin_lr = if is_vertical { 12 } else { 16 };

    match style_preset {
        "boxed" => format!(
            "FontName=Arial,FontSize={font_size},PrimaryColour=&H00FFFFFF,OutlineColour=&H99000000,BackColour=&H99000000,BorderStyle=3,Outline=4,Shadow=0,MarginV={margin_v},MarginL={margin_lr},MarginR={margin_lr}"
        ),
        "gold" => format!(
            "FontName=Arial,FontSize={font_size},Bold=1,PrimaryColour=&H0069E1FF,OutlineColour=&H00000000,BorderStyle=1,Outline=2,Shadow=1,MarginV={margin_v},MarginL={margin_lr},MarginR={margin_lr}"
        ),
        _ => format!(
            "FontName=Arial,FontSize={font_size},PrimaryColour=&H00FFFFFF,OutlineColour=&H00000000,BorderStyle=1,Outline=1.5,Shadow=1,MarginV={margin_v},MarginL={margin_lr},MarginR={margin_lr}"
        ),
    }
}

fn kill_pid(pid: u32) {
    #[cfg(windows)]
    {
        let mut cmd = Command::new("taskkill");
        cmd.args(["/F", "/T", "/PID", &pid.to_string()]);
        no_window(&mut cmd);
        let _ = cmd.output();
    }
    #[cfg(not(windows))]
    {
        let _ = Command::new("kill").args(["-9", &pid.to_string()]).output();
    }
}

fn update_job<F: FnOnce(&mut JobState)>(jobs: &Arc<Mutex<HashMap<String, JobState>>>, id: &str, f: F) {
    if let Ok(mut map) = jobs.lock() {
        if let Some(j) = map.get_mut(id) {
            f(j);
        }
    }
}

fn is_cancelled(jobs: &Arc<Mutex<HashMap<String, JobState>>>, id: &str) -> bool {
    if let Ok(map) = jobs.lock() {
        if let Some(j) = map.get(id) {
            return j.cancel_requested;
        }
    }
    false
}

#[tauri::command]
async fn get_status() -> Result<Value, String> {
    tauri::async_runtime::spawn_blocking(|| {
        let ff = get_ffmpeg_info();
        let ytdlp_ver = get_ytdlp_version();
        let cfg = load_config();
        let hist = load_history();
        json!({
            "ok": true,
            "ytdlp_version": ytdlp_ver,
            "ffmpeg": {
                "available": ff.available,
                "version": ff.version,
                "dir": ff.dir.map(|p| p.to_string_lossy().to_string()),
            },
            "config": cfg,
            "history": hist,
        })
    })
    .await
    .map_err(|e| e.to_string())
}

#[tauri::command]
async fn analyze_url(url: String, cookies_browser: Option<String>) -> Result<Value, String> {
    let url = url.trim().to_string();
    if url.is_empty() {
        return Err("Please enter a video URL.".to_string());
    }
    let cookies = cookies_browser.unwrap_or_else(|| "none".to_string());

    tauri::async_runtime::spawn_blocking(move || {
        let bin = find_ytdlp().ok_or_else(|| "yt-dlp not found on this machine.".to_string())?;
        let ff = get_ffmpeg_info();

        let mut cmd = bin.command();
        cmd.args(["--dump-single-json", "--no-playlist", "--no-warnings", "--skip-download"]);
        if let Some(ffdir) = &ff.dir {
            cmd.arg("--ffmpeg-location").arg(ffdir);
        }
        if cookies != "none" && !cookies.is_empty() {
            cmd.arg("--cookies-from-browser").arg(&cookies);
        }
        cmd.arg(&url);
        no_window(&mut cmd);

        let out = cmd.output().map_err(|e| format!("Failed to run yt-dlp: {e}"))?;
        if !out.status.success() {
            let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
            return Err(if err.is_empty() {
                "Could not inspect this link.".to_string()
            } else {
                err.lines().last().unwrap_or(&err).to_string()
            });
        }

        let mut info: Value = serde_json::from_slice(&out.stdout)
            .map_err(|e| format!("Failed to parse video metadata: {e}"))?;
        if let Some(first) = info.get("entries").and_then(|e| e.as_array()).and_then(|a| a.first()).cloned() {
            info = first;
        }

        let mut height_set: BTreeSet<u64> = BTreeSet::new();
        if let Some(formats) = info.get("formats").and_then(|f| f.as_array()) {
            for f in formats {
                let vcodec = f.get("vcodec").and_then(|x| x.as_str()).unwrap_or("none");
                if vcodec != "none" {
                    if let Some(h) = f.get("height").and_then(|x| x.as_u64()) {
                        if h > 0 {
                            height_set.insert(h);
                        }
                    }
                }
            }
        }
        let heights: Vec<u64> = height_set.into_iter().rev().collect();

        let mut manual_subs: Vec<Value> = Vec::new();
        let mut seen_manual: BTreeSet<String> = BTreeSet::new();
        if let Some(subs) = info.get("subtitles").and_then(|s| s.as_object()) {
            for (lang, tracks) in subs {
                if lang == "live_chat" {
                    continue;
                }
                let name = tracks
                    .as_array()
                    .and_then(|a| a.first())
                    .and_then(|t| t.get("name"))
                    .and_then(|n| n.as_str())
                    .unwrap_or(lang);
                seen_manual.insert(lang.clone());
                manual_subs.push(json!({ "code": lang, "label": name, "auto": false }));
            }
        }

        let mut auto_subs: Vec<Value> = Vec::new();
        if let Some(asubs) = info.get("automatic_captions").and_then(|s| s.as_object()) {
            let priority = ["en", "en-orig", "en-US", "zh-Hans", "zh-Hant", "ja", "ko", "es", "fr", "de", "pt", "ru", "ar"];
            let mut keys: Vec<String> = priority
                .iter()
                .filter(|k| asubs.contains_key(**k))
                .map(|k| k.to_string())
                .collect();
            for k in asubs.keys() {
                if !keys.contains(k) {
                    keys.push(k.clone());
                }
            }
            for lang in keys.into_iter().take(30) {
                if lang == "live_chat" || seen_manual.contains(&lang) {
                    continue;
                }
                let name = asubs
                    .get(&lang)
                    .and_then(|t| t.as_array())
                    .and_then(|a| a.first())
                    .and_then(|t| t.get("name"))
                    .and_then(|n| n.as_str())
                    .unwrap_or(&lang);
                auto_subs.push(json!({
                    "code": lang,
                    "label": format!("{name} (Auto)"),
                    "auto": true
                }));
            }
        }

        let has_manual = !manual_subs.is_empty();
        let mut all_subs = manual_subs;
        all_subs.extend(auto_subs);

        let extractor = info
            .get("extractor_key")
            .or_else(|| info.get("extractor"))
            .and_then(|x| x.as_str())
            .unwrap_or("Web");

        let thumbnail = info
            .get("thumbnail")
            .and_then(|x| x.as_str())
            .map(|s| s.to_string())
            .or_else(|| {
                info.get("thumbnails")
                    .and_then(|t| t.as_array())
                    .and_then(|a| a.last())
                    .and_then(|t| t.get("url"))
                    .and_then(|u| u.as_str())
                    .map(|s| s.to_string())
            });

        Ok(json!({
            "ok": true,
            "meta": {
                "url": url,
                "id": info.get("id").and_then(|x| x.as_str()).unwrap_or(""),
                "title": info.get("title").and_then(|x| x.as_str()).unwrap_or("Untitled Video"),
                "uploader": info.get("uploader")
                    .or_else(|| info.get("channel"))
                    .or_else(|| info.get("creator"))
                    .and_then(|x| x.as_str())
                    .unwrap_or("Unknown Creator"),
                "platform": detect_platform(&url, extractor),
                "extractor": extractor,
                "duration": info.get("duration").and_then(|x| x.as_f64()).unwrap_or(0.0),
                "thumbnail": thumbnail,
                "heights": heights,
                "has_manual_subtitles": has_manual,
                "has_any_subtitles": !all_subs.is_empty(),
                "subtitles": all_subs,
            }
        }))
    })
    .await
    .map_err(|e| e.to_string())?
}

fn run_download_worker(job_id: String, payload: DownloadPayload, jobs: Arc<Mutex<HashMap<String, JobState>>>) {
    let url = payload.url.trim().to_string();
    let quality = payload.quality.unwrap_or_else(|| "1080".to_string());
    let out_format = payload.format.unwrap_or_else(|| "mp4".to_string()).to_lowercase();
    let subtitles_enabled = payload.subtitles_enabled.unwrap_or(false);
    let subtitle_mode = payload.subtitle_mode.unwrap_or_else(|| "burn".to_string()).to_lowercase();
    let subtitle_lang = payload.subtitle_lang.unwrap_or_else(|| "en".to_string());
    let subtitle_style = payload.subtitle_style.unwrap_or_else(|| "cinema".to_string()).to_lowercase();
    let subtitle_size = payload.subtitle_size.unwrap_or_else(|| "medium".to_string()).to_lowercase();
    let cookies = payload.cookies_browser.unwrap_or_else(|| "none".to_string()).to_lowercase();
    let output_dir_str = payload
        .output_dir
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| load_config().output_dir);
    let output_dir = PathBuf::from(&output_dir_str);
    let _ = fs::create_dir_all(&output_dir);

    let temp_dir = std::env::temp_dir().join(format!("leafre_{}", &job_id[..8]));
    let _ = fs::create_dir_all(&temp_dir);

    let result: Result<HistoryEntry, String> = (|| {
        let bin = find_ytdlp().ok_or_else(|| "yt-dlp not found on this machine.".to_string())?;
        let ff = get_ffmpeg_info();

        update_job(&jobs, &job_id, |j| {
            j.status = "running".to_string();
            j.stage = "STARTING".to_string();
            j.percent = 2.0;
            j.detail = "Resolving stream metadata...".to_string();
        });

        let audio_only = quality == "audio" || out_format == "mp3" || out_format == "m4a";
        let target_ext = if audio_only {
            if out_format == "mp3" { "mp3" } else { "m4a" }
        } else if out_format == "mkv" {
            "mkv"
        } else {
            "mp4"
        };

        let fmt_selector = if audio_only {
            "bestaudio/best".to_string()
        } else if quality == "best" {
            "bestvideo+bestaudio/best".to_string()
        } else {
            let digits: String = quality.chars().filter(|c| c.is_ascii_digit()).collect();
            let h = if digits.is_empty() { "1080" } else { &digits };
            format!("bestvideo[height<={h}][ext=mp4]+bestaudio[ext=m4a]/bestvideo[height<={h}]+bestaudio/best[height<={h}]/best")
        };

        let will_burn = subtitles_enabled && subtitle_mode == "burn" && !audio_only;

        let mut cmd = bin.command();
        cmd.args([
            "-f",
            &fmt_selector,
            "--no-playlist",
            "--no-warnings",
            "--newline",
            "--write-info-json",
            "--progress-template",
            "download:AVPROG|%(progress._percent_str)s|%(progress._speed_str)s|%(progress._eta_str)s",
            "-o",
            &temp_dir.join("media.%(ext)s").to_string_lossy(),
        ]);

        if let Some(ffdir) = &ff.dir {
            cmd.arg("--ffmpeg-location").arg(ffdir);
        }
        if cookies != "none" && !cookies.is_empty() {
            cmd.arg("--cookies-from-browser").arg(&cookies);
        }
        if audio_only {
            cmd.args(["-x", "--audio-format", target_ext, "--audio-quality", "192K"]);
        } else {
            cmd.args(["--merge-output-format", target_ext]);
        }
        if subtitles_enabled && !audio_only {
            cmd.args([
                "--write-subs",
                "--write-auto-subs",
                "--sub-langs",
                if subtitle_lang.is_empty() { "en" } else { &subtitle_lang },
                "--sub-format",
                "vtt/srt/best",
            ]);
        }
        cmd.arg(&url);
        cmd.stdout(Stdio::piped()).stderr(Stdio::piped());
        no_window(&mut cmd);

        let mut child = cmd.spawn().map_err(|e| format!("Failed to launch yt-dlp: {e}"))?;
        let pid = child.id();
        update_job(&jobs, &job_id, |j| j.child_pid = Some(pid));

        let stderr_handle = child.stderr.take().map(|err_pipe| {
            std::thread::spawn(move || {
                let mut buf = String::new();
                let mut rdr = BufReader::new(err_pipe);
                let _ = std::io::Read::read_to_string(&mut rdr, &mut buf);
                buf
            })
        });

        let max_dl_pct = if will_burn { 65.0 } else { 90.0 };
        if let Some(stdout) = child.stdout.take() {
            let reader = BufReader::new(stdout);
            for line in reader.lines().map_while(Result::ok) {
                if is_cancelled(&jobs, &job_id) {
                    kill_pid(pid);
                    return Err("CANCELLED".to_string());
                }
                if let Some(rest) = line.strip_prefix("AVPROG|") {
                    let parts: Vec<&str> = rest.split('|').collect();
                    let pct_raw = parts.first().copied().unwrap_or("0").trim().trim_end_matches('%');
                    let pct = pct_raw.parse::<f64>().unwrap_or(0.0).clamp(0.0, 100.0);
                    let speed = parts.get(1).copied().unwrap_or("").trim().replace("NA", "");
                    let eta = parts.get(2).copied().unwrap_or("").trim().replace("NA", "");
                    let overall = 5.0 + (pct / 100.0) * (max_dl_pct - 5.0);
                    update_job(&jobs, &job_id, |j| {
                        j.stage = if audio_only { "DOWNLOADING AUDIO" } else { "DOWNLOADING" }.to_string();
                        j.percent = (overall * 10.0).round() / 10.0;
                        j.speed = speed.clone();
                        j.eta = if eta.is_empty() { String::new() } else { format!("ETA {eta}") };
                        j.detail = format!("{pct:.1}% downloaded");
                    });
                }
            }
        }

        let status = child.wait().map_err(|e| format!("yt-dlp wait error: {e}"))?;
        update_job(&jobs, &job_id, |j| j.child_pid = None);
        if is_cancelled(&jobs, &job_id) {
            return Err("CANCELLED".to_string());
        }
        let stderr_txt = stderr_handle.and_then(|h| h.join().ok()).unwrap_or_default();
        if !status.success() {
            let msg = stderr_txt.lines().last().unwrap_or("Download failed").to_string();
            return Err(msg);
        }

        // Parse metadata from info.json
        let mut title = "video".to_string();
        let mut uploader = "Unknown".to_string();
        let mut platform = detect_platform(&url, "");
        let mut thumbnail: Option<String> = None;
        let mut info_duration = 0.0_f64;

        if let Ok(entries) = fs::read_dir(&temp_dir) {
            for ent in entries.flatten() {
                let p = ent.path();
                if p.to_string_lossy().ends_with(".info.json") {
                    if let Ok(raw) = fs::read_to_string(&p) {
                        if let Ok(v) = serde_json::from_str::<Value>(&raw) {
                            if let Some(t) = v.get("title").and_then(|x| x.as_str()) {
                                title = t.to_string();
                            }
                            if let Some(u) = v.get("uploader").or_else(|| v.get("channel")).and_then(|x| x.as_str()) {
                                uploader = u.to_string();
                            }
                            let ex = v.get("extractor_key").or_else(|| v.get("extractor")).and_then(|x| x.as_str()).unwrap_or("");
                            platform = detect_platform(&url, ex);
                            thumbnail = v.get("thumbnail").and_then(|x| x.as_str()).map(|s| s.to_string());
                            info_duration = v.get("duration").and_then(|x| x.as_f64()).unwrap_or(0.0);
                        }
                    }
                    break;
                }
            }
        }

        // Find downloaded media and subtitle files
        let mut media_file: Option<PathBuf> = None;
        let mut media_size: u64 = 0;
        let mut sub_file: Option<PathBuf> = None;

        if let Ok(entries) = fs::read_dir(&temp_dir) {
            for ent in entries.flatten() {
                let p = ent.path();
                if !p.is_file() {
                    continue;
                }
                let ext = p.extension().and_then(|e| e.to_str()).unwrap_or("").to_lowercase();
                if matches!(ext.as_str(), "mp4" | "mkv" | "webm" | "mp3" | "m4a") {
                    let sz = p.metadata().map(|m| m.len()).unwrap_or(0);
                    if sz >= media_size {
                        media_size = sz;
                        media_file = Some(p);
                    }
                } else if matches!(ext.as_str(), "vtt" | "srt" | "ass") && sub_file.is_none() {
                    sub_file = Some(p);
                }
            }
        }

        let media_file = media_file.ok_or_else(|| "Download completed, but media file was not found.".to_string())?;
        let safe_title = sanitize_filename(&title);
        let final_path: PathBuf;
        let subtitle_note: String;

        if audio_only {
            let ext = media_file.extension().and_then(|e| e.to_str()).unwrap_or(target_ext);
            final_path = unique_path(&output_dir, &safe_title, ext);
            move_file_cross_device(&media_file, &final_path)?;
            subtitle_note = "Audio only".to_string();
        } else if subtitles_enabled && sub_file.is_some() && ff.available {
            let sub_src = sub_file.unwrap();
            let ffmpeg_exe = ff.ffmpeg.as_ref().unwrap();
            let sub_ext = sub_src.extension().and_then(|e| e.to_str()).unwrap_or("vtt").to_lowercase();
            let clean_sub = temp_dir.join(format!("sub.{sub_ext}"));
            if sub_src != clean_sub {
                let _ = fs::copy(&sub_src, &clean_sub);
            }

            if subtitle_mode == "burn" {
                update_job(&jobs, &job_id, |j| {
                    j.stage = "BURNING SUBTITLES".to_string();
                    j.percent = 66.0;
                    j.speed.clear();
                    j.eta.clear();
                    j.detail = "Rendering subtitles onto video...".to_string();
                });

                let (vw, vh, probed_dur) = probe_video_meta(ff.ffprobe.as_ref(), &media_file);
                let total_dur = if probed_dur > 0.0 { probed_dur } else { info_duration };
                let force_style = build_force_style(&subtitle_style, &subtitle_size, vh > vw);
                let burned_name = format!("burned.{target_ext}");
                let burned_path = temp_dir.join(&burned_name);
                let vf_arg = format!("subtitles=sub.{sub_ext}:force_style='{force_style}'");

                let mut fcmd = Command::new(ffmpeg_exe);
                fcmd.current_dir(&temp_dir);
                fcmd.args([
                    "-y",
                    "-i",
                    &media_file.file_name().unwrap().to_string_lossy(),
                    "-vf",
                    &vf_arg,
                    "-c:v",
                    "libx264",
                    "-preset",
                    "fast",
                    "-crf",
                    "20",
                    "-pix_fmt",
                    "yuv420p",
                    "-c:a",
                    "copy",
                ]);
                if target_ext == "mp4" {
                    fcmd.args(["-movflags", "+faststart"]);
                }
                fcmd.args(["-progress", "pipe:1", "-nostats", &burned_name]);
                fcmd.stdout(Stdio::piped()).stderr(Stdio::piped());
                no_window(&mut fcmd);

                let mut fchild = fcmd.spawn().map_err(|e| format!("Failed to start FFmpeg: {e}"))?;
                let fpid = fchild.id();
                update_job(&jobs, &job_id, |j| j.child_pid = Some(fpid));

                let ferr_handle = fchild.stderr.take().map(|err_pipe| {
                    std::thread::spawn(move || {
                        let mut buf = String::new();
                        let mut rdr = BufReader::new(err_pipe);
                        let _ = std::io::Read::read_to_string(&mut rdr, &mut buf);
                        buf
                    })
                });

                if let Some(stdout) = fchild.stdout.take() {
                    let reader = BufReader::new(stdout);
                    for line in reader.lines().map_while(Result::ok) {
                        if is_cancelled(&jobs, &job_id) {
                            kill_pid(fpid);
                            return Err("CANCELLED".to_string());
                        }
                        if let Some(ms_str) = line.strip_prefix("out_time_ms=") {
                            if total_dur > 0.0 {
                                if let Ok(us) = ms_str.trim().parse::<f64>() {
                                    let burn_pct = ((us / 1_000_000.0) / total_dur * 100.0).clamp(0.0, 100.0);
                                    let overall = 66.0 + (burn_pct / 100.0) * 32.0;
                                    update_job(&jobs, &job_id, |j| {
                                        j.stage = "BURNING SUBTITLES".to_string();
                                        j.percent = (overall * 10.0).round() / 10.0;
                                        j.detail = format!("Rendering subtitles {:.0}%", burn_pct);
                                    });
                                }
                            }
                        }
                    }
                }

                let fstatus = fchild.wait().map_err(|e| format!("FFmpeg wait error: {e}"))?;
                update_job(&jobs, &job_id, |j| j.child_pid = None);
                if is_cancelled(&jobs, &job_id) {
                    return Err("CANCELLED".to_string());
                }
                let ferr = ferr_handle.and_then(|h| h.join().ok()).unwrap_or_default();
                if !fstatus.success() {
                    let tail = ferr.lines().rev().take(3).collect::<Vec<_>>().into_iter().rev().collect::<Vec<_>>().join(" ");
                    return Err(format!("Subtitle burn-in failed: {tail}"));
                }

                final_path = unique_path(&output_dir, &format!("{safe_title} [CC]"), target_ext);
                move_file_cross_device(&burned_path, &final_path)?;
                subtitle_note = format!("Burned-in ({subtitle_lang})");
            } else if subtitle_mode == "soft" {
                update_job(&jobs, &job_id, |j| {
                    j.stage = "EMBEDDING SUBTITLES".to_string();
                    j.percent = 92.0;
                    j.detail = "Muxing subtitle track...".to_string();
                });

                let muxed_name = format!("muxed.{target_ext}");
                let muxed_path = temp_dir.join(&muxed_name);
                let sub_codec = if target_ext == "mp4" { "mov_text" } else { "srt" };
                let lang_tag: String = if subtitle_lang.len() >= 3 {
                    subtitle_lang[..3].to_string()
                } else {
                    "eng".to_string()
                };

                let mut fcmd = Command::new(ffmpeg_exe);
                fcmd.current_dir(&temp_dir).args([
                    "-y",
                    "-i",
                    &media_file.file_name().unwrap().to_string_lossy(),
                    "-i",
                    &format!("sub.{sub_ext}"),
                    "-map",
                    "0:v",
                    "-map",
                    "0:a?",
                    "-map",
                    "1:0",
                    "-c:v",
                    "copy",
                    "-c:a",
                    "copy",
                    "-c:s",
                    sub_codec,
                    "-metadata:s:s:0",
                    &format!("language={lang_tag}"),
                    &muxed_name,
                ]);
                no_window(&mut fcmd);
                let out = fcmd.output().map_err(|e| format!("FFmpeg mux failed: {e}"))?;
                if !out.status.success() {
                    return Err("FFmpeg soft subtitle muxing failed.".to_string());
                }
                final_path = unique_path(&output_dir, &safe_title, target_ext);
                move_file_cross_device(&muxed_path, &final_path)?;
                subtitle_note = format!("Soft track ({subtitle_lang})");
            } else {
                let ext = media_file.extension().and_then(|e| e.to_str()).unwrap_or(target_ext);
                final_path = unique_path(&output_dir, &safe_title, ext);
                move_file_cross_device(&media_file, &final_path)?;
                let sub_dest = final_path.with_extension(format!("{subtitle_lang}.{sub_ext}"));
                let _ = move_file_cross_device(&sub_src, &sub_dest);
                subtitle_note = format!("Saved {} ({subtitle_lang})", sub_ext.to_uppercase());
            }
        } else {
            let ext = media_file.extension().and_then(|e| e.to_str()).unwrap_or(target_ext);
            final_path = unique_path(&output_dir, &safe_title, ext);
            move_file_cross_device(&media_file, &final_path)?;
            subtitle_note = if subtitles_enabled {
                "No subtitles on source".to_string()
            } else {
                "No subtitles".to_string()
            };
        }

        let file_size = final_path.metadata().map(|m| m.len()).unwrap_or(0);
        let file_name = final_path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("video")
            .to_string();
        let created_at = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);

        let entry = HistoryEntry {
            id: job_id.clone(),
            title,
            uploader,
            platform,
            url,
            thumbnail,
            file_path: final_path.to_string_lossy().to_string(),
            file_name,
            file_size,
            quality: if audio_only {
                "Audio".to_string()
            } else if quality.chars().all(|c| c.is_ascii_digit()) {
                format!("{quality}p")
            } else {
                quality.to_uppercase()
            },
            format: final_path
                .extension()
                .and_then(|e| e.to_str())
                .unwrap_or("MP4")
                .to_uppercase(),
            subtitles: subtitle_note,
            created_at,
        };
        add_history_entry(entry.clone());
        Ok(entry)
    })();

    let _ = fs::remove_dir_all(&temp_dir);

    match result {
        Ok(entry) => {
            let fname = entry.file_name.clone();
            update_job(&jobs, &job_id, |j| {
                j.status = "completed".to_string();
                j.stage = "DONE".to_string();
                j.percent = 100.0;
                j.speed.clear();
                j.eta.clear();
                j.detail = format!("Saved {fname}");
                j.result = Some(entry);
            });
        }
        Err(e) if e == "CANCELLED" => {
            update_job(&jobs, &job_id, |j| {
                j.status = "cancelled".to_string();
                j.stage = "CANCELLED".to_string();
                j.detail = "Download cancelled.".to_string();
            });
        }
        Err(e) => {
            update_job(&jobs, &job_id, |j| {
                j.status = "error".to_string();
                j.stage = "FAILED".to_string();
                j.detail = e.clone();
                j.error = Some(e);
            });
        }
    }
}

#[tauri::command]
fn start_download(payload: DownloadPayload, state: State<AppState>) -> Result<Value, String> {
    if payload.url.trim().is_empty() {
        return Err("Please enter a video URL.".to_string());
    }
    let job_id = Uuid::new_v4().simple().to_string();
    let initial = JobState {
        id: job_id.clone(),
        status: "queued".to_string(),
        stage: "QUEUED".to_string(),
        percent: 0.0,
        speed: String::new(),
        eta: String::new(),
        detail: "Queued...".to_string(),
        error: None,
        result: None,
        cancel_requested: false,
        child_pid: None,
    };
    {
        let mut map = state.jobs.lock().map_err(|_| "State lock failed".to_string())?;
        map.insert(job_id.clone(), initial);
    }
    let jobs_arc = Arc::clone(&state.jobs);
    let jid = job_id.clone();
    std::thread::spawn(move || run_download_worker(jid, payload, jobs_arc));
    Ok(json!({ "ok": true, "job_id": job_id }))
}

#[tauri::command]
fn get_job(job_id: String, state: State<AppState>) -> Result<Value, String> {
    let map = state.jobs.lock().map_err(|_| "State lock failed".to_string())?;
    let job = map.get(&job_id).ok_or_else(|| "Job not found".to_string())?;
    Ok(json!({ "ok": true, "job": job }))
}

#[tauri::command]
fn cancel_job(job_id: String, state: State<AppState>) -> Result<Value, String> {
    let mut map = state.jobs.lock().map_err(|_| "State lock failed".to_string())?;
    let job = map.get_mut(&job_id).ok_or_else(|| "Job not found".to_string())?;
    job.cancel_requested = true;
    if let Some(pid) = job.child_pid {
        kill_pid(pid);
    }
    Ok(json!({ "ok": true }))
}

#[tauri::command]
fn save_settings(payload: Value) -> Result<Value, String> {
    let mut cfg = load_config();
    if let Some(v) = payload.get("output_dir").and_then(|x| x.as_str()) {
        if !v.trim().is_empty() {
            cfg.output_dir = v.trim().to_string();
        }
    }
    if let Some(v) = payload.get("default_quality").and_then(|x| x.as_str()) {
        cfg.default_quality = v.to_string();
    }
    if let Some(v) = payload.get("default_format").and_then(|x| x.as_str()) {
        cfg.default_format = v.to_string();
    }
    if let Some(v) = payload.get("default_subtitles_enabled").and_then(|x| x.as_bool()) {
        cfg.default_subtitles_enabled = v;
    }
    if let Some(v) = payload.get("default_subtitle_mode").and_then(|x| x.as_str()) {
        cfg.default_subtitle_mode = v.to_string();
    }
    if let Some(v) = payload.get("default_subtitle_style").and_then(|x| x.as_str()) {
        cfg.default_subtitle_style = v.to_string();
    }
    if let Some(v) = payload.get("default_subtitle_size").and_then(|x| x.as_str()) {
        cfg.default_subtitle_size = v.to_string();
    }
    if let Some(v) = payload.get("default_cookies_browser").and_then(|x| x.as_str()) {
        cfg.default_cookies_browser = v.to_string();
    }
    save_config_struct(&cfg);
    Ok(json!({ "ok": true, "config": cfg }))
}

#[tauri::command]
async fn browse_folder(initial_dir: Option<String>) -> Result<Value, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let mut dialog = rfd::FileDialog::new().set_title("Select Download Folder");
        if let Some(dir) = initial_dir {
            let p = PathBuf::from(dir);
            if p.is_dir() {
                dialog = dialog.set_directory(p);
            }
        }
        let chosen = dialog.pick_folder().map(|p| p.to_string_lossy().to_string());
        if let Some(ref c) = chosen {
            let mut cfg = load_config();
            cfg.output_dir = c.clone();
            save_config_struct(&cfg);
        }
        json!({ "ok": true, "path": chosen })
    })
    .await
    .map_err(|e| e.to_string())
}

#[tauri::command]
fn open_folder(path: Option<String>) -> Result<Value, String> {
    let target = path
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| load_config().output_dir);
    let p = PathBuf::from(&target);

    #[cfg(windows)]
    {
        if p.is_file() {
            let _ = Command::new("explorer")
                .arg(format!("/select,{}", p.to_string_lossy()))
                .spawn();
        } else if p.is_dir() {
            let _ = Command::new("explorer").arg(&p).spawn();
        } else if let Some(parent) = p.parent() {
            if parent.exists() {
                let _ = Command::new("explorer").arg(parent).spawn();
            }
        }
    }

    #[cfg(target_os = "macos")]
    {
        if p.is_file() {
            let _ = Command::new("open").args(["-R", &p.to_string_lossy()]).spawn();
        } else {
            let _ = Command::new("open").arg(&p).spawn();
        }
    }

    #[cfg(all(unix, not(target_os = "macos")))]
    {
        let dir = if p.is_file() { p.parent().unwrap_or(&p) } else { &p };
        let _ = Command::new("xdg-open").arg(dir).spawn();
    }

    Ok(json!({ "ok": true }))
}

#[tauri::command]
fn open_file(path: String) -> Result<Value, String> {
    let p = PathBuf::from(&path);
    if !p.is_file() {
        return Err("File not found on disk.".to_string());
    }

    #[cfg(windows)]
    {
        let mut cmd = Command::new("cmd");
        cmd.args(["/C", "start", "", &p.to_string_lossy()]);
        no_window(&mut cmd);
        let _ = cmd.spawn();
    }

    #[cfg(target_os = "macos")]
    {
        let _ = Command::new("open").arg(&p).spawn();
    }

    #[cfg(all(unix, not(target_os = "macos")))]
    {
        let _ = Command::new("xdg-open").arg(&p).spawn();
    }

    Ok(json!({ "ok": true }))
}

#[tauri::command]
fn delete_history(id: String) -> Result<Value, String> {
    let items: Vec<HistoryEntry> = load_history().into_iter().filter(|i| i.id != id).collect();
    save_history(&items);
    Ok(json!({ "ok": true, "history": items }))
}

#[tauri::command]
async fn update_ytdlp() -> Result<Value, String> {
    tauri::async_runtime::spawn_blocking(|| {
        let py = which_on_path("python")
            .or_else(|| which_on_path("python3"));
        if let Some(py_exe) = py {
            let mut cmd = Command::new(py_exe);
            cmd.args(["-m", "pip", "install", "--user", "-U", "yt-dlp"]);
            no_window(&mut cmd);
            let out = cmd.output().map_err(|e| format!("Update failed: {e}"))?;
            if out.status.success() {
                return Ok(json!({ "ok": true, "message": "yt-dlp updated successfully." }));
            }
        }
        if let Some(YtDlpBin::Direct(exe)) = find_ytdlp() {
            let mut cmd = Command::new(exe);
            cmd.arg("-U");
            no_window(&mut cmd);
            let out = cmd.output().map_err(|e| format!("Update failed: {e}"))?;
            if out.status.success() {
                return Ok(json!({ "ok": true, "message": "yt-dlp updated successfully." }));
            }
        }
        Err("Could not update yt-dlp automatically.".to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
fn window_minimize(window: tauri::Window) {
    let _ = window.minimize();
}

#[tauri::command]
fn window_close(window: tauri::Window) {
    let _ = window.close();
}

#[tauri::command]
fn window_start_drag(window: tauri::Window) {
    let _ = window.start_dragging();
}

#[cfg(windows)]
fn focus_existing_instance_if_running() -> bool {
    extern "system" {
        fn CreateMutexW(attrs: *const std::ffi::c_void, initial_owner: i32, name: *const u16) -> *mut std::ffi::c_void;
        fn GetLastError() -> u32;
        fn FindWindowW(class_name: *const u16, window_name: *const u16) -> *mut std::ffi::c_void;
        fn ShowWindow(hwnd: *mut std::ffi::c_void, cmd_show: i32) -> i32;
        fn SetForegroundWindow(hwnd: *mut std::ffi::c_void) -> i32;
    }
    const ERROR_ALREADY_EXISTS: u32 = 183;
    const SW_RESTORE: i32 = 9;

    let mutex_name: Vec<u16> = "Local\\LeafreDownloaderSingleInstance\0".encode_utf16().collect();
    let title: Vec<u16> = "Leafre\0".encode_utf16().collect();
    unsafe {
        let handle = CreateMutexW(std::ptr::null(), 1, mutex_name.as_ptr());
        if !handle.is_null() && GetLastError() == ERROR_ALREADY_EXISTS {
            let hwnd = FindWindowW(std::ptr::null(), title.as_ptr());
            if !hwnd.is_null() {
                ShowWindow(hwnd, SW_RESTORE);
                SetForegroundWindow(hwnd);
            }
            return true;
        }
    }
    false
}

#[cfg(not(windows))]
fn focus_existing_instance_if_running() -> bool {
    false
}

fn log_diag(msg: &str) {
    let p = data_dir().join("crash.log");
    let _ = fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(p)
        .and_then(|mut f| {
            use std::io::Write;
            writeln!(f, "{msg}")
        });
}

fn main() {
    if focus_existing_instance_if_running() {
        return;
    }

    std::panic::set_hook(Box::new(|info| {
        log_diag(&format!("PANIC: {info}"));
    }));

    let res = tauri::Builder::default()
        .manage(AppState {
            jobs: Arc::new(Mutex::new(HashMap::new())),
        })
        .invoke_handler(tauri::generate_handler![
            get_status,
            analyze_url,
            start_download,
            get_job,
            cancel_job,
            save_settings,
            browse_folder,
            open_folder,
            open_file,
            delete_history,
            update_ytdlp,
            window_minimize,
            window_close,
            window_start_drag,
        ])
        .run(tauri::generate_context!());

    if let Err(e) = res {
        log_diag(&format!("TAURI RUN ERROR: {e:?}"));
    }
}
