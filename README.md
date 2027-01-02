# Framecraft

Offline Windows desktop studio for turning video files into **grid contact sheets**, **screenshots**, **framed & watermarked sample clips**, **GIFs**, and **rich metadata / ready-to-paste post captions**. Built with **Rust**, **Slint 1.13.1**, and **FFmpeg** — zero extra console windows, real drag-and-drop, fast multi-threaded FFmpeg encoding, and instant mid-encode Cancel.

- **License:** GPL-3.0-or-later (see [LICENSE](LICENSE))
- **Version:** `0.2.0` (embedded multi-size Windows `.ico` + `VERSIONINFO`)
- **Executable:** [`target/release/framecraft.exe`](target/release/framecraft.exe)
- **Tests:** `7/7` unit tests passing (`cargo test`)

---

## All 8 Issues from [issues.md](issues.md) — Fixed

| # | Issue | Fix |
| :-: | :--- | :--- |
| 1 | **`Cinematic` grid sheet looked identical to `Dark`** | Rebuilt `grid_tile_filter` & `grid_sheet_compose_filter` in [src/filters.rs](src/filters.rs) and expanded [config/templates.json](config/templates.json) with `accent`, `muted`, `panel`, `border`, `badge_bg`, `badge_text`, `style`, and `footer`. `Cinematic` now renders a deep slate filmstrip (`0x0B0F14`), coral accent bar & divider (`0xFF6F59`), side sprocket perforations, `eq` + `vignette` grade, `CINEMATIC` top-right badge, two-tone wrapped header, dark timestamp pills, and footer stamp. Added `Noir` preset too. |
| 2 | **Platform presets mostly identical** | Expanded [config/platforms.json](config/platforms.json) with orientation sub-formats, `max_mb`, `fps_max`, `caption_limit`, `hashtags`, and safe-zone margins across all 7 platforms. Added `-movflags +faststart`, **HDR → SDR** (`zscale` + `tonemap=hable`), **stereo 2.0 downmix**, **`loudnorm`**, **speed** (`0.5×–2×`), **fade in/out**, **mute**, and **target max MB bitrate caps**. |
| 3 | **GIF watermark unreadable & heavy compression** | Reordered `build_clip_args` so GIFs **scale first** (`fps` + `scale=W:-2:flags=lanczos`) and draw high-contrast pill-boxed watermarks **after scaling**. Added **Width** (`320–960 px`), **FPS** (`8–24`), **Quality/dither** (`Balanced` Bayer / `Smooth` Floyd-Steinberg / `Crisp` none), **Loop count** (`Forever` / `1×–3×`), **Boomerang**, and `palettegen=stats_mode=diff`. |
| 4 | **Metadata too short, forced JSON+MD, no post caption** | Expanded `parse_ffprobe_json` in [src/media.rs](src/media.rs) with container, exact byte size (decimal B/KB/MB/GB), readable FPS (`29.97 fps`), DAR/SAR, bitrates, codec profile/level, color metadata, HDR MaxCLL, all audio/subtitle tracks (sample rate, bitrate, language, title, forced flag), chapters, and tags. Added independent toggles for **Post caption (`.txt`)**, **Markdown (`.md`)**, and **JSON (`.json`)** in [src/metadata.rs](src/metadata.rs), live preview box, platform bold syntax & char-limit enforcement, YouTube chapters, and instant **Copy Caption** (native Win32 `CF_UNICODETEXT`). |
| 5 | **No batch processing** | Added multi-file & recursive folder **drag-and-drop** + **+ Videos** / **+ Folder** pickers (`rfd`), queue panel with status pills (`Queued` / `Running` / `Done` / `Failed` / `Stopped`), animated progress bar, **instant Cancel** (kills active `ffmpeg.exe` immediately), and **Open Output**. |
| 6 | **Hardcoded watermark position & opacity** | Added **5 anchors** (`Top-Left`, `Top-Right`, `Bottom-Left`, `Bottom-Right`, `Center`), **Opacity** (`10–100%`), **Size** (`50–200%`), and **Safe zones** toggle across Screenshots, Sample video, and GIF. |
| 7 | **No auto-reframing / orientation fitting** | Multi-orientation variants across **all** 7 platforms (`16:9`, `9:16`, `4:5`, `1:1`, `Source`) plus **Blur fill** (fast 320px-downscaled `gblur` backdrop — 15–30× faster than full-res blur!), **Smart crop**, and **Pad bars**. Never stretches or clips outside canvas bounds. |
| 8 | **Unused brand logos & no logo watermark upload** | Optimized logos into `assets/ready/brand/` (reduced `instagram.svg` from `10.39 MiB` to `18 KiB` `instagram.png`; clean stand-in geometric badges for `facebook.png`, `youtube.png`, `original.png`). Built custom icon-capable `PlatChip` picker in [ui/app.slint](ui/app.slint) with all 7 icons embedded, plus **Logo PNG** watermark upload sharing all corner/opacity/size/safe-zone controls. |

### Additional Fixes Included
- Fixed blank `length` failing when both `start` and `end` are set (`resolve_clip_range`).
- Fixed `ffprobe` exit status checking before JSON parse.
- Fixed silent font copy failures (`find_font` checks `segoeui.ttf`, `arial.ttf`, `calibri.ttf`).
- Fixed long Grid sheet header clipping (`wrap_title`) and `0 MB` size truncation (`format_bytes`).
- Added JPEG quality slider (`40–100%` -> `-q:v 2..31`), collision-safe `<stem>_<ext>_framecraft/` output folders, UTF-8 BOM/quote stripping (`clean_path_str`), and consistent `-map 0:a:0?` audio mapping.
- Preserved the **FFmpeg 8.1.1 row-719 green-line bug workaround** (`pad=1280:722` + `crop=1280:720:0:0`) for decorative frames.
- Embedded multi-size Windows icon (`framecraft.ico`) and PE `VERSIONINFO` via `windres` in [build.rs](build.rs).
- Zero extra console windows (`#![windows_subsystem = "windows"]` + `CREATE_NO_WINDOW` on every child process).

---

## Project Structure

```text
Frame_Craft/
├── Cargo.toml                 # v0.2.0 manifest (slint 1.13.1, serde_json, rfd)
├── build.rs                   # Slint compile + Windows .ico / VERSIONINFO embed via windres
├── ui/app.slint               # Warm-studio two-column GUI with custom chips, toggles & icons
├── src/
│   ├── main.rs                # GUI subsystem, drag-and-drop, queue worker, instant Cancel
│   ├── media.rs               # Cancelable FFmpeg, full ffprobe parser, Win32 clipboard, formatters
│   ├── metadata.rs            # Rich JSON, Markdown spec sheet, & ready-to-paste post captions
│   ├── filters.rs             # Pure FFmpeg filtergraphs (Cinematic sheet, fast BlurFill, GIF, frames)
│   └── jobs.rs                # Config loaders, job runner, & unit test suite
├── config/                    # Editable platforms.json & templates.json
├── tools/prepare_assets.py    # Chroma-keys art, writes frames.json, .ico, logo_header.png & brand PNGs
└── assets/                    # raw/, brand/, and prepared ready/ assets
```

---

## Build, Test & Run

```powershell
# Run unit tests
cargo test

# Build optimized release binary
cargo build --release
```

Keep beside `target\release\framecraft.exe`:
- `ffmpeg.exe` and `ffprobe.exe` (`8.1.1-full_build-www.gyan.dev`, GPL build with `libx264`, `drawtext`, `zscale`, `tonemap`, `loudnorm`)
- `config\` (`platforms.json`, `templates.json`)
- `assets\ready\` (`frames.json` and `frame_*.png`)

---

## Caveats
- Replace the geometric stand-in `facebook.png` / `youtube.png` badges and review trademark guidelines before redistributing third-party logos.
- Bundled FFmpeg/FFprobe is a GPL static build; verify GPL source-offer obligations if redistributing binaries.
- Blood prototype files, `%LOCALAPPDATA%\blood`, and `%LOCALAPPDATA%\Programs\Blood` have been removed.
