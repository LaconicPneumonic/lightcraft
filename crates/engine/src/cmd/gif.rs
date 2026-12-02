//! `gif.export`: a group of photos as an animated GIF, in a chosen order, each for its own time,
//! played a chosen number of times, in the background ([`crate::gif_export`]);
//! `gif.exportStatus` reads how it is going.

use std::sync::Arc;
use std::sync::atomic::AtomicBool;

use serde_json::{Value, json};

use super::{CommandSpec, always, bad, cmd};
use crate::slideshow_export::ExportRun;
use crate::{Result, Session};

/// `gif.export`: prepare on this thread, run on a worker (or here with `wait`).
fn export(s: &mut Session, p: &Value) -> Result<Value> {
    const C: &str = "gif.export";
    if cfg!(target_arch = "wasm32") {
        return Err(bad(C, "GIF export needs the desktop app or lightcraft-cli"));
    }
    if s.gif_export.as_ref().is_some_and(|r| r.running()) {
        return Err(bad(C, "a GIF export is already running (activity.cancel stops it)"));
    }
    let prepared = crate::gif_export::prepare(s, p).map_err(|e| bad(C, e))?;
    let wait = p.get("wait").and_then(Value::as_bool).unwrap_or(false);
    let cancel = Arc::new(AtomicBool::new(false));
    let task = s.activity.start("export", "Exporting GIF", crate::activity::Cancel::Flag(cancel.clone()));
    let total = prepared.total();
    task.progress(0, total);
    task.detail(&prepared.path);
    let run = Arc::new(ExportRun {
        task_id: task.id(),
        format: "gif".into(),
        path: prepared.path.clone(),
        total: total.into(),
        cancel,
        ..Default::default()
    });
    s.gif_export = Some(run.clone());
    let started = json!({
        "taskId": task.id(),
        "background": !wait,
        "format": "gif",
        "path": prepared.path,
        "frames": total,
        "seconds": prepared.seconds(),
        "plays": prepared.plays(),
        "total": total,
        "width": prepared.width(),
        "height": prepared.height(),
        "warnings": prepared.warnings(),
    });
    if wait {
        crate::gif_export::run_to_end(prepared, &run, &task);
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
            .name("lc-gif-export".into())
            .spawn(move || crate::gif_export::run_to_end(prepared, &r, &task))
            .map_err(|e| bad(C, format!("could not start: {e}")))?;
    }
    Ok(started)
}

fn export_status(s: &mut Session, _: &Value) -> Result<Value> {
    Ok(s.gif_export.as_ref().map_or_else(|| json!({"running": false}), |r| r.json()))
}

pub fn specs() -> Vec<CommandSpec> {
    vec![
        cmd!(
            query "gif.export",
            "Export GIF",
            [],
            None,
            "{path: the .gif file, sequence?: text, steps `<photo>:<seconds>` then the plays, e.g. \"1:2 3:1 2:5 x3\" = photo 1 for 2 s, photo 3 for 1 s, photo 2 for 5 s, played 3 times (`forever`, or no plays, loops without end) | frames?: [{photo, seconds}] with plays?: 1–65535 | \"forever\" (default forever) | seconds?: with neither, every photo once in order for this long (default 1), size?: the long side in pixels (16–4096, default 800), ids?: photo ids (default the selected photos, in view order), wait?: bool (run here and reply with the result)} — photos are numbered from 1 by their position in ids / the selection; a photo may be shown several times or not at all; a step lasts 0.02–600 s; plays count the first one (3 = three plays, then it stops on the last frame). The GIF has the shape of the first photo shown, others are centred on black; photos are rendered with their edits. Runs in the background with a row in the activity stack (activity.cancel {id: taskId} stops it; nothing is left behind: the file is written as .part and renamed when complete); a photo that can't be rendered is skipped with a warning → {taskId, background, format, path, frames, seconds (one play), plays, total, width, height, warnings}; with wait: the result (gif.exportStatus)",
            always,
            export
        ),
        cmd!(
            query "gif.exportStatus",
            "GIF Export Status",
            [],
            None,
            "{} → the last GIF export: {taskId, format, path, running, done, total (steps), cancelled, result?: {format, path, width, height, frames, skipped, plays, seconds, bytes, warnings}, error?} | {running: false} when there was none",
            always,
            export_status
        ),
    ]
}
