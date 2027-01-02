use crate::media::{jpeg_quality_to_qv, Info};
use crate::metadata::{PlatformSpec, PlatformVariant};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FitMode {
    BlurFill,
    SmartCrop,
    Pad,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WatermarkPos {
    TopLeft,
    TopRight,
    BottomLeft,
    BottomRight,
    Center,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GifDither {
    Bayer,
    FloydSteinberg,
    None,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SpeedPreset {
    Half,
    Normal,
    Fast125,
    Fast150,
    Double,
}

impl SpeedPreset {
    pub fn factor(self) -> f64 {
        match self {
            SpeedPreset::Half => 0.5,
            SpeedPreset::Normal => 1.0,
            SpeedPreset::Fast125 => 1.25,
            SpeedPreset::Fast150 => 1.5,
            SpeedPreset::Double => 2.0,
        }
    }
}

impl GifDither {
    pub fn ffmpeg_arg(self) -> &'static str {
        match self {
            GifDither::Bayer => "bayer:bayer_scale=3",
            GifDither::FloydSteinberg => "floyd_steinberg",
            GifDither::None => "none",
        }
    }
}

#[derive(Clone, Debug)]
pub struct TemplateSpec {
    pub name: String,
    pub bg: String,
    pub text: String,
    pub muted: String,
    pub accent: String,
    pub panel: String,
    pub border: String,
    pub badge_bg: String,
    pub badge_text: String,
    pub style: String,
    pub footer: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FrameRect {
    pub x: u64,
    pub y: u64,
    pub w: u64,
    pub h: u64,
}

#[derive(Clone, Debug)]
pub struct WatermarkOptions {
    pub text: String,
    pub logo_path: String,
    pub pos: WatermarkPos,
    pub opacity_pct: u64,
    pub size_pct: u64,
    pub use_safe_zone: bool,
    pub platform_badge: bool,
}

#[derive(Clone, Debug)]
pub struct ClipOptions {
    pub fit_mode: FitMode,
    pub speed: SpeedPreset,
    pub mute: bool,
    pub fades: bool,
    pub hdr_to_sdr: bool,
    pub stereo_downmix: bool,
    pub loudnorm: bool,
    pub faststart: bool,
    pub target_mb: String,
    pub gif_width: u64,
    pub gif_fps: u64,
    pub gif_dither: GifDither,
    pub gif_loops: u64,
    pub gif_boomerang: bool,
    pub watermark: WatermarkOptions,
}

/// Aspect-preserving orientation-aware fitting filter. Never stretches.
/// `BlurFill` blurs at 320px width first, making vertical Reel/Short encodes 15-30x faster!
pub fn fit_filter(target_w: u64, target_h: u64, mode: FitMode, pad_color: &str) -> String {
    if target_w == 0 || target_h == 0 {
        return "scale=trunc(iw/2)*2:trunc(ih/2)*2,setsar=1".into();
    }
    let w = (target_w / 2) * 2;
    let h = (target_h / 2) * 2;
    match mode {
        FitMode::SmartCrop => {
            format!("scale={w}:{h}:force_original_aspect_ratio=increase,crop={w}:{h},setsar=1")
        }
        FitMode::Pad => {
            format!("scale={w}:{h}:force_original_aspect_ratio=decrease,pad={w}:{h}:(ow-iw)/2:(oh-ih)/2:{pad_color},setsar=1")
        }
        FitMode::BlurFill => {
            format!(
                "split[bg_src][fg_src];[bg_src]scale=320:-2,gblur=sigma=12,scale={w}:{h}:force_original_aspect_ratio=increase,crop={w}:{h},eq=brightness=-0.06[bg_blur];[fg_src]scale={w}:{h}:force_original_aspect_ratio=decrease[fg_fit];[bg_blur][fg_fit]overlay=(W-w)/2:(H-h)/2,setsar=1"
            )
        }
    }
}

pub fn watermark_coords(
    pos: WatermarkPos,
    mx: u64,
    mt: u64,
    mb: u64,
    is_overlay: bool,
) -> (String, String) {
    let (tw, th, cw, ch) = if is_overlay {
        ("w", "h", "W", "H")
    } else {
        ("tw", "th", "w", "h")
    };
    match pos {
        WatermarkPos::TopLeft => (format!("{mx}"), format!("{mt}")),
        WatermarkPos::TopRight => (format!("{cw}-{tw}-{mx}"), format!("{mt}")),
        WatermarkPos::BottomLeft => (format!("{mx}"), format!("{ch}-{th}-{mb}")),
        WatermarkPos::BottomRight => (format!("{cw}-{tw}-{mx}"), format!("{ch}-{th}-{mb}")),
        WatermarkPos::Center => (format!("({cw}-{tw})/2"), format!("({ch}-{th})/2")),
    }
}

pub fn scaled_safe_margins(
    out_w: u64,
    out_h: u64,
    platform: &PlatformSpec,
    variant: &PlatformVariant,
    use_safe: bool,
) -> (u64, u64, u64) {
    let ref_w = out_w.max(1);
    let ref_h = out_h.max(1);
    if !use_safe {
        let m = if ref_w < 600 { 12 } else { 20 };
        return (m, m, m);
    }
    let min_m = if ref_w < 600 { 8 } else { 16 };
    let mx = ((platform.safe_side * ref_w) / 1080).max(min_m);
    let mt = ((variant.safe_top * ref_h) / 1920).max(min_m);
    let mb = ((variant.safe_bottom * ref_h) / 1920).max(min_m);
    (mx, mt, mb)
}

pub fn opacity_alpha_str(pct: u64) -> String {
    let c = pct.min(100);
    format!("{:.2}", c as f64 / 100.0)
}

pub fn text_watermark_filter(
    text_file: &str,
    out_w: u64,
    out_h: u64,
    opts: &WatermarkOptions,
    platform: &PlatformSpec,
    variant: &PlatformVariant,
    high_contrast_gif: bool,
) -> String {
    let base_w = if out_w > 0 { out_w } else { 1280 };
    let base_h = if out_h > 0 { out_h } else { 720 };
    let font_size = ((base_w * 24 * opts.size_pct) / (1280 * 100)).clamp(13, 96);
    let border_w = if high_contrast_gif || font_size >= 28 { 3 } else { 2 };
    let eff_op = if high_contrast_gif { opts.opacity_pct.max(92) } else { opts.opacity_pct };
    let alpha = opacity_alpha_str(eff_op);
    let (mx, mt, mb) = scaled_safe_margins(base_w, base_h, platform, variant, opts.use_safe_zone);
    let (x_expr, y_expr) = watermark_coords(opts.pos, mx, mt, mb, false);
    let box_alpha = if high_contrast_gif { "0.62" } else { "0.44" };
    let box_pad = if font_size < 18 { 4 } else { 7 };
    format!(
        "drawtext=fontfile=font.ttf:textfile={text_file}:expansion=none:fontcolor=white@{alpha}:fontsize={font_size}:borderw={border_w}:bordercolor=black@{alpha}:box=1:boxcolor=black@{box_alpha}:boxborderw={box_pad}:x={x_expr}:y={y_expr}"
    )
}

pub fn drawtext_filter(text_file: &str, color: &str, size: u64, extra: &str) -> String {
    format!("drawtext=fontfile=font.ttf:textfile={text_file}:expansion=none:fontcolor={color}:fontsize={size}:{extra}")
}

pub fn hdr_tonemap_filter() -> &'static str {
    "zscale=t=linear:npl=100,format=gbrpf32le,zscale=p=bt709,tonemap=tonemap=hable:desat=0,zscale=t=bt709:m=bt709:r=tv,format=yuv420p"
}

pub fn grid_tile_filter(cw: u64, ch: u64, ts_file: &str, tpl: &TemplateSpec) -> String {
    let w = (cw / 2 * 2).max(2);
    let h = (ch / 2 * 2).max(2);
    let grade = match tpl.style.as_str() {
        "cinematic" => ",eq=contrast=1.06:saturation=1.06,vignette=angle=PI/5",
        "noir" => ",colorchannelmixer=.3:.4:.3:0:.3:.4:.3:0:.3:.4:.3,eq=contrast=1.15,vignette=angle=PI/5",
        _ => "",
    };
    let border = format!(",drawbox=x=0:y=0:w=iw:h=ih:color={}@0.85:t=2", tpl.border);
    let ts_size = if w < 240 { 12 } else { 15 };
    let label = drawtext_filter(
        ts_file,
        &tpl.badge_text,
        ts_size,
        &format!("box=1:boxcolor={}@0.80:boxborderw=4:x=w-tw-8:y=h-th-8", tpl.badge_bg),
    );
    format!("scale={w}:{h}:force_original_aspect_ratio=increase,crop={w}:{h},setsar=1{grade}{border},{label}")
}

pub fn grid_sheet_compose_filter(
    cols: u64,
    rows: u64,
    cell_h: u64,
    tpl: &TemplateSpec,
    target_w: u64,
    target_h: u64,
    fit_mode: FitMode,
    has_badge: bool,
) -> String {
    let is_cine = tpl.style == "cinematic";
    let is_noir = tpl.style == "noir";
    let head_h: u64 = if is_cine || is_noir { 142 } else { 126 };
    let foot_h: u64 = if is_cine || is_noir { 44 } else { 32 };
    let pad_lr: u64 = if is_cine { 34 } else { 14 };
    let extra_w = pad_lr * 2;
    let extra_h = head_h + foot_h;
    let sheet_h = rows * cell_h + (rows + 1) * 10 + extra_h;

    let mut f = format!(
        "tile={cols}x{rows}:padding=10:margin=10:color={bg},pad=iw+{extra_w}:ih+{extra_h}:{pad_lr}:{head_h}:{bg}",
        bg = tpl.bg
    );
    f.push_str(&format!(",drawbox=x=0:y=0:w=iw:h={head_h}:color={}@1.0:t=fill", tpl.panel));
    f.push_str(&format!(",drawbox=x=0:y=0:w=8:h={head_h}:color={}@1.0:t=fill", tpl.accent));
    f.push_str(&format!(",drawbox=x=0:y={}:w=iw:h=3:color={}@1.0:t=fill", head_h - 3, tpl.accent));

    if is_cine {
        let body_end = sheet_h.saturating_sub(foot_h + 12);
        let mut sy = head_h + 16;
        while sy + 24 <= body_end {
            f.push_str(&format!(",drawbox=x=10:y={sy}:w=14:h=24:color={}@0.95:t=fill", tpl.border));
            f.push_str(&format!(",drawbox=x=iw-24:y={sy}:w=14:h=24:color={}@0.95:t=fill", tpl.border));
            sy += 56;
        }
        f.push_str(&format!(",drawbox=x=iw-156:y=22:w=132:h=30:color={}@1.0:t=fill", tpl.accent));
        f.push_str(&format!(",{}", drawtext_filter("badge.txt", "0x0B0F14", 13, "x=w-156+(132-tw)/2:y=29")));
    } else if has_badge {
        f.push_str(&format!(",drawbox=x=iw-148:y=22:w=124:h=28:color={}@1.0:t=fill", tpl.accent));
        f.push_str(&format!(",{}", drawtext_filter("badge.txt", "0xFFFFFF", 13, "x=w-148+(124-tw)/2:y=28")));
    }

    f.push_str(&format!(",{}", drawtext_filter("title.txt", &tpl.text, 24, "x=24:y=18:line_spacing=6")));
    f.push_str(&format!(",{}", drawtext_filter("specs.txt", &tpl.muted, 15, &format!("x=24:y={}:line_spacing=6", head_h - 52))));
    f.push_str(&format!(",drawbox=x=0:y=ih-{foot_h}:w=iw:h=1:color={}@0.7:t=fill", tpl.border));
    f.push_str(&format!(",{}", drawtext_filter("foot.txt", &tpl.muted, 12, &format!("x=(w-tw)/2:y=h-{foot_h}+10"))));

    if target_w > 0 && target_h > 0 {
        f.push(',');
        f.push_str(&fit_filter(target_w, target_h, fit_mode, &tpl.bg));
    }
    f
}

#[allow(clippy::too_many_arguments)]
pub fn build_screenshot_args(
    input_path: &str,
    at_sec: f64,
    out_path: &str,
    out_w: u64,
    out_h: u64,
    fit_mode: FitMode,
    save_jpg: bool,
    jpg_quality: u64,
    wm_text_file: &str,
    wm_opts: &WatermarkOptions,
    platform: &PlatformSpec,
    variant: &PlatformVariant,
    logo_path: &str,
) -> Vec<String> {
    let mut args = vec!["-ss".into(), format!("{at_sec:.3}"), "-i".into(), input_path.into()];
    let has_logo = !logo_path.is_empty();
    if has_logo {
        args.extend(["-i".into(), logo_path.into()]);
    }
    let eff_w = if out_w > 0 { out_w } else { 1280 };
    let eff_h = if out_h > 0 { out_h } else { 720 };
    let mut chain = format!("[0:v]{}", fit_filter(out_w, out_h, fit_mode, "0x0B0F14"));
    if !wm_text_file.is_empty() {
        chain.push(',');
        chain.push_str(&text_watermark_filter(wm_text_file, eff_w, eff_h, wm_opts, platform, variant, false));
    }
    if has_logo {
        let logo_px = ((eff_w * 12 * wm_opts.size_pct) / 10_000).max(24) / 2 * 2;
        let alpha = opacity_alpha_str(wm_opts.opacity_pct);
        let (mx, mt, mb) = scaled_safe_margins(eff_w, eff_h, platform, variant, wm_opts.use_safe_zone);
        let (ox, oy) = watermark_coords(wm_opts.pos, mx, mt, mb, true);
        chain.push_str(&format!("[base];[1:v]scale={logo_px}:-1,format=rgba,colorchannelmixer=aa={alpha}[wm];[base][wm]overlay={ox}:{oy}[out]"));
    } else {
        chain.push_str("[out]");
    }
    args.extend(["-filter_complex".into(), chain, "-map".into(), "[out]".into(), "-frames:v".into(), "1".into(), "-update".into(), "1".into()]);
    if save_jpg {
        args.extend(["-q:v".into(), jpeg_quality_to_qv(jpg_quality).to_string()]);
    }
    args.push(out_path.into());
    args
}

#[allow(clippy::too_many_arguments)]
pub fn build_clip_args(
    input_path: &str,
    out_path: &str,
    from_sec: f64,
    len_sec: f64,
    is_gif: bool,
    info: &Info,
    opts: &ClipOptions,
    platform: &PlatformSpec,
    variant: &PlatformVariant,
    frame_rect: Option<FrameRect>,
    frame_png_path: &str,
    wm_text_file: &str,
    logo_path: &str,
) -> Vec<String> {
    let sp = opts.speed.factor();
    let speed_changed = (sp - 1.0).abs() >= 0.01;
    let has_frame = frame_rect.is_some() && !frame_png_path.is_empty();
    let has_wm = !wm_text_file.is_empty();
    let has_logo = !logo_path.is_empty();
    let is_hdr = info.dynamic_range != "SDR";
    let needs_reencode = is_gif
        || has_frame
        || has_wm
        || has_logo
        || platform.name != "Original"
        || speed_changed
        || opts.mute
        || opts.fades
        || (opts.hdr_to_sdr && is_hdr)
        || opts.stereo_downmix
        || opts.loudnorm
        || !opts.target_mb.trim().is_empty();

    if !needs_reencode {
        return vec![
            "-ss".into(),
            format!("{from_sec:.3}"),
            "-i".into(),
            input_path.into(),
            "-t".into(),
            format!("{len_sec:.3}"),
            "-map".into(),
            "0:v:0".into(),
            "-map".into(),
            "0:a:0?".into(),
            "-c".into(),
            "copy".into(),
            out_path.into(),
        ];
    }

    let mut args = vec![
        "-ss".into(),
        format!("{from_sec:.3}"),
        "-t".into(),
        format!("{len_sec:.3}"),
        "-i".into(),
        input_path.into(),
    ];
    let mut next_idx = 1usize;
    let frame_idx = if has_frame {
        args.extend(["-i".into(), frame_png_path.into()]);
        let i = next_idx;
        next_idx += 1;
        i
    } else {
        0
    };
    let logo_idx = if has_logo {
        args.extend(["-i".into(), logo_path.into()]);
        next_idx
    } else {
        0
    };

    let mut chain = String::from("[0:v]");
    let mut has_prefix = false;

    if opts.hdr_to_sdr && is_hdr {
        chain.push_str(hdr_tonemap_filter());
        has_prefix = true;
    }

    // Preserve ffmpeg 8.1.1 pad=1280:722 + crop=1280:720 row-719 green-line bug workaround!
    if let (Some(r), true) = (frame_rect, has_frame) {
        if has_prefix {
            chain.push(',');
        }
        chain.push_str(&format!(
            "scale={}:{}:force_original_aspect_ratio=increase,crop={}:{},setsar=1,pad=1280:722:{}:{}:0xF7F1E5[fv];[fv][{frame_idx}:v]overlay,crop=1280:720:0:0",
            r.w, r.h, r.w, r.h, r.x, r.y
        ));
        has_prefix = true;
    }

    if has_prefix {
        chain.push(',');
    }
    chain.push_str(&fit_filter(variant.w, variant.h, opts.fit_mode, "0x0B0F14"));

    if speed_changed {
        chain.push_str(&format!(",setpts={:.3}*PTS", 1.0 / sp));
    }

    let mut wm_ref_w = if variant.w > 0 { variant.w } else { info.width };
    let mut wm_ref_h = if variant.h > 0 { variant.h } else { info.height };

    // For GIFs, ALWAYS scale BEFORE drawing watermark so text/logo stays razor sharp!
    if is_gif {
        let gw = (opts.gif_width.max(160) / 2) * 2;
        let gfps = opts.gif_fps.clamp(4, 30);
        chain.push_str(&format!(",fps={gfps},scale={gw}:-2:flags=lanczos"));
        wm_ref_w = gw;
        wm_ref_h = if variant.w > 0 && variant.h > 0 {
            (gw * variant.h) / variant.w
        } else if info.width > 0 {
            (gw * info.height) / info.width
        } else {
            (gw * 9) / 16
        };
    } else if platform.fps_max > 0 && info.fps > platform.fps_max as f64 {
        chain.push_str(&format!(",fps={}", platform.fps_max));
    }

    let out_dur = (len_sec / sp).max(0.1);
    if !is_gif && opts.fades && out_dur > 1.5 {
        let fade_d = if out_dur > 4.0 { 0.7 } else { out_dur * 0.2 };
        let out_st = out_dur - fade_d;
        chain.push_str(&format!(",fade=t=in:st=0:d={fade_d:.3},fade=t=out:st={out_st:.3}:d={fade_d:.3}"));
    }

    if has_wm {
        chain.push(',');
        chain.push_str(&text_watermark_filter(wm_text_file, wm_ref_w, wm_ref_h, &opts.watermark, platform, variant, is_gif));
    }

    if has_logo {
        let logo_px = ((wm_ref_w * 12 * opts.watermark.size_pct) / 10_000).max(20) / 2 * 2;
        let alpha = opacity_alpha_str(opts.watermark.opacity_pct);
        let (mx, mt, mb) = scaled_safe_margins(wm_ref_w, wm_ref_h, platform, variant, opts.watermark.use_safe_zone);
        let (ox, oy) = watermark_coords(opts.watermark.pos, mx, mt, mb, true);
        chain.push_str(&format!(
            "[wbase];[{logo_idx}:v]scale={logo_px}:-1,format=rgba,colorchannelmixer=aa={alpha}[wlogo];[wbase][wlogo]overlay={ox}:{oy}"
        ));
    }

    if is_gif {
        if opts.gif_boomerang {
            chain.push_str(",split[bx][by];[by]reverse[br];[bx][br]concat=n=2:v=1:a=0");
        }
        let dither = opts.gif_dither.ffmpeg_arg();
        chain.push_str(&format!(",split[g][h];[g]palettegen=stats_mode=diff[pal];[h][pal]paletteuse=dither={dither}[out]"));
        args.extend([
            "-filter_complex".into(),
            chain,
            "-map".into(),
            "[out]".into(),
            "-loop".into(),
            opts.gif_loops.to_string(),
            out_path.into(),
        ]);
    } else {
        chain.push_str(",format=yuv420p[out]");
        args.extend(["-filter_complex".into(), chain, "-map".into(), "[out]".into()]);
        if opts.mute {
            args.push("-an".into());
        } else {
            args.extend(["-map".into(), "0:a:0?".into()]);
            let mut af = Vec::new();
            if speed_changed {
                af.push(format!("atempo={sp:.2}"));
            }
            if opts.loudnorm {
                af.push("loudnorm=I=-16:TP=-1.5:LRA=11".into());
            }
            if opts.fades && out_dur > 1.5 {
                let fade_d = if out_dur > 4.0 { 0.7 } else { out_dur * 0.2 };
                let out_st = out_dur - fade_d;
                af.push(format!("afade=t=in:st=0:d={fade_d:.3},afade=t=out:st={out_st:.3}:d={fade_d:.3}"));
            }
            if !af.is_empty() {
                args.extend(["-af".into(), af.join(",")]);
            }
            if opts.stereo_downmix {
                args.extend(["-ac".into(), "2".into()]);
            }
            args.extend(["-c:a".into(), "aac".into(), "-b:a".into(), "160k".into()]);
        }

        args.extend([
            "-c:v".into(),
            "libx264".into(),
            "-preset".into(),
            "veryfast".into(),
            "-threads".into(),
            "0".into(),
        ]);
        let mb_val: f64 = opts.target_mb.trim().parse().unwrap_or(0.0);
        let eff_max_mb = if mb_val > 0.2 { mb_val } else { platform.max_mb as f64 };
        if mb_val > 0.2 || (platform.max_mb > 0 && len_sec > 0.5) {
            let audio_kbps = if opts.mute { 0.0 } else { 160.0 };
            let total_kbps = (eff_max_mb * 8192.0) / out_dur.max(0.5);
            let video_kbps = (total_kbps - audio_kbps).max(250.0) as u64;
            let max_rate = (video_kbps * 12) / 10;
            let buf_size = video_kbps * 2;
            if mb_val > 0.2 {
                args.extend([
                    "-b:v".into(),
                    format!("{video_kbps}k"),
                    "-maxrate".into(),
                    format!("{max_rate}k"),
                    "-bufsize".into(),
                    format!("{buf_size}k"),
                ]);
            } else {
                args.extend([
                    "-crf".into(),
                    "20".into(),
                    "-maxrate".into(),
                    format!("{max_rate}k"),
                    "-bufsize".into(),
                    format!("{buf_size}k"),
                ]);
            }
        } else {
            args.extend(["-crf".into(), "20".into()]);
        }
        if opts.faststart {
            args.extend(["-movflags".into(), "+faststart".into()]);
        }
        args.push(out_path.into());
    }
    args
}
