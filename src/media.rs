use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use serde_json::Value;

pub type Res<T> = Result<T, String>;

pub const VIDEO_EXTS: &[&str] = &["mp4", "mkv", "mov", "avi", "webm", "ts", "m4v", "wmv", "flv"];

#[derive(Clone, Debug, Default, PartialEq)]
pub struct AudioTrack {
    pub format: String,
    pub codec: String,
    pub profile: String,
    pub channels: u64,
    pub channel_layout: String,
    pub sample_rate_hz: u64,
    pub bitrate_bps: u64,
    pub language: String,
    pub title: String,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct SubtitleTrack {
    pub codec: String,
    pub language: String,
    pub title: String,
    pub forced: bool,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Chapter {
    pub start_sec: f64,
    pub title: String,
}

#[derive(Clone, Debug, Default)]
pub struct Info {
    pub path: PathBuf,
    pub title: String,
    pub extension: String,
    pub container: String,
    pub container_long: String,
    pub seconds: f64,
    pub size_bytes: u64,
    pub overall_bitrate_bps: u64,
    pub width: u64,
    pub height: u64,
    pub sar: String,
    pub dar: String,
    pub raw_frame_rate: String,
    pub fps: f64,
    pub video_codec: String,
    pub video_profile: String,
    pub video_level: i64,
    pub video_bitrate_bps: u64,
    pub pix_fmt: String,
    pub bit_depth: String,
    pub dynamic_range: String,
    pub color_space: String,
    pub color_primaries: String,
    pub color_transfer: String,
    pub hdr_max_cll: String,
    pub audio: Vec<AudioTrack>,
    pub subtitles: Vec<SubtitleTrack>,
    pub chapters: Vec<Chapter>,
    pub tag_title: String,
    pub tag_encoder: String,
    pub tag_creation_time: String,
    pub tag_comment: String,
}

pub fn app_dir() -> PathBuf {
    std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(Path::to_path_buf))
        .unwrap_or_else(|| PathBuf::from("."))
}

pub fn hide_console(cmd: &mut Command) {
    #[cfg(windows)]
    std::os::windows::process::CommandExt::creation_flags(cmd, 0x0800_0000);
}

fn tool_cmd(name: &str) -> Command {
    let exe_name = format!("{name}.exe");
    let local = app_dir().join(&exe_name);
    let mut c = if local.exists() {
        Command::new(local)
    } else {
        let dev = Path::new("target").join("release").join(&exe_name);
        if dev.exists() {
            Command::new(dev)
        } else {
            Command::new(name)
        }
    };
    hide_console(&mut c);
    c
}

/// Cleans user-supplied paths (strips UTF-8 BOM, whitespace, and wrapping quotes).
pub fn clean_path_str(raw: &str) -> String {
    let s = raw.trim_start_matches('\u{FEFF}').trim();
    if s.len() >= 2 && s.starts_with('"') && s.ends_with('"') {
        s[1..s.len() - 1].trim().to_string()
    } else {
        s.to_string()
    }
}

pub fn is_video_file(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .map(|e| VIDEO_EXTS.contains(&e.to_ascii_lowercase().as_str()))
        .unwrap_or(false)
}

/// Recursively collects video files from dropped/picked paths (files or folders).
pub fn collect_video_paths(inputs: &[PathBuf]) -> Vec<PathBuf> {
    let mut out = Vec::new();
    let mut stack: Vec<PathBuf> = inputs.to_vec();
    while let Some(p) = stack.pop() {
        if p.is_dir() {
            if let Ok(entries) = std::fs::read_dir(&p) {
                let mut children: Vec<PathBuf> = entries
                    .filter_map(|e| e.ok().map(|de| de.path()))
                    .collect();
                children.sort();
                children.reverse();
                stack.extend(children);
            }
        } else if p.is_file() && is_video_file(&p) {
            out.push(p);
        }
    }
    out
}

pub fn find_font() -> Res<PathBuf> {
    for candidate in [
        "C:\\Windows\\Fonts\\segoeui.ttf",
        "C:\\Windows\\Fonts\\arial.ttf",
        "C:\\Windows\\Fonts\\calibri.ttf",
    ] {
        let p = Path::new(candidate);
        if p.exists() {
            return Ok(p.to_path_buf());
        }
    }
    Err("no usable Windows font found (expected segoeui.ttf, arial.ttf, or calibri.ttf)".into())
}

/// Runs `ffmpeg` with live cancel polling (kills child immediately if `cancel` becomes true).
pub fn ffmpeg_cancelable(dir: &Path, args: &[String], cancel: &AtomicBool) -> Res<()> {
    if cancel.load(Ordering::Relaxed) {
        return Err("Cancelled".into());
    }
    let mut child = tool_cmd("ffmpeg")
        .current_dir(dir)
        .args(["-v", "error", "-nostdin", "-y"])
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("ffmpeg not found ({e})"))?;

    let stderr_handle = child.stderr.take().map(|mut err| {
        std::thread::spawn(move || {
            let mut buf = String::new();
            let _ = err.read_to_string(&mut buf);
            buf
        })
    });

    loop {
        if cancel.load(Ordering::Relaxed) {
            let _ = child.kill();
            let _ = child.wait();
            return Err("Cancelled".into());
        }
        match child.try_wait() {
            Ok(Some(status)) => {
                let err_text = stderr_handle
                    .and_then(|h| h.join().ok())
                    .unwrap_or_default();
                if status.success() {
                    return Ok(());
                }
                let last = err_text
                    .lines()
                    .rev()
                    .map(str::trim)
                    .find(|l| !l.is_empty())
                    .unwrap_or("ffmpeg failed");
                return Err(last.to_string());
            }
            Ok(None) => std::thread::sleep(Duration::from_millis(40)),
            Err(e) => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(format!("ffmpeg wait error: {e}"));
            }
        }
    }
}

pub fn reveal_in_explorer(dir: &Path) {
    let mut c = Command::new("explorer.exe");
    c.arg(dir);
    hide_console(&mut c);
    let _ = c.spawn();
}

/// Copies UTF-8 text (including emoji) to Windows clipboard with zero subprocesses.
#[cfg(windows)]
pub fn copy_to_clipboard(text: &str) -> bool {
    use std::ffi::c_void;
    const CF_UNICODETEXT: u32 = 13;
    const GMEM_MOVEABLE: u32 = 0x0002;

    extern "system" {
        fn OpenClipboard(hwnd: *mut c_void) -> i32;
        fn CloseClipboard() -> i32;
        fn EmptyClipboard() -> i32;
        fn SetClipboardData(fmt: u32, hmem: *mut c_void) -> *mut c_void;
        fn GlobalAlloc(flags: u32, bytes: usize) -> *mut c_void;
        fn GlobalLock(hmem: *mut c_void) -> *mut c_void;
        fn GlobalUnlock(hmem: *mut c_void) -> i32;
        fn GlobalFree(hmem: *mut c_void) -> *mut c_void;
    }

    let utf16: Vec<u16> = text.encode_utf16().chain(std::iter::once(0)).collect();
    let bytes = utf16.len() * 2;
    unsafe {
        if OpenClipboard(std::ptr::null_mut()) == 0 {
            return false;
        }
        EmptyClipboard();
        let hmem = GlobalAlloc(GMEM_MOVEABLE, bytes);
        if hmem.is_null() {
            CloseClipboard();
            return false;
        }
        let ptr = GlobalLock(hmem) as *mut u16;
        if ptr.is_null() {
            GlobalFree(hmem);
            CloseClipboard();
            return false;
        }
        std::ptr::copy_nonoverlapping(utf16.as_ptr(), ptr, utf16.len());
        GlobalUnlock(hmem);
        let ok = !SetClipboardData(CF_UNICODETEXT, hmem).is_null();
        if !ok {
            GlobalFree(hmem);
        }
        CloseClipboard();
        ok
    }
}

#[cfg(not(windows))]
pub fn copy_to_clipboard(_text: &str) -> bool {
    false
}

fn pretty_audio_format(codec: &str, profile: &str) -> String {
    if profile.contains("Atmos") {
        return profile.to_string();
    }
    match codec.to_ascii_lowercase().as_str() {
        "ac3" => "Dolby Digital".into(),
        "eac3" => "Dolby Digital Plus".into(),
        "truehd" => "Dolby TrueHD".into(),
        "dts" => "DTS".into(),
        "flac" => "FLAC".into(),
        "aac" => "AAC".into(),
        "opus" => "Opus".into(),
        "mp3" => "MP3".into(),
        other => other.to_ascii_uppercase(),
    }
}

pub fn parse_ffprobe_json(file: &Path, json_bytes: &[u8]) -> Res<Info> {
    let v: Value = serde_json::from_slice(json_bytes).map_err(|_| "unreadable video metadata")?;
    let fmt = &v["format"];
    let text = |x: &Value| x.as_str().unwrap_or("").to_string();
    let parse_u64 = |x: &Value| {
        x.as_u64()
            .or_else(|| x.as_str().and_then(|s| s.trim().parse::<u64>().ok()))
            .unwrap_or(0)
    };

    let seconds: f64 = text(&fmt["duration"])
        .trim()
        .parse()
        .ok()
        .filter(|n: &f64| n.is_finite() && *n > 0.0)
        .ok_or("unknown duration")?;

    let streams = v["streams"].as_array().cloned().unwrap_or_default();
    let video = streams
        .iter()
        .find(|s| s["codec_type"] == "video")
        .ok_or("no video track")?;
    let width = parse_u64(&video["width"]);
    let height = parse_u64(&video["height"]);
    if width == 0 || height == 0 {
        return Err("unknown resolution".into());
    }

    let mut raw_fr = text(&video["avg_frame_rate"]);
    let mut fps = parse_ratio(&raw_fr);
    if fps <= 0.0 {
        let rfr = text(&video["r_frame_rate"]);
        fps = parse_ratio(&rfr);
        if raw_fr.is_empty() || raw_fr == "0/0" {
            raw_fr = rfr;
        }
    }

    let pix_fmt = text(&video["pix_fmt"]);
    let bit_depth = if pix_fmt.contains("12") {
        "12-bit"
    } else if pix_fmt.contains("10") {
        "10-bit"
    } else {
        "8-bit"
    }
    .to_string();

    let color_transfer = text(&video["color_transfer"]);
    let mut dynamic_range = match color_transfer.as_str() {
        "smpte2084" => "HDR10",
        "arib-std-b67" => "HLG",
        _ => "SDR",
    }
    .to_string();
    let mut hdr_max_cll = String::new();
    if let Some(sd_list) = video["side_data_list"].as_array() {
        for sd in sd_list {
            let t = text(&sd["side_data_type"]);
            if t.contains("DOVI") || t.contains("Dolby Vision") {
                dynamic_range = "Dolby Vision".into();
            }
            let mc = parse_u64(&sd["max_content"]);
            let ma = parse_u64(&sd["max_average"]);
            if mc > 0 {
                hdr_max_cll = format!("{mc} / {ma} nits");
            }
        }
    }

    let audio = streams
        .iter()
        .filter(|s| s["codec_type"] == "audio")
        .map(|a| {
            let codec = text(&a["codec_name"]);
            let profile = text(&a["profile"]);
            AudioTrack {
                format: pretty_audio_format(&codec, &profile),
                codec,
                profile,
                channels: parse_u64(&a["channels"]),
                channel_layout: text(&a["channel_layout"]),
                sample_rate_hz: parse_u64(&a["sample_rate"]),
                bitrate_bps: parse_u64(&a["bit_rate"]),
                language: text(&a["tags"]["language"]),
                title: text(&a["tags"]["title"]),
            }
        })
        .collect();

    let subtitles = streams
        .iter()
        .filter(|s| s["codec_type"] == "subtitle")
        .map(|s| SubtitleTrack {
            codec: text(&s["codec_name"]),
            language: text(&s["tags"]["language"]),
            title: text(&s["tags"]["title"]),
            forced: parse_u64(&s["disposition"]["forced"]) == 1,
        })
        .collect();

    let chapters = v["chapters"]
        .as_array()
        .map(|list| {
            list.iter()
                .map(|c| Chapter {
                    start_sec: text(&c["start_time"]).trim().parse().unwrap_or(0.0),
                    title: {
                        let t = text(&c["tags"]["title"]);
                        if t.is_empty() { "Chapter".into() } else { t }
                    },
                })
                .collect()
        })
        .unwrap_or_default();

    Ok(Info {
        path: file.to_path_buf(),
        title: file
            .file_stem()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_else(|| "Video".into()),
        extension: file
            .extension()
            .map(|s| s.to_string_lossy().to_ascii_lowercase())
            .unwrap_or_default(),
        container: text(&fmt["format_name"]),
        container_long: text(&fmt["format_long_name"]),
        seconds,
        size_bytes: parse_u64(&fmt["size"]),
        overall_bitrate_bps: parse_u64(&fmt["bit_rate"]),
        width,
        height,
        sar: text(&video["sample_aspect_ratio"]),
        dar: text(&video["display_aspect_ratio"]),
        raw_frame_rate: raw_fr,
        fps,
        video_codec: text(&video["codec_name"]).to_ascii_uppercase(),
        video_profile: text(&video["profile"]),
        video_level: video["level"].as_i64().unwrap_or(0),
        video_bitrate_bps: parse_u64(&video["bit_rate"]),
        pix_fmt,
        bit_depth,
        dynamic_range,
        color_space: text(&video["color_space"]),
        color_primaries: text(&video["color_primaries"]),
        color_transfer,
        hdr_max_cll,
        audio,
        subtitles,
        chapters,
        tag_title: text(&fmt["tags"]["title"]),
        tag_encoder: text(&fmt["tags"]["encoder"]),
        tag_creation_time: text(&fmt["tags"]["creation_time"]),
        tag_comment: text(&fmt["tags"]["comment"]),
    })
}

pub fn probe(file: &Path) -> Res<Info> {
    let out = tool_cmd("ffprobe")
        .args(["-v", "error", "-of", "json", "-show_format", "-show_streams", "-show_chapters"])
        .arg(file)
        .output()
        .map_err(|e| format!("ffprobe not found ({e})"))?;
    if !out.status.success() {
        let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
        return Err(if err.is_empty() {
            "ffprobe could not read video".into()
        } else {
            err
        });
    }
    parse_ffprobe_json(file, &out.stdout)
}

pub fn clock(s: f64) -> String {
    let total = if s.is_finite() && s > 0.0 { s as u64 } else { 0 };
    format!("{:02}:{:02}:{:02}", total / 3600, (total / 60) % 60, total % 60)
}

pub fn parse_time(t: &str) -> Res<f64> {
    let trimmed = t.trim();
    if trimmed.is_empty() {
        return Err("empty time value".into());
    }
    let parts: Vec<&str> = trimmed.split(':').collect();
    if parts.len() > 3 {
        return Err(format!("bad time \"{trimmed}\""));
    }
    parts.into_iter().try_fold(0.0, |acc, part| {
        let n = part
            .trim()
            .parse::<f64>()
            .ok()
            .filter(|n| n.is_finite() && *n >= 0.0)
            .ok_or_else(|| format!("bad time \"{trimmed}\""))?;
        Ok(acc * 60.0 + n)
    })
}

pub fn parse_ratio(raw: &str) -> f64 {
    let t = raw.trim();
    if t.is_empty() || t == "0/0" {
        return 0.0;
    }
    if let Some((num, den)) = t.split_once('/') {
        let n: f64 = num.trim().parse().unwrap_or(0.0);
        let d: f64 = den.trim().parse().unwrap_or(0.0);
        if n.is_finite() && d.is_finite() && d > 0.0 {
            return n / d;
        }
        return 0.0;
    }
    t.parse::<f64>()
        .ok()
        .filter(|n| n.is_finite() && *n > 0.0)
        .unwrap_or(0.0)
}

pub fn format_fps(fps: f64) -> String {
    if !fps.is_finite() || fps <= 0.0 {
        return "-".into();
    }
    let s = format!("{fps:.2}");
    let trimmed = s.trim_end_matches('0').trim_end_matches('.');
    format!("{trimmed} fps")
}

pub fn format_bytes(bytes: u64) -> String {
    if bytes == 0 {
        return "0 B".into();
    }
    let b = bytes as f64;
    if bytes >= 1_073_741_824 {
        format!("{:.2} GB", b / 1_073_741_824.0)
    } else if bytes >= 1_048_576 {
        format!("{:.2} MB", b / 1_048_576.0)
    } else if bytes >= 1_024 {
        let s = format!("{:.2}", b / 1_024.0);
        format!("{} KB", s.trim_end_matches('0').trim_end_matches('.'))
    } else {
        format!("{bytes} B")
    }
}

pub fn format_bitrate(bps: u64) -> String {
    if bps == 0 {
        return String::new();
    }
    if bps >= 1_000_000 {
        format!("{:.2} Mbps", bps as f64 / 1_000_000.0)
    } else if bps >= 1_000 {
        format!("{} kbps", (bps + 500) / 1_000)
    } else {
        format!("{bps} bps")
    }
}

pub fn format_sample_rate(hz: u64) -> String {
    if hz == 0 {
        return String::new();
    }
    if hz % 1_000 == 0 {
        format!("{} kHz", hz / 1_000)
    } else {
        let s = format!("{:.1}", hz as f64 / 1_000.0);
        format!("{} kHz", s.trim_end_matches('0').trim_end_matches('.'))
    }
}

pub fn format_audio_summary(a: &AudioTrack) -> String {
    let mut out = if a.format.is_empty() { a.codec.clone() } else { a.format.clone() };
    if !a.channel_layout.is_empty() {
        out.push(' ');
        out.push_str(&a.channel_layout);
    } else if a.channels > 0 {
        out.push_str(&format!(" {}ch", a.channels));
    }
    let mut extras = Vec::new();
    if !a.language.is_empty() {
        extras.push(a.language.clone());
    }
    if a.sample_rate_hz > 0 {
        extras.push(format_sample_rate(a.sample_rate_hz));
    }
    if a.bitrate_bps > 0 {
        extras.push(format_bitrate(a.bitrate_bps));
    }
    if !a.title.is_empty() {
        extras.push(a.title.clone());
    }
    if !extras.is_empty() {
        out.push_str(&format!(" ({})", extras.join(", ")));
    }
    out
}

pub fn format_sub_summary(s: &SubtitleTrack) -> String {
    let base = if s.language.is_empty() { "und" } else { &s.language };
    let mut extras = Vec::new();
    if !s.codec.is_empty() {
        extras.push(s.codec.clone());
    }
    if !s.title.is_empty() {
        extras.push(s.title.clone());
    }
    if s.forced {
        extras.push("forced".into());
    }
    if extras.is_empty() {
        base.to_string()
    } else {
        format!("{base} ({})", extras.join(", "))
    }
}

pub fn ellipsize(s: &str, max_chars: usize) -> String {
    if max_chars <= 3 || s.chars().count() <= max_chars {
        return s.to_string();
    }
    let mut out: String = s.chars().take(max_chars - 3).collect();
    out.push_str("...");
    out
}

pub fn wrap_title(s: &str, max_chars: usize, max_lines: usize) -> String {
    if max_chars == 0 || max_lines == 0 {
        return String::new();
    }
    let mut lines: Vec<String> = Vec::new();
    let mut cur = String::new();
    for word in s.split_whitespace() {
        let add_len = if cur.is_empty() { word.chars().count() } else { cur.chars().count() + 1 + word.chars().count() };
        if add_len <= max_chars {
            if !cur.is_empty() {
                cur.push(' ');
            }
            cur.push_str(word);
        } else if lines.len() + 1 < max_lines {
            if cur.is_empty() {
                lines.push(ellipsize(word, max_chars));
            } else {
                lines.push(std::mem::take(&mut cur));
                cur = ellipsize(word, max_chars);
            }
        } else {
            let combined = if cur.is_empty() { word.to_string() } else { format!("{cur} {word}") };
            cur = ellipsize(&combined, max_chars);
            break;
        }
    }
    if !cur.is_empty() {
        lines.push(cur);
    }
    lines.join("\n")
}

pub fn jpeg_quality_to_qv(quality: u64) -> u64 {
    let q = quality.clamp(1, 100);
    (2 + ((100 - q) * 29) / 99).clamp(2, 31)
}
