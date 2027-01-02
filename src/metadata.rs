use serde_json::json;

use crate::media::{
    clock, ellipsize, format_audio_summary, format_bitrate, format_bytes, format_fps,
    format_sample_rate, format_sub_summary, Info,
};

#[derive(Clone, Debug)]
pub struct PlatformSpec {
    pub name: String,
    pub w: u64,
    pub h: u64,
    pub max_sec: u64,
    pub max_mb: u64,
    pub fps_max: u64,
    pub caption_limit: u64,
    pub bold: String,
    pub hashtags: String,
    pub safe_top: u64,
    pub safe_bottom: u64,
    pub safe_side: u64,
    pub variants: Vec<PlatformVariant>,
}

#[derive(Clone, Debug)]
pub struct PlatformVariant {
    pub label: String,
    pub w: u64,
    pub h: u64,
    pub max_sec: u64,
    pub safe_top: u64,
    pub safe_bottom: u64,
}

impl PlatformSpec {
    pub fn active_variant(&self, idx: usize) -> PlatformVariant {
        self.variants
            .get(idx)
            .or_else(|| self.variants.first())
            .cloned()
            .unwrap_or(PlatformVariant {
                label: "Source".into(),
                w: self.w,
                h: self.h,
                max_sec: self.max_sec,
                safe_top: self.safe_top,
                safe_bottom: self.safe_bottom,
            })
    }
}

pub fn build_json(info: &Info) -> String {
    let audio: Vec<_> = info
        .audio
        .iter()
        .map(|a| {
            json!({
                "format": a.format,
                "codec": a.codec,
                "profile": a.profile,
                "channels": a.channels,
                "channel_layout": a.channel_layout,
                "sample_rate": format_sample_rate(a.sample_rate_hz),
                "bitrate": format_bitrate(a.bitrate_bps),
                "language": a.language,
                "title": a.title,
            })
        })
        .collect();
    let subtitles: Vec<_> = info
        .subtitles
        .iter()
        .map(|s| {
            json!({
                "codec": s.codec,
                "language": s.language,
                "title": s.title,
                "forced": s.forced,
            })
        })
        .collect();
    let chapters: Vec<_> = info
        .chapters
        .iter()
        .map(|c| {
            json!({
                "timestamp": clock(c.start_sec),
                "start_seconds": (c.start_sec * 100.0).round() / 100.0,
                "title": c.title,
            })
        })
        .collect();

    let obj = json!({
        "title": info.title,
        "file_name": info.path.file_name().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default(),
        "container": info.container,
        "container_long": info.container_long,
        "duration": clock(info.seconds),
        "duration_seconds": (info.seconds * 100.0).round() / 100.0,
        "size_bytes": info.size_bytes,
        "size_human": format_bytes(info.size_bytes),
        "overall_bitrate": format_bitrate(info.overall_bitrate_bps),
        "resolution": format!("{}x{}", info.width, info.height),
        "width": info.width,
        "height": info.height,
        "sar": info.sar,
        "dar": info.dar,
        "frame_rate_raw": info.raw_frame_rate,
        "frame_rate": format_fps(info.fps),
        "video_format": info.video_codec,
        "video_profile": info.video_profile,
        "video_level": info.video_level,
        "video_bitrate": format_bitrate(info.video_bitrate_bps),
        "pix_fmt": info.pix_fmt,
        "bit_depth": info.bit_depth,
        "dynamic_range": info.dynamic_range,
        "color_space": info.color_space,
        "color_primaries": info.color_primaries,
        "color_transfer": info.color_transfer,
        "hdr_max_cll": info.hdr_max_cll,
        "audio": audio,
        "subtitles": subtitles,
        "chapters": chapters,
        "tags": {
            "title": info.tag_title,
            "encoder": info.tag_encoder,
            "creation_time": info.tag_creation_time,
            "comment": info.tag_comment,
        }
    });
    serde_json::to_string_pretty(&obj).unwrap_or_else(|_| "{}".into())
}

pub fn build_markdown(info: &Info, platform: &PlatformSpec) -> String {
    let b = &platform.bold;
    let display_title = if info.tag_title.is_empty() { &info.title } else { &info.tag_title };
    let mut md = format!("# {b}{display_title}{b}\n\n## Overview\n\n| Field | Value |\n| :--- | :--- |\n");
    md.push_str(&format!("| Duration | `{}` |\n", clock(info.seconds)));
    md.push_str(&format!("| File Size | `{}` |\n", format_bytes(info.size_bytes)));
    if !info.container.is_empty() {
        md.push_str(&format!("| Container | `{}` |\n", info.container));
    }
    if info.overall_bitrate_bps > 0 {
        md.push_str(&format!("| Overall Bitrate | `{}` |\n", format_bitrate(info.overall_bitrate_bps)));
    }
    md.push_str("\n## Video\n\n| Field | Value |\n| :--- | :--- |\n");
    md.push_str(&format!("| Resolution | `{}×{}` |\n", info.width, info.height));
    if !info.dar.is_empty() {
        md.push_str(&format!("| Aspect Ratio (DAR) | `{}` |\n", info.dar));
    }
    md.push_str(&format!("| Frame Rate | `{}` |\n", format_fps(info.fps)));
    let mut codec_line = info.video_codec.clone();
    if !info.video_profile.is_empty() {
        codec_line.push_str(&format!(" ({})", info.video_profile));
    }
    if info.video_level > 0 {
        codec_line.push_str(&format!(" L{}", info.video_level));
    }
    md.push_str(&format!("| Codec | `{codec_line}` |\n"));
    if info.video_bitrate_bps > 0 {
        md.push_str(&format!("| Video Bitrate | `{}` |\n", format_bitrate(info.video_bitrate_bps)));
    }
    md.push_str(&format!("| Dynamic Range | `{}` |\n", info.dynamic_range));
    md.push_str(&format!("| Bit Depth | `{}` |\n", info.bit_depth));
    if !info.pix_fmt.is_empty() {
        md.push_str(&format!("| Pixel Format | `{}` |\n", info.pix_fmt));
    }
    if !info.color_space.is_empty() || !info.color_primaries.is_empty() || !info.color_transfer.is_empty() {
        md.push_str(&format!("| Color | `{} / {} / {}` |\n", info.color_primaries, info.color_transfer, info.color_space));
    }
    if !info.hdr_max_cll.is_empty() {
        md.push_str(&format!("| HDR MaxCLL | `{}` |\n", info.hdr_max_cll));
    }
    if !info.audio.is_empty() {
        md.push_str(&format!("\n## Audio Tracks ({})\n\n", info.audio.len()));
        for (i, a) in info.audio.iter().enumerate() {
            md.push_str(&format!("{}. {}\n", i + 1, format_audio_summary(a)));
        }
    }
    if !info.subtitles.is_empty() {
        md.push_str(&format!("\n## Subtitles ({})\n\n", info.subtitles.len()));
        for s in &info.subtitles {
            md.push_str(&format!("- {}\n", format_sub_summary(s)));
        }
    }
    if !info.chapters.is_empty() {
        md.push_str(&format!("\n## Chapters ({})\n\n", info.chapters.len()));
        for c in &info.chapters {
            md.push_str(&format!("- `{}` {}\n", clock(c.start_sec), c.title));
        }
    }
    if !info.tag_encoder.is_empty() || !info.tag_creation_time.is_empty() || !info.tag_comment.is_empty() {
        md.push_str("\n## Tags\n\n");
        if !info.tag_encoder.is_empty() {
            md.push_str(&format!("- **Encoder:** {}\n", info.tag_encoder));
        }
        if !info.tag_creation_time.is_empty() {
            md.push_str(&format!("- **Created:** {}\n", info.tag_creation_time));
        }
        if !info.tag_comment.is_empty() {
            md.push_str(&format!("- **Comment:** {}\n", info.tag_comment));
        }
    }
    md
}

pub fn build_post_caption(info: &Info, platform: &PlatformSpec) -> (String, bool) {
    let b = &platform.bold;
    let display_title = if info.tag_title.is_empty() { &info.title } else { &info.tag_title };
    let short_mode = platform.caption_limit > 0 && platform.caption_limit <= 280;

    let mut cap = String::new();
    if short_mode {
        cap.push_str(&format!("{display_title}\n"));
        let mut line = format!(
            "{} · {}×{} · {} · {}",
            clock(info.seconds),
            info.width,
            info.height,
            format_fps(info.fps),
            info.dynamic_range
        );
        if let Some(a) = info.audio.first() {
            line.push_str(&format!(" · {}", a.format));
        }
        cap.push_str(&format!("{line} · {}", format_bytes(info.size_bytes)));
        if !platform.hashtags.is_empty() {
            cap.push_str(&format!("\n{}", platform.hashtags));
        }
    } else {
        cap.push_str(&format!("🎬 {b}{display_title}{b}\n"));
        cap.push_str("━━━━━━━━━━━━━━━━━━\n");
        cap.push_str(&format!("⏱ {b}Duration:{b} {}\n", clock(info.seconds)));
        let mut vline = format!("{}×{} · {}", info.width, info.height, format_fps(info.fps));
        if !info.dar.is_empty() {
            vline.push_str(&format!(" ({})", info.dar));
        }
        cap.push_str(&format!("📺 {b}Video:{b} {vline}\n"));
        cap.push_str(&format!(
            "🎞 {b}Codec:{b} {} · {} · {}",
            info.video_codec, info.dynamic_range, info.bit_depth
        ));
        if info.video_bitrate_bps > 0 {
            cap.push_str(&format!(" · {}", format_bitrate(info.video_bitrate_bps)));
        }
        cap.push('\n');
        if let Some(a) = info.audio.first() {
            cap.push_str(&format!("🔊 {b}Audio:{b} {}\n", format_audio_summary(a)));
            if info.audio.len() > 1 {
                cap.push_str(&format!("   +{} more audio track(s)\n", info.audio.len() - 1));
            }
        }
        if !info.subtitles.is_empty() {
            let mut langs = Vec::new();
            for s in &info.subtitles {
                let code = if s.language.is_empty() { "und" } else { &s.language };
                if !langs.contains(&code) {
                    langs.push(code);
                }
            }
            cap.push_str(&format!("💬 {b}Subtitles:{b} {}\n", langs.join(", ")));
        }
        cap.push_str(&format!("💾 {b}Size:{b} {}\n", format_bytes(info.size_bytes)));
        if !info.chapters.is_empty()
            && matches!(platform.name.as_str(), "YouTube" | "Original" | "Facebook")
        {
            cap.push_str(&format!("\n📑 {b}Chapters{b}\n"));
            let max_ch = info.chapters.len().min(12);
            for c in &info.chapters[..max_ch] {
                cap.push_str(&format!("{} {}\n", clock(c.start_sec), c.title));
            }
            if info.chapters.len() > max_ch {
                cap.push_str(&format!("...and {} more chapters\n", info.chapters.len() - max_ch));
            }
        }
        if !platform.hashtags.is_empty() {
            cap.push_str(&format!("\n{}", platform.hashtags));
        }
    }

    let trimmed = cap.trim();
    let limit = platform.caption_limit as usize;
    if limit > 0 && trimmed.chars().count() > limit {
        (ellipsize(trimmed, limit), true)
    } else {
        (trimmed.to_string(), false)
    }
}
