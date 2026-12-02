//! `animation.export`: a group of photos as an animated GIF or a video, in a chosen order, each for
//! its own time, played a chosen number of times, in the background ([`crate::animation_export`]);
//! `animation.exportStatus` reads how it is going.

use std::sync::Arc;
use std::sync::atomic::AtomicBool;

use serde_json::{Value, json};

use super::{CommandSpec, always, bad, cmd};
use crate::slideshow_export::ExportRun;
use crate::{Result, Session};

/// `animation.export`: prepare on this thread, run on a worker (or here with `wait`).
fn export(s: &mut Session, p: &Value) -> Result<Value> {
    const C: &str = "animation.export";
    if cfg!(target_arch = "wasm32") {
        return Err(bad(C, "exporting a GIF or video needs the desktop app or lightcraft-cli"));
    }
    if s.animation_export.as_ref().is_some_and(|r| r.running()) {
        return Err(bad(C, "a GIF or video export is already running (activity.cancel stops it)"));
    }
    let prepared = crate::animation_export::prepare(s, p).map_err(|e| bad(C, e))?;
    let wait = p.get("wait").and_then(Value::as_bool).unwrap_or(false);
    let cancel = Arc::new(AtomicBool::new(false));
    let label = format!("Exporting {}", prepared.noun());
    let task = s.activity.start("export", &label, crate::activity::Cancel::Flag(cancel.clone()));
    let total = prepared.total();
    task.progress(0, total);
    task.detail(&prepared.path);
    let run = Arc::new(ExportRun {
        task_id: task.id(),
        format: prepared.format().extension().into(),
        path: prepared.path.clone(),
        total: total.into(),
        cancel,
        ..Default::default()
    });
    s.animation_export = Some(run.clone());
    let started = json!({
        "taskId": task.id(),
        "background": !wait,
        "format": prepared.format(),
        "path": prepared.path,
        "frames": prepared.frames(),
        "seconds": prepared.seconds(),
        "plays": prepared.plays(),
        "total": total,
        "width": prepared.width(),
        "height": prepared.height(),
        "warnings": prepared.warnings(),
    });
    if wait {
        crate::animation_export::run_to_end(prepared, &run, &task);
        drop(task);
        return match run.result() {
            Some(Ok(v)) => Ok(v),
            Some(Err(e)) => Err(bad(C, e)),
            None => Err(bad(C, "the export did not finish")),
        };
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        // the row goes when the worker ends, however it ends
        let r = run.clone();
        std::thread::Builder::new()
            .name("lc-animation-export".into())
            .spawn(move || crate::animation_export::run_to_end(prepared, &r, &task))
            .map_err(|e| bad(C, format!("could not start: {e}")))?;
    }
    Ok(started)
}

fn export_status(s: &mut Session, _: &Value) -> Result<Value> {
    Ok(s.animation_export.as_ref().map_or_else(|| json!({"running": false}), |r| r.json()))
}

pub fn specs() -> Vec<CommandSpec> {
    vec![
        cmd!(
            query "animation.export",
            "Export GIF or Video",
            [],
            None,
            "{path: the file, format?: \"gif\" | \"mp4\" (default: by the path's extension, else gif), sequence?: text, steps `<photo>:<seconds>` then the plays, e.g. \"1:2 3:1 2:5 x3\" = photo 1 for 2 s, photo 3 for 1 s, photo 2 for 5 s, played 3 times (`forever`, or no plays, loops without end) | frames?: [{photo, seconds}] with plays?: 1–65535 | \"forever\" (default forever) | seconds?: with neither, every photo once in order for this long (default 1), size?: a GIF's long side in pixels (16–4096, default 800; not for mp4), ids?: photo ids (default the selected photos, in view order), wait?: bool (run here and reply with the result)} — photos are numbered from 1 by their position in ids / the selection; a photo may be shown several times or not at all; a step lasts 0.02–600 s; plays count the first one (3 = three plays). gif: 256 colours a frame, the shape of the first photo shown, and the viewer repeats the plays, then stops on the last frame. mp4: H.264 video without sound at 1080 × 1920 (an Instagram Story) and 30 frames a second, every photo stored without loss; it holds every play (forever = one play), a step lasts whole frames, and it is at most 3600 s and 4 GB (about 3 MB a step). A photo of another shape is centred on black; photos are rendered with their edits. Runs in the background with a row in the activity stack (activity.cancel {id: taskId} stops it; nothing is left behind: the file is written as .part and renamed when complete); a photo that can't be rendered is skipped with a warning → {taskId, background, format, path, frames (steps in one play), seconds (one play), plays, total (steps written), width, height, warnings}; with wait: the result (animation.exportStatus)",
            always,
            export
        ),
        cmd!(
            query "animation.exportStatus",
            "GIF or Video Export Status",
            [],
            None,
            "{} → the last GIF or video export: {taskId, format, path, running, done, total (steps written), cancelled, result?: {format, path, width, height, frames, skipped, plays, seconds, bytes, warnings}, error?} | {running: false} when there was none",
            always,
            export_status
        ),
    ]
}
