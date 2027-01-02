use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use serde_json::Value;

use crate::filters::*;
use crate::media::*;
use crate::metadata::*;

#[derive(Clone, Debug)]
pub struct JobConfig {
    pub task: String,
    pub platform: String,
    pub variant_index: usize,
    pub template: String,
    pub frame: String,
    pub count: String,
    pub columns: String,
    pub times: String,
    pub jpg: bool,
    pub jpg_quality: u64,
    pub start: String,
    pub end: String,
    pub length: String,
    pub clip: ClipOptions,
    pub export_caption: bool,
    pub export_md: bool,
    pub export_json: bool,
}

#[derive(Clone, Debug)]
pub struct JobOutcome {
    pub out_dir: PathBuf,
    pub summary: String,
    pub caption_preview: String,
    pub caption_truncated: bool,
}

fn load_config_json(name: &str, built_in: &str) -> Res<Value> {
    let p = app_dir().join("config").join(name);
    let text = fs::read_to_string(&p)
        .or_else(|_| fs::read_to_string(Path::new("config").join(name)))
        .unwrap_or_else(|_| built_in.into());
    serde_json::from_str(&text).map_err(|e| format!("{name}: {e}"))
}

pub fn load_platforms() -> Res<Vec<PlatformSpec>> {
    let v = load_config_json("platforms.json", include_str!("../config/platforms.json"))?;
    let obj = v.as_object().ok_or("platforms.json must be an object")?;
    let mut out = Vec::new();
    for (name, p) in obj {
        let w = p["w"].as_u64().unwrap_or(0);
        let h = p["h"].as_u64().unwrap_or(0);
        let max_sec = p["max"].as_u64().unwrap_or(0);
        let safe_top = p["safe_top"].as_u64().unwrap_or(24);
        let safe_bottom = p["safe_bottom"].as_u64().unwrap_or(24);
        let mut variants = Vec::new();
        if let Some(arr) = p["variants"].as_array() {
            for vr in arr {
                variants.push(PlatformVariant {
                    label: vr["label"].as_str().unwrap_or("Default").into(),
                    w: vr["w"].as_u64().unwrap_or(w),
                    h: vr["h"].as_u64().unwrap_or(h),
                    max_sec: vr["max"].as_u64().unwrap_or(max_sec),
                    safe_top: vr["safe_top"].as_u64().unwrap_or(safe_top),
                    safe_bottom: vr["safe_bottom"].as_u64().unwrap_or(safe_bottom),
                });
            }
        }
        if variants.is_empty() {
            variants.push(PlatformVariant {
                label: if w == 0 || h == 0 { "Source".into() } else { format!("{w}×{h}") },
                w,
                h,
                max_sec,
                safe_top,
                safe_bottom,
            });
        }
        out.push(PlatformSpec {
            name: name.clone(),
            w,
            h,
            max_sec,
            max_mb: p["max_mb"].as_u64().unwrap_or(0),
            fps_max: p["fps_max"].as_u64().unwrap_or(0),
            caption_limit: p["caption_limit"].as_u64().unwrap_or(0),
            bold: p["bold"].as_str().unwrap_or("").into(),
            hashtags: p["hashtags"].as_str().unwrap_or("").into(),
            safe_top,
            safe_bottom,
            safe_side: p["safe_side"].as_u64().unwrap_or(24),
            variants,
        });
    }
    // Keep predictable display order matching UI icons.
    let order = ["Original", "Telegram", "WhatsApp", "Instagram", "Facebook", "X", "YouTube"];
    out.sort_by_key(|p| order.iter().position(|n| *n == p.name).unwrap_or(99));
    Ok(out)
}

pub fn load_templates() -> Res<Vec<TemplateSpec>> {
    let v = load_config_json("templates.json", include_str!("../config/templates.json"))?;
    let obj = v.as_object().ok_or("templates.json must be an object")?;
    let mut out = Vec::new();
    for (name, t) in obj {
        let bg = t["bg"].as_str().unwrap_or("0xFFFFFF").to_string();
        let text = t["text"].as_str().unwrap_or("0x1E293B").to_string();
        let muted = t["muted"].as_str().unwrap_or(&text).to_string();
        let accent = t["accent"].as_str().unwrap_or(&text).to_string();
        let panel = t["panel"].as_str().unwrap_or(&bg).to_string();
        let border = t["border"].as_str().unwrap_or(&muted).to_string();
        out.push(TemplateSpec {
            name: name.clone(),
            style: t["style"].as_str().unwrap_or(&name.to_ascii_lowercase()).to_string(),
            footer: t["footer"].as_str().unwrap_or("FRAMECRAFT").to_string(),
            badge_bg: t["badge_bg"].as_str().unwrap_or("0x0B0F14").to_string(),
            badge_text: t["badge_text"].as_str().unwrap_or("0xFFFFFF").to_string(),
            bg,
            text,
            muted,
            accent,
            panel,
            border,
        });
    }
    let order = ["Classic", "Warm", "Dark", "Cinematic", "Noir"];
    out.sort_by_key(|t| order.iter().position(|n| *n == t.name).unwrap_or(99));
    Ok(out)
}

fn find_assets_ready_dir() -> PathBuf {
    let beside = app_dir().join("assets").join("ready");
    if beside.join("frames.json").exists() {
        beside
    } else {
        PathBuf::from("assets").join("ready")
    }
}

pub fn load_frame_rect(frame_name: &str) -> Res<(FrameRect, PathBuf)> {
    let dir = find_assets_ready_dir();
    let text = fs::read_to_string(dir.join("frames.json")).map_err(|_| "frames.json is missing")?;
    let rects: Value = serde_json::from_str(&text).map_err(|e| format!("frames.json: {e}"))?;
    let key = if frame_name.starts_with("frame_") {
        frame_name.to_string()
    } else {
        format!("frame_{frame_name}")
    };
    let arr = rects[&key]
        .as_array()
        .filter(|a| a.len() == 4)
        .ok_or_else(|| format!("{key} is not prepared"))?;
    let rect = FrameRect {
        x: arr[0].as_u64().unwrap_or(0),
        y: arr[1].as_u64().unwrap_or(0),
        w: arr[2].as_u64().unwrap_or(0),
        h: arr[3].as_u64().unwrap_or(0),
    };
    let png = dir.join(format!("{key}.png"));
    if !png.exists() {
        return Err(format!("{key}.png is missing from assets/ready/"));
    }
    Ok((rect, png))
}

pub fn make_output_dir(file: &Path) -> PathBuf {
    let stem = file
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| "video".into());
    let ext = file
        .extension()
        .map(|s| s.to_string_lossy().to_ascii_lowercase())
        .unwrap_or_default();
    let folder = if ext.is_empty() {
        format!("{stem}_framecraft")
    } else {
        format!("{stem}_{ext}_framecraft")
    };
    file.with_file_name(folder)
}

fn spread_moments(total: f64, n: usize, seed: u128) -> Vec<f64> {
    (0..n)
        .map(|i| {
            let jitter = ((seed / 1000 + i as u128 * 7919) % 100) as f64 / 100.0 - 0.5;
            total * (0.05 + 0.9 * (i as f64 + 0.5 + jitter * 0.6) / n as f64)
        })
        .collect()
}

fn bounded_usize(s: &str, max: usize) -> Res<usize> {
    s.trim()
        .parse()
        .ok()
        .filter(|n| (1..=max).contains(n))
        .ok_or_else(|| format!("enter a number from 1 to {max}"))
}

/// Resolves start & duration. Fixes legacy bug where blank `length` errored even when start+end were set!
pub fn resolve_clip_range(
    total: f64,
    start_raw: &str,
    end_raw: &str,
    len_raw: &str,
    is_gif: bool,
    platform_max_sec: u64,
    seed: u128,
) -> Res<(f64, f64)> {
    let start = if start_raw.trim().is_empty() { None } else { Some(parse_time(start_raw)?) };
    let end = if is_gif || end_raw.trim().is_empty() { None } else { Some(parse_time(end_raw)?) };
    let (from, mut len) = match (start, end) {
        (Some(a), Some(b)) => (a, b - a),
        (Some(a), None) => (a, parse_time(len_raw)?),
        (None, Some(b)) => {
            let req = parse_time(len_raw)?;
            let a = (b - req).max(0.0);
            (a, b - a)
        }
        (None, None) => {
            let req = parse_time(len_raw)?;
            let room = (total - req).max(0.0);
            let a = room * ((seed / 1000) % 100) as f64 / 100.0;
            (a, req)
        }
    };
    if len <= 0.0 || from >= total {
        return Err("check the start, end, and length values".into());
    }
    if from + len > total {
        len = total - from;
    }
    if platform_max_sec > 0 {
        len = len.min(platform_max_sec as f64);
    }
    if is_gif {
        len = len.min(20.0);
    }
    Ok((from, len))
}

struct TempDirGuard(PathBuf);
impl Drop for TempDirGuard {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

pub fn run_single(
    raw_file: &Path,
    cfg: &JobConfig,
    platforms: &[PlatformSpec],
    templates: &[TemplateSpec],
    cancel: &AtomicBool,
) -> Res<JobOutcome> {
    if cancel.load(Ordering::Relaxed) {
        return Err("Cancelled".into());
    }
    let clean = clean_path_str(&raw_file.to_string_lossy());
    let file = PathBuf::from(&clean);
    if !file.exists() {
        return Err(format!("video file not found: {}", file.display()));
    }
    let info = probe(&file)?;
    let platform = platforms
        .iter()
        .find(|p| p.name == cfg.platform)
        .or_else(|| platforms.first())
        .ok_or("no platform presets loaded")?;
    let variant = platform.active_variant(cfg.variant_index);

    let seed = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(|e| e.to_string())?
        .as_nanos();
    let stamp = seed / 1_000_000;
    let out_dir = make_output_dir(&file);
    fs::create_dir_all(&out_dir).map_err(|e| e.to_string())?;

    if cfg.task == "Metadata" {
        if !cfg.export_caption && !cfg.export_md && !cfg.export_json {
            return Err("select at least one metadata export format".into());
        }
        let mut saved = Vec::new();
        let (caption, truncated) = build_post_caption(&info, platform);
        if cfg.export_caption {
            let p = out_dir.join(format!("{}_{stamp}_caption.txt", platform.name));
            fs::write(&p, &caption).map_err(|e| e.to_string())?;
            saved.push(".txt");
        }
        if cfg.export_md {
            let p = out_dir.join(format!("{}_{stamp}.md", platform.name));
            fs::write(&p, build_markdown(&info, platform)).map_err(|e| e.to_string())?;
            saved.push(".md");
        }
        if cfg.export_json {
            let p = out_dir.join(format!("{}_{stamp}.json", platform.name));
            fs::write(&p, build_json(&info)).map_err(|e| e.to_string())?;
            saved.push(".json");
        }
        let note = if truncated { " (trimmed to platform limit)" } else { "" };
        return Ok(JobOutcome {
            out_dir,
            summary: format!("Saved {}{note}", saved.join(", ")),
            caption_preview: caption,
            caption_truncated: truncated,
        });
    }

    let tmp_path = std::env::temp_dir().join(format!("framecraft-{seed}"));
    fs::create_dir_all(&tmp_path).map_err(|e| e.to_string())?;
    let _guard = TempDirGuard(tmp_path.clone());
    let tmp = tmp_path.as_path();

    let wm_text = cfg.clip.watermark.text.trim();
    let needs_font = cfg.task == "Grid sheet" || !wm_text.is_empty();
    if needs_font {
        let font_src = find_font()?;
        fs::copy(&font_src, tmp.join("font.ttf"))
            .map_err(|e| format!("could not copy Windows font {}: {e}", font_src.display()))?;
    }

    let wm_file = if wm_text.is_empty() {
        String::new()
    } else {
        fs::write(tmp.join("mark.txt"), wm_text).map_err(|e| e.to_string())?;
        "mark.txt".into()
    };

    let logo_clean = clean_path_str(&cfg.clip.watermark.logo_path);
    if !logo_clean.is_empty() && !Path::new(&logo_clean).exists() {
        return Err(format!("watermark logo not found: {logo_clean}"));
    }

    let input_str = file.to_string_lossy().into_owned();

    match cfg.task.as_str() {
        "Screenshots" => {
            let times = if cfg.times.trim().is_empty() {
                spread_moments(info.seconds, bounded_usize(&cfg.count, 200)?, seed)
            } else {
                cfg.times.split(',').map(parse_time).collect::<Res<Vec<_>>>()?
            };
            if times.is_empty() {
                return Err("no screenshot times specified".into());
            }
            if let Some(bad) = times.iter().find(|t| **t >= info.seconds) {
                return Err(format!("timestamp {} is past the end", clock(*bad)));
            }
            let ext = if cfg.jpg { "jpg" } else { "png" };
            for (i, t) in times.iter().enumerate() {
                let out_file = out_dir.join(format!("{}_{stamp}_{i:03}.{ext}", platform.name));
                let args = build_screenshot_args(
                    &input_str,
                    *t,
                    &out_file.to_string_lossy(),
                    variant.w,
                    variant.h,
                    cfg.clip.fit_mode,
                    cfg.jpg,
                    cfg.jpg_quality,
                    &wm_file,
                    &cfg.clip.watermark,
                    platform,
                    &variant,
                    &logo_clean,
                );
                ffmpeg_cancelable(tmp, &args, cancel)?;
            }
            Ok(JobOutcome {
                out_dir,
                summary: format!("Saved {} screenshot(s)", times.len()),
                caption_preview: String::new(),
                caption_truncated: false,
            })
        }
        "Grid sheet" => {
            let n = bounded_usize(&cfg.count, 100)?;
            let cols = bounded_usize(&cfg.columns, 10)?.min(n);
            let rows = n.div_ceil(cols);
            let cw = ((1280u64.saturating_sub(10 * (cols as u64 + 1))) / cols as u64 / 2 * 2).max(64);
            let ch = ((cw * info.height) / info.width / 2 * 2).max(64);
            let tpl = templates
                .iter()
                .find(|t| t.name == cfg.template)
                .or_else(|| templates.first())
                .ok_or("no templates loaded")?;

            for (i, t) in spread_moments(info.seconds, n, seed).iter().enumerate() {
                let ts_name = format!("t{i}.txt");
                fs::write(tmp.join(&ts_name), clock(*t)).map_err(|e| e.to_string())?;
                let vf = grid_tile_filter(cw, ch, &ts_name, tpl);
                let args = vec![
                    "-ss".into(),
                    format!("{t:.3}"),
                    "-i".into(),
                    input_str.clone(),
                    "-frames:v".into(),
                    "1".into(),
                    "-update".into(),
                    "1".into(),
                    "-vf".into(),
                    vf,
                    format!("f{i:03}.png"),
                ];
                ffmpeg_cancelable(tmp, &args, cancel)?;
            }

            let wrapped_title = wrap_title(&info.title, 54, 2);
            let audio_txt = if info.audio.is_empty() {
                "none".into()
            } else if info.audio.len() == 1 {
                format_audio_summary(&info.audio[0])
            } else {
                format!("{} (+{})", format_audio_summary(&info.audio[0]), info.audio.len() - 1)
            };
            let specs = format!(
                "Duration {}   |   {}x{}   |   {}   |   {}\n{} {} {}   |   Audio: {audio_txt}",
                clock(info.seconds),
                info.width,
                info.height,
                format_fps(info.fps),
                format_bytes(info.size_bytes),
                info.video_codec,
                info.dynamic_range,
                info.bit_depth,
            );
            fs::write(tmp.join("title.txt"), wrapped_title).map_err(|e| e.to_string())?;
            fs::write(tmp.join("specs.txt"), specs).map_err(|e| e.to_string())?;
            fs::write(tmp.join("foot.txt"), &tpl.footer).map_err(|e| e.to_string())?;

            let badge = if tpl.style == "cinematic" {
                "CINEMATIC".to_string()
            } else if cfg.clip.watermark.platform_badge && platform.name != "Original" {
                platform.name.to_ascii_uppercase()
            } else {
                String::new()
            };
            let has_badge = !badge.is_empty();
            if has_badge {
                fs::write(tmp.join("badge.txt"), badge).map_err(|e| e.to_string())?;
            }

            let compose = grid_sheet_compose_filter(
                cols as u64,
                rows as u64,
                ch,
                tpl,
                variant.w,
                variant.h,
                cfg.clip.fit_mode,
                has_badge,
            );
            let out_file = out_dir.join(format!("{}_{stamp}_{}.png", platform.name, tpl.name));
            let sheet_args = vec![
                "-framerate".into(),
                "1".into(),
                "-i".into(),
                "f%03d.png".into(),
                "-vf".into(),
                compose,
                "-frames:v".into(),
                "1".into(),
                "-update".into(),
                "1".into(),
                out_file.to_string_lossy().into_owned(),
            ];
            ffmpeg_cancelable(tmp, &sheet_args, cancel)?;
            let (caption, truncated) = build_post_caption(&info, platform);
            Ok(JobOutcome {
                out_dir,
                summary: format!("Saved {} {cols}x{rows} sheet", tpl.name),
                caption_preview: caption,
                caption_truncated: truncated,
            })
        }
        "Sample video" | "GIF" => {
            let is_gif = cfg.task == "GIF";
            let (from, len) = resolve_clip_range(
                info.seconds,
                &cfg.start,
                &cfg.end,
                &cfg.length,
                is_gif,
                variant.max_sec,
                seed,
            )?;
            let (frame_rect, frame_png) = if cfg.frame != "No frame" {
                let (r, p) = load_frame_rect(&cfg.frame)?;
                (Some(r), p.to_string_lossy().into_owned())
            } else {
                (None, String::new())
            };
            let is_copy = !is_gif
                && frame_rect.is_none()
                && wm_file.is_empty()
                && logo_clean.is_empty()
                && platform.name == "Original"
                && cfg.clip.speed == SpeedPreset::Normal
                && !cfg.clip.mute
                && !cfg.clip.fades
                && !(cfg.clip.hdr_to_sdr && info.dynamic_range != "SDR")
                && !cfg.clip.stereo_downmix
                && !cfg.clip.loudnorm
                && cfg.clip.target_mb.trim().is_empty();
            let ext = if is_gif {
                "gif"
            } else if is_copy && !info.extension.is_empty() {
                &info.extension
            } else if is_copy {
                "mkv"
            } else {
                "mp4"
            };
            let out_file = out_dir.join(format!("{}_{stamp}.{ext}", platform.name));
            let args = build_clip_args(
                &input_str,
                &out_file.to_string_lossy(),
                from,
                len,
                is_gif,
                &info,
                &cfg.clip,
                platform,
                &variant,
                frame_rect,
                &frame_png,
                &wm_file,
                &logo_clean,
            );
            ffmpeg_cancelable(tmp, &args, cancel)?;
            let kind = if is_gif {
                "GIF"
            } else if is_copy {
                "sample (stream copy)"
            } else {
                "sample video"
            };
            Ok(JobOutcome {
                out_dir,
                summary: format!("Saved {kind} ({len:.1}s)"),
                caption_preview: String::new(),
                caption_truncated: false,
            })
        }
        other => Err(format!("unknown task: {other}")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clean_path_strips_bom_and_quotes() {
        assert_eq!(clean_path_str("\u{FEFF}C:\\Videos\\my clip.mp4\r\n"), "C:\\Videos\\my clip.mp4");
        assert_eq!(clean_path_str("  \"C:\\Videos\\test.mkv\"  "), "C:\\Videos\\test.mkv");
    }

    #[test]
    fn clip_range_ignores_blank_length_with_start_and_end() {
        let (from, len) = resolve_clip_range(120.0, "00:10", "00:40", "", false, 0, 42).unwrap();
        assert_eq!((from, len), (10.0, 30.0));
        let (_, gif_len) = resolve_clip_range(120.0, "00:05", "", "45", true, 90, 42).unwrap();
        assert_eq!(gif_len, 20.0);
    }

    #[test]
    fn formats_are_human_readable() {
        assert_eq!(format_fps(parse_ratio("30000/1001")), "29.97 fps");
        assert_eq!(format_fps(parse_ratio("24/1")), "24 fps");
        assert_eq!(format_bytes(524_288), "512 KB");
        assert_eq!(format_bytes(1_572_864), "1.50 MB");
        assert_eq!(format_bitrate(640_000), "640 kbps");
        assert_eq!(jpeg_quality_to_qv(100), 2);
        assert_eq!(jpeg_quality_to_qv(1), 31);
    }

    #[test]
    fn cinematic_sheet_is_distinct_from_dark() {
        let tpls = load_templates().unwrap();
        let dark = tpls.iter().find(|t| t.name == "Dark").unwrap();
        let cine = tpls.iter().find(|t| t.name == "Cinematic").unwrap();
        assert!(!grid_tile_filter(320, 180, "t0.txt", dark).contains("vignette"));
        assert!(grid_tile_filter(320, 180, "t0.txt", cine).contains("vignette"));
        let dark_s = grid_sheet_compose_filter(3, 4, 180, dark, 0, 0, FitMode::Pad, false);
        let cine_s = grid_sheet_compose_filter(3, 4, 180, cine, 0, 0, FitMode::Pad, true);
        assert!(!dark_s.contains("badge.txt"));
        assert!(cine_s.contains("badge.txt"));
        assert!(cine_s.contains("drawbox=x=10:y="));
    }

    #[test]
    fn gif_scales_before_watermark_and_preserves_tv_workaround() {
        let ps = load_platforms().unwrap();
        let ig = ps.iter().find(|p| p.name == "Instagram").unwrap();
        let reel = ig.active_variant(1);
        let info = Info { width: 1920, height: 1080, fps: 30.0, dynamic_range: "SDR".into(), ..Default::default() };
        let opts = ClipOptions {
            fit_mode: FitMode::BlurFill,
            speed: SpeedPreset::Normal,
            mute: false,
            fades: false,
            hdr_to_sdr: false,
            stereo_downmix: false,
            loudnorm: false,
            faststart: true,
            target_mb: String::new(),
            gif_width: 480,
            gif_fps: 12,
            gif_dither: GifDither::Bayer,
            gif_loops: 0,
            gif_boomerang: true,
            watermark: WatermarkOptions {
                text: "@demo".into(),
                logo_path: String::new(),
                pos: WatermarkPos::BottomRight,
                opacity_pct: 95,
                size_pct: 100,
                use_safe_zone: true,
                platform_badge: false,
            },
        };
        let args = build_clip_args(
            "demo.mp4",
            "out.gif",
            5.0,
            8.0,
            true,
            &info,
            &opts,
            ig,
            &reel,
            Some(FrameRect { x: 346, y: 178, w: 476, h: 368 }),
            "frame_tv.png",
            "mark.txt",
            "",
        );
        let joined = args.join(" ");
        assert!(joined.find("drawtext=").unwrap() > joined.find("scale=480:-2:flags=lanczos").unwrap());
        assert!(joined.contains("pad=1280:722:346:178:0xF7F1E5"));
        assert!(joined.contains("crop=1280:720:0:0"));
        assert!(joined.contains("scale=320:-2,gblur=sigma=12"));
        assert!(joined.contains("palettegen=stats_mode=diff"));
    }

    #[test]
    fn metadata_and_caption_cover_all_fields() {
        let raw = br#"{
          "format":{"format_name":"matroska,webm","duration":"125.5","size":"524288","bit_rate":"33420","tags":{"title":"Short Film","encoder":"Lavf61"}},
          "streams":[
            {"codec_type":"video","codec_name":"hevc","profile":"Main 10","level":120,"width":1920,"height":1080,"display_aspect_ratio":"16:9","avg_frame_rate":"30000/1001","pix_fmt":"yuv420p10le","color_transfer":"smpte2084"},
            {"codec_type":"audio","codec_name":"eac3","channels":6,"channel_layout":"5.1(side)","sample_rate":"48000","bit_rate":"640000","tags":{"language":"eng"}},
            {"codec_type":"subtitle","codec_name":"subrip","tags":{"language":"eng","title":"English"},"disposition":{"forced":1}}
          ],
          "chapters":[{"start_time":"0.0","tags":{"title":"Opening"}},{"start_time":"62.0","tags":{"title":"Climax"}}]
        }"#;
        let info = parse_ffprobe_json(Path::new("C:\\Videos\\film.mkv"), raw).unwrap();
        assert_eq!(info.dynamic_range, "HDR10");
        assert_eq!(info.bit_depth, "10-bit");
        let ps = load_platforms().unwrap();
        let yt = ps.iter().find(|p| p.name == "YouTube").unwrap();
        let x = ps.iter().find(|p| p.name == "X").unwrap();
        let (yt_cap, trunc) = build_post_caption(&info, yt);
        assert!(!trunc && yt_cap.contains("*Short Film*") && yt_cap.contains("00:01:02 Climax"));
        let (x_cap, _) = build_post_caption(&info, x);
        assert!(x_cap.chars().count() <= 280);
        assert!(build_json(&info).contains("\"size_human\": \"512 KB\""));
        assert!(build_markdown(&info, yt).contains("29.97 fps"));
    }

    #[test]
    fn output_dirs_do_not_collide_on_extension() {
        assert_ne!(
            make_output_dir(Path::new("C:\\Videos\\clip.mp4")),
            make_output_dir(Path::new("C:\\Videos\\clip.mkv"))
        );
    }
}
