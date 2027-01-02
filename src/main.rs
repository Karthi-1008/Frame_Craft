#![windows_subsystem = "windows"]

mod filters;
mod jobs;
mod media;
mod metadata;

use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use slint::winit_030::{winit::event::WindowEvent, EventResult, WinitWindowAccessor};
use slint::{ModelRc, SharedString, VecModel};

use crate::filters::*;
use crate::jobs::*;
use crate::media::*;

slint::include_modules!();

#[derive(Clone)]
struct QueueEntry {
    path: PathBuf,
    name: String,
    status: String,
    detail: String,
    kind: i32, // 0=queued, 1=running, 2=done, 3=failed, 4=stopped
}

fn push_queue_model(ui: &App, items: &[QueueEntry]) {
    let rows: Vec<QueueRow> = items
        .iter()
        .map(|e| QueueRow {
            name: e.name.clone().into(),
            status: e.status.clone().into(),
            detail: e.detail.clone().into(),
            kind: e.kind,
        })
        .collect();
    ui.set_queue_items(ModelRc::new(VecModel::from(rows)));
    ui.set_queue_count(items.len() as i32);
}

fn set_variants_for(ui: &App, platforms: &[metadata::PlatformSpec], platform_name: &str) {
    let labels: Vec<SharedString> = platforms
        .iter()
        .find(|p| p.name == platform_name)
        .map(|p| p.variants.iter().map(|v| v.label.clone().into()).collect())
        .unwrap_or_else(|| vec!["Source".into()]);
    let cap_limit = platforms
        .iter()
        .find(|p| p.name == platform_name)
        .map(|p| p.caption_limit as i32)
        .unwrap_or(0);
    ui.set_variant_labels(ModelRc::new(VecModel::from(labels)));
    ui.set_variant_index(0);
    ui.set_caption_limit(cap_limit);
    sync_fit_dims(ui, platforms, platform_name, 0);
}

fn sync_fit_dims(ui: &App, platforms: &[metadata::PlatformSpec], platform_name: &str, vidx: usize) {
    if let Some(p) = platforms.iter().find(|p| p.name == platform_name) {
        let vr = p.active_variant(vidx);
        ui.set_active_target_w(vr.w as i32);
        ui.set_active_target_h(vr.h as i32);
    }
}

fn add_paths(ui: &App, queue: &Rc<RefCell<Vec<QueueEntry>>>, paths: Vec<PathBuf>) -> usize {
    let mut q = queue.borrow_mut();
    let mut added = 0usize;
    for p in paths {
        if q.iter().any(|e| e.path == p) {
            continue;
        }
        let name = p
            .file_name()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_else(|| p.display().to_string());
        q.push(QueueEntry {
            path: p,
            name,
            status: "Queued".into(),
            detail: String::new(),
            kind: 0,
        });
        added += 1;
    }
    push_queue_model(ui, &q);
    added
}

fn main() -> Result<(), slint::PlatformError> {
    let ui = App::new()?;
    let platforms = Rc::new(load_platforms().unwrap_or_default());
    let templates = Rc::new(load_templates().unwrap_or_default());
    let queue: Rc<RefCell<Vec<QueueEntry>>> = Rc::new(RefCell::new(Vec::new()));
    let last_out_dir: Rc<RefCell<Option<PathBuf>>> = Rc::new(RefCell::new(None));
    let cancel_flag: Rc<RefCell<Option<Arc<AtomicBool>>>> = Rc::new(RefCell::new(None));

    // Populate templates & initial variants
    let tpl_names: Vec<SharedString> = templates.iter().map(|t| t.name.clone().into()).collect();
    ui.set_template_names(ModelRc::new(VecModel::from(tpl_names)));
    if templates.iter().any(|t| t.name == "Cinematic") {
        ui.set_template_name("Cinematic".into());
    }
    set_variants_for(&ui, &platforms, "Original");

    // Drag-and-drop (supports single/multiple files AND folders!)
    {
        let weak = ui.as_weak();
        let queue = queue.clone();
        ui.window().on_winit_window_event(move |_, event| {
            if let (WindowEvent::DroppedFile(path), Some(ui)) = (event, weak.upgrade()) {
                if !ui.get_running() {
                    let found = collect_video_paths(&[path.clone()]);
                    let added = if found.is_empty() && path.is_file() {
                        add_paths(&ui, &queue, vec![path.clone()])
                    } else {
                        add_paths(&ui, &queue, found)
                    };
                    if added > 0 {
                        ui.set_status_msg(format!("Added {added} video(s) via drag & drop.").into());
                        ui.set_status_pill("Ready".into());
                        ui.set_status_kind(0);
                    } else {
                        ui.set_status_msg("No new supported video files found in drop.".into());
                    }
                }
            }
            EventResult::Propagate
        });
    }

    // Platform & variant selection
    {
        let weak = ui.as_weak();
        let platforms = platforms.clone();
        ui.on_select_platform(move |name| {
            if let Some(ui) = weak.upgrade() {
                ui.set_platform_name(name.clone());
                set_variants_for(&ui, &platforms, name.as_str());
            }
        });
    }
    {
        let weak = ui.as_weak();
        let platforms = platforms.clone();
        ui.on_select_variant(move |idx| {
            if let Some(ui) = weak.upgrade() {
                ui.set_variant_index(idx);
                sync_fit_dims(&ui, &platforms, ui.get_platform_name().as_str(), idx.max(0) as usize);
            }
        });
    }

    // Multi-file picker
    {
        let weak = ui.as_weak();
        let queue = queue.clone();
        ui.on_add_videos(move || {
            let Some(ui) = weak.upgrade() else { return };
            if ui.get_running() {
                return;
            }
            if let Some(files) = rfd::FileDialog::new()
                .set_title("Select video file(s)")
                .add_filter("Video", VIDEO_EXTS)
                .pick_files()
            {
                let added = add_paths(&ui, &queue, files);
                ui.set_status_msg(format!("Added {added} video(s) to queue.").into());
                ui.set_status_pill("Ready".into());
                ui.set_status_kind(0);
            }
        });
    }

    // Folder picker (recursive video scan)
    {
        let weak = ui.as_weak();
        let queue = queue.clone();
        ui.on_add_folder(move || {
            let Some(ui) = weak.upgrade() else { return };
            if ui.get_running() {
                return;
            }
            if let Some(dir) = rfd::FileDialog::new()
                .set_title("Select folder containing videos")
                .pick_folder()
            {
                let found = collect_video_paths(&[dir]);
                let added = add_paths(&ui, &queue, found);
                ui.set_status_msg(format!("Found {added} video(s) in folder.").into());
                ui.set_status_pill("Ready".into());
                ui.set_status_kind(0);
            }
        });
    }

    // Clear & remove queue items
    {
        let weak = ui.as_weak();
        let queue = queue.clone();
        ui.on_clear_queue(move || {
            let Some(ui) = weak.upgrade() else { return };
            if ui.get_running() {
                return;
            }
            queue.borrow_mut().clear();
            push_queue_model(&ui, &[]);
            ui.set_progress_frac(0.0);
            ui.set_done_count(0);
            ui.set_failed_count(0);
            ui.set_status_msg("Queue cleared.".into());
            ui.set_status_pill("Ready".into());
            ui.set_status_kind(0);
        });
    }
    {
        let weak = ui.as_weak();
        let queue = queue.clone();
        ui.on_remove_item(move |idx| {
            let Some(ui) = weak.upgrade() else { return };
            if ui.get_running() {
                return;
            }
            let mut q = queue.borrow_mut();
            let i = idx as usize;
            if i < q.len() {
                q.remove(i);
                push_queue_model(&ui, &q);
            }
        });
    }

    // Custom watermark logo PNG picker
    {
        let weak = ui.as_weak();
        ui.on_pick_logo(move || {
            let Some(ui) = weak.upgrade() else { return };
            if let Some(p) = rfd::FileDialog::new()
                .set_title("Choose watermark logo (PNG)")
                .add_filter("Images", &["png", "webp", "jpg", "jpeg"])
                .pick_file()
            {
                let name = p
                    .file_name()
                    .map(|s| s.to_string_lossy().into_owned())
                    .unwrap_or_else(|| p.display().to_string());
                ui.set_wm_logo_path(p.display().to_string().into());
                ui.set_wm_logo_name(name.into());
            }
        });
    }
    {
        let weak = ui.as_weak();
        ui.on_clear_logo(move || {
            if let Some(ui) = weak.upgrade() {
                ui.set_wm_logo_path("".into());
                ui.set_wm_logo_name("".into());
            }
        });
    }

    // Copy caption to Windows clipboard (instant Win32 CF_UNICODETEXT)
    {
        let weak = ui.as_weak();
        ui.on_copy_caption(move || {
            let Some(ui) = weak.upgrade() else { return };
            let txt = ui.get_caption_preview().to_string();
            if !txt.is_empty() {
                let ok = copy_to_clipboard(&txt);
                ui.set_status_msg(
                    if ok { "Caption copied to clipboard." } else { "Could not copy caption." }.into(),
                );
                ui.set_status_pill(if ok { "Copied" } else { "Error" }.into());
                ui.set_status_kind(if ok { 2 } else { 3 });
            }
        });
    }

    // Open output folder in Explorer
    {
        let last_out_dir = last_out_dir.clone();
        ui.on_open_output(move || {
            if let Some(dir) = last_out_dir.borrow().as_ref() {
                reveal_in_explorer(dir);
            }
        });
    }

    // Cancel running batch (kills active ffmpeg.exe immediately!)
    {
        let weak = ui.as_weak();
        let cancel_flag = cancel_flag.clone();
        ui.on_cancel_batch(move || {
            if let Some(flag) = cancel_flag.borrow().as_ref() {
                flag.store(true, Ordering::Relaxed);
                if let Some(ui) = weak.upgrade() {
                    ui.set_status_msg("Stopping active task...".into());
                    ui.set_status_pill("Stopping".into());
                }
            }
        });
    }

    // Start batch worker thread
    {
        let weak = ui.as_weak();
        let queue = queue.clone();
        let platforms = platforms.clone();
        let templates = templates.clone();
        let last_out_dir = last_out_dir.clone();
        let cancel_flag = cancel_flag.clone();

        ui.on_start_batch(move || {
            let Some(ui) = weak.upgrade() else { return };
            if ui.get_running() || queue.borrow().is_empty() {
                return;
            }
            let paths: Vec<PathBuf> = {
                let mut q = queue.borrow_mut();
                for e in q.iter_mut() {
                    e.status = "Queued".into();
                    e.detail.clear();
                    e.kind = 0;
                }
                push_queue_model(&ui, &q);
                q.iter().map(|e| e.path.clone()).collect()
            };

            let cfg = JobConfig {
                task: ui.get_task_name().into(),
                platform: ui.get_platform_name().into(),
                variant_index: ui.get_variant_index().max(0) as usize,
                template: ui.get_template_name().into(),
                frame: ui.get_frame_name().into(),
                count: ui.get_count().into(),
                columns: ui.get_columns().into(),
                times: ui.get_times().into(),
                jpg: ui.get_save_jpg(),
                jpg_quality: ui.get_jpg_quality().round().clamp(40.0, 100.0) as u64,
                start: ui.get_start_time().into(),
                end: ui.get_end_time().into(),
                length: ui.get_length_sec().into(),
                clip: ClipOptions {
                    fit_mode: match ui.get_fit_mode() {
                        1 => FitMode::SmartCrop,
                        2 => FitMode::Pad,
                        _ => FitMode::BlurFill,
                    },
                    speed: match ui.get_speed_idx() {
                        0 => SpeedPreset::Half,
                        2 => SpeedPreset::Fast125,
                        3 => SpeedPreset::Fast150,
                        4 => SpeedPreset::Double,
                        _ => SpeedPreset::Normal,
                    },
                    mute: ui.get_mute_audio(),
                    fades: ui.get_fades(),
                    hdr_to_sdr: ui.get_hdr_to_sdr(),
                    stereo_downmix: ui.get_stereo_downmix(),
                    loudnorm: ui.get_loudnorm(),
                    faststart: ui.get_faststart(),
                    target_mb: ui.get_target_mb().into(),
                    gif_width: ui.get_gif_width().max(160) as u64,
                    gif_fps: ui.get_gif_fps().clamp(4, 30) as u64,
                    gif_dither: match ui.get_gif_dither() {
                        1 => GifDither::FloydSteinberg,
                        2 => GifDither::None,
                        _ => GifDither::Bayer,
                    },
                    gif_loops: ui.get_gif_loops().max(0) as u64,
                    gif_boomerang: ui.get_gif_boomerang(),
                    watermark: WatermarkOptions {
                        text: ui.get_wm_text().into(),
                        logo_path: ui.get_wm_logo_path().into(),
                        pos: match ui.get_wm_pos() {
                            0 => WatermarkPos::TopLeft,
                            2 => WatermarkPos::BottomLeft,
                            3 => WatermarkPos::BottomRight,
                            4 => WatermarkPos::Center,
                            _ => WatermarkPos::TopRight,
                        },
                        opacity_pct: ui.get_wm_opacity().round().clamp(10.0, 100.0) as u64,
                        size_pct: ui.get_wm_size().round().clamp(50.0, 200.0) as u64,
                        use_safe_zone: ui.get_wm_safe_zone(),
                        platform_badge: ui.get_platform_badge(),
                    },
                },
                export_caption: ui.get_export_caption(),
                export_md: ui.get_export_md(),
                export_json: ui.get_export_json(),
            };

            let flag = Arc::new(AtomicBool::new(false));
            *cancel_flag.borrow_mut() = Some(flag.clone());
            ui.set_running(true);
            ui.set_done_count(0);
            ui.set_failed_count(0);
            ui.set_progress_frac(0.0);
            ui.set_status_pill("Running".into());
            ui.set_status_kind(1);
            ui.set_status_msg("Starting batch...".into());

            let total = paths.len();
            let ps = (*platforms).clone();
            let ts = (*templates).clone();
            let weak_thread = weak.clone();
            let queue_arc = queue.clone();
            let out_arc = last_out_dir.clone();
            let _ = (queue_arc, out_arc); // updated on UI event loop via weak upgrades

            // Thread-safe clones of queue paths only; mutate Rc state cleanly inside event loop.
            let q_sync = queue.clone();
            let out_sync = last_out_dir.clone();
            let flag_sync = cancel_flag.clone();
            // Send updates through slint::invoke_from_event_loop with indices & outcomes!
            struct LoopHandles {
                queue: Rc<RefCell<Vec<QueueEntry>>>,
                last_out: Rc<RefCell<Option<PathBuf>>>,
                cancel: Rc<RefCell<Option<Arc<AtomicBool>>>>,
            }
            thread_local! {
                static HANDLES: RefCell<Option<LoopHandles>> = const { RefCell::new(None) };
            }
            HANDLES.with(|h| {
                *h.borrow_mut() = Some(LoopHandles {
                    queue: q_sync,
                    last_out: out_sync,
                    cancel: flag_sync,
                });
            });

            std::thread::spawn(move || {
                let mut done = 0usize;
                let mut failed = 0usize;
                let mut was_cancelled = false;

                for (idx, path) in paths.iter().enumerate() {
                    if flag.load(Ordering::Relaxed) {
                        was_cancelled = true;
                        break;
                    }
                    let fname = path
                        .file_name()
                        .map(|s| s.to_string_lossy().into_owned())
                        .unwrap_or_default();
                    let w1 = weak_thread.clone();
                    let _ = w1.upgrade_in_event_loop(move |ui| {
                        HANDLES.with(|h| {
                            if let Some(ref lh) = *h.borrow() {
                                let mut q = lh.queue.borrow_mut();
                                if let Some(e) = q.get_mut(idx) {
                                    e.status = "Running".into();
                                    e.kind = 1;
                                }
                                push_queue_model(&ui, &q);
                            }
                        });
                        ui.set_status_msg(format!("Processing {}/{}: {fname}", idx + 1, total).into());
                        ui.set_status_pill(format!("{}/{}", idx + 1, total).into());
                        ui.set_status_kind(1);
                    });

                    let res = run_single(path, &cfg, &ps, &ts, &flag);
                    match res {
                        Ok(outcome) => {
                            done += 1;
                            let w2 = weak_thread.clone();
                            let d = done;
                            let f = failed;
                            let _ = w2.upgrade_in_event_loop(move |ui| {
                                HANDLES.with(|h| {
                                    if let Some(ref lh) = *h.borrow() {
                                        let mut q = lh.queue.borrow_mut();
                                        if let Some(e) = q.get_mut(idx) {
                                            e.status = "Done".into();
                                            e.detail = outcome.summary;
                                            e.kind = 2;
                                        }
                                        push_queue_model(&ui, &q);
                                        *lh.last_out.borrow_mut() = Some(outcome.out_dir);
                                    }
                                });
                                ui.set_has_output(true);
                                ui.set_done_count(d as i32);
                                ui.set_failed_count(f as i32);
                                ui.set_progress_frac((d + f) as f32 / total as f32);
                                if !outcome.caption_preview.is_empty() {
                                    ui.set_caption_char_count(outcome.caption_preview.chars().count() as i32);
                                    ui.set_caption_preview(outcome.caption_preview.into());
                                    ui.set_caption_truncated(outcome.caption_truncated);
                                }
                            });
                        }
                        Err(err) if err == "Cancelled" => {
                            was_cancelled = true;
                            let w2 = weak_thread.clone();
                            let _ = w2.upgrade_in_event_loop(move |ui| {
                                HANDLES.with(|h| {
                                    if let Some(ref lh) = *h.borrow() {
                                        let mut q = lh.queue.borrow_mut();
                                        for e in q.iter_mut().skip(idx) {
                                            if e.kind <= 1 {
                                                e.status = "Stopped".into();
                                                e.kind = 4;
                                            }
                                        }
                                        push_queue_model(&ui, &q);
                                    }
                                });
                            });
                            break;
                        }
                        Err(err) => {
                            failed += 1;
                            let w2 = weak_thread.clone();
                            let d = done;
                            let f = failed;
                            let _ = w2.upgrade_in_event_loop(move |ui| {
                                HANDLES.with(|h| {
                                    if let Some(ref lh) = *h.borrow() {
                                        let mut q = lh.queue.borrow_mut();
                                        if let Some(e) = q.get_mut(idx) {
                                            e.status = "Failed".into();
                                            e.detail = err;
                                            e.kind = 3;
                                        }
                                        push_queue_model(&ui, &q);
                                    }
                                });
                                ui.set_done_count(d as i32);
                                ui.set_failed_count(f as i32);
                                ui.set_progress_frac((d + f) as f32 / total as f32);
                            });
                        }
                    }
                }

                let w_end = weak_thread.clone();
                let _ = w_end.upgrade_in_event_loop(move |ui| {
                    HANDLES.with(|h| {
                        if let Some(ref lh) = *h.borrow() {
                            if was_cancelled {
                                let mut q = lh.queue.borrow_mut();
                                for e in q.iter_mut() {
                                    if e.kind == 0 {
                                        e.status = "Stopped".into();
                                        e.kind = 4;
                                    }
                                }
                                push_queue_model(&ui, &q);
                            }
                            *lh.cancel.borrow_mut() = None;
                        }
                    });
                    ui.set_running(false);
                    if was_cancelled {
                        ui.set_status_msg(format!("Cancelled ({done} done, {failed} failed).").into());
                        ui.set_status_pill("Cancelled".into());
                        ui.set_status_kind(0);
                    } else if failed == 0 {
                        ui.set_status_msg(format!("Done! {done} video(s) processed.").into());
                        ui.set_status_pill("Done".into());
                        ui.set_status_kind(2);
                    } else {
                        ui.set_status_msg(format!("Finished: {done} done, {failed} failed.").into());
                        ui.set_status_pill("Error".into());
                        ui.set_status_kind(3);
                    }
                });
            });
        });
    }

    ui.run()
}
