# Issues & Improvements

Running list of issues and refinements to tackle one by one.

## 1. Grid sheet: `Cinematic` template looks almost identical to `Dark`
- **Status:** Open
- **Observed:** When running **Grid sheet**, selecting **Cinematic** vs **Dark** produces nearly the same output — only the header text color visibly changes.
- **Cause:** Both templates share the exact same `tile` + `pad` + `drawtext` layout in `src/jobs.rs` and only differ by two colors in `config/templates.json`:
  - `Dark`: background `0x1C1A19` (dark charcoal), text `0xF7F1E5` (cream)
  - `Cinematic`: background `0x101820` (dark navy), text `0xFF6F59` (coral)
- **Goal:** Give `Cinematic` a genuinely distinct visual style/layout instead of only swapping `bg`/`text` colors — for example:
  - Distinct deep slate/navy backdrop (`#0B0F14`) with a coral accent bar and header divider
  - Filmstrip side perforations (sprocket holes) and subtle footer label
  - Two-tone header typography (bright title, muted specs, coral accent badge)
  - Subtle contrast/vignette/grain treatment, thin dark frame borders, and translucent dark timestamp pills on each tile
  - Optional `accent`, `muted`, and `style` fields in `config/templates.json` (keeping `bg`/`text` backwards-compatible)

## 2. Platform presets feel mostly identical (minimal MVP sizing only)
- **Status:** Open (design / feature enhancement, not a crash bug)
- **Observed:**
  - **Screenshots:** `Telegram`, `WhatsApp`, `Facebook`, and `X` all output identical `1280×720` images; `Original` matches them on 720p sources. Only `Instagram` (`1080×1350`) and `YouTube` (`1920×1080`) differ in size.
  - **Sample video:** Presets mainly change canvas dimensions (with black letterbox bars) and `max` clip duration (`WhatsApp` 90 s, `Instagram` 90 s, `X` 140 s); codec is always `libx264` + `aac` + `yuv420p` when re-encoding.
- **Cause:** `config/platforms.json` currently stores only `w`, `h`, `max`, and `bold`, and `src/jobs.rs` applies `fit()` (`decrease` + black `pad`).
- **Real platform-specific needs to consider:**
  - **Sub-formats per platform:** e.g., Instagram Feed (4:5) vs Reels/Stories (9:16), YouTube Video (16:9) vs Shorts (9:16), WhatsApp Chat vs Status
  - **Vertical/portrait framing:** blurred-background fill or smart crop instead of black letterbox bars
  - **File-size caps & bitrate targeting:** replace fixed `-crf 20` with target size/bitrate presets per platform
  - **Playback compatibility:** `-movflags +faststart`, HDR-to-SDR tone mapping, stereo downmix (from 5.1/Atmos), loudness normalization, fps limits
  - **Safe zones:** keep watermarks/captions clear of platform UI overlays on Reels/Shorts/Status
  - **Metadata limits:** caption character limits, platform formatting rules, YouTube chapters

## 3. GIF watermark unreadable & heavy compression
- **Status:** Open
- **Observed:** The GIF looks heavily compressed and the watermark text (name) is barely visible.
- **Cause:** In `src/jobs.rs` (lines 146–154):
  - The watermark (`fontsize=28`, `white@0.8`, `borderw=2`) is drawn *before* `scale=480:-2`, so it shrinks to ~7 px tall (from 1080p) or ~10.5 px (from 720p) before GIF's 256-color palette quantization crushes it further.
  - GIF output is hardcoded to `480 px` width and `12 fps` with default `palettegen`/`paletteuse` settings and no user controls.
- **Goal:**
  - Draw the watermark *after* scaling to the final GIF dimensions, with stronger opacity/contrast (e.g., solid white + thicker outline or subtle background box).
  - Add user controls for width, fps, quality/dither mode, and target file size.

## 4. Metadata output is too short, lacks post-ready caption mode, and always exports both JSON & MD
- **Status:** Open
- **Observed:** Metadata exports are too minimal, aren't formatted as a polished ready-to-paste post caption to accompany screenshots, and the app forces both `.json` and `.md` files even when only one is wanted.
- **Cause:** In `src/jobs.rs` (lines 162–181) and `src/media.rs`:
  - Both `.json` and `.md` are always written with no format selector in `ui/app.slint`.
  - `.md` drops fields already probed (`frame_rate`, `chapters`) and appends a hardcoded `#video #preview`.
  - `frame_rate` is stored raw (e.g., `30000/1001`) instead of readable fps (`29.97 fps`), and `size_mb` uses integer division (`/ 1_048_576`), truncating files under 1 MB to `0 MB`.
  - Many `ffprobe` fields aren't collected yet (container format, aspect ratio, overall/stream bitrates, codec profile/level, color space/primaries/HDR mastering info, audio sample rate/bitrate/track titles, subtitle codec/title/forced flags, embedded tags).
- **Goal:**
  - Add a format choice in the UI so the user can export **Post caption (`.txt` / copy to clipboard)**, **Markdown (`.md`)**, **JSON (`.json`)**, or a chosen combination — instead of forcing both files.
  - Design the **Post caption** mode as polished, humanized, ready-to-paste text meant to accompany screenshots/grid sheets when posting — cleanly structured, professional tone, with fitting icons/symbols and per-platform formatting (bold syntax, character limits, hashtags, YouTube chapters) plus an optional one-click **Copy** button.
  - Expand all metadata outputs with full `ffprobe` details, human-readable fps and file size (KB/MB/GB with decimals), and properly formatted chapter timestamps.

## 5. Batch processing for multiple videos / folders
- **Status:** Open
- **Goal:** Allow dropping or picking multiple video files (or a whole folder) and running the selected task across all of them in a queue, with progress tracking and cancel support.

## 6. Watermark placement & opacity controls
- **Status:** Open
- **Observed:** Watermark position (`x=w-tw-20:y=20`, top-right) and opacity (`white@0.8`) are hardcoded in `src/jobs.rs`.
- **Goal:**
  - Let the user pick corner position (top-left, top-right, bottom-left, bottom-right) — and also respect GIF/platform safe zones.
  - Add an opacity slider/dial (e.g., 0–100%) to adjust watermark transparency.

## 7. Auto-reframing & orientation-aware fitting per platform
- **Status:** Open
- **Goal:**
  - Support vertical, horizontal, and square variants across **all platforms** (not just Instagram and YouTube) — e.g., Instagram (vertical Reel `9:16`, Feed `4:5`, horizontal), YouTube (full video `16:9`, Shorts `9:16`), WhatsApp (chat & Status `9:16`), Telegram (video & Stories `9:16`), Facebook (Feed, horizontal, Reels `9:16`), X (horizontal, square, vertical), and Original.
  - Let the user customize how the source video fits the target orientation (smart/subject-centered crop, blurred-background fill, or pad) so horizontal clips adapt cleanly to vertical formats and vice versa.
  - Strictly preserve framing integrity: never stretch, break, clip outside, or overflow beyond the video canvas/frame bounds (including decorative frames, text, and watermarks staying inside the safe area of the playing frame).

## 8. Platform logos & custom watermark logo upload
- **Status:** Open
- **Observed:** `assets/brand/` logos (`instagram.svg`, `telegram.png`, `whatsapp.png`, `x.png`) aren't used anywhere yet, and watermarks only support plain text.
- **Cause:**
  - `tools/prepare_assets.py` skips `assets/brand/`, and `instagram.svg` is **10.9 MB**.
  - Facebook and YouTube logos are missing from `assets/brand/`.
  - Slint's standard `ComboBox` in `ui/app.slint` only supports plain strings, not icons.
  - Brand usage rules still need checking before publishing logos in the repository or stamping them on exports.
- **Goal:**
  - Add missing Facebook and YouTube logos, optimize/convert `assets/brand/` (especially `instagram.svg`) to small PNGs, and build a custom platform picker with icons (plus optional platform badge on grid sheets/exports).
  - Verify trademark/usage rules before shipping or bundling brand logos.
  - Allow the user to pick/upload a custom watermark logo image (e.g., transparent PNG) in addition to text watermarks, sharing the 4-corner positioning, opacity dial, size scaling, and safe-zone rules from item 6.





