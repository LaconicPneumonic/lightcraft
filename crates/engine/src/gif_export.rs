//! GIF export: a group of photos as one animated GIF, in a chosen order, each for its own time,
//! played a chosen number of times (`gif.export`).
//!
//! The group is the photos `ids` names or, without it, the selected photos in view order; the
//! sequence numbers them from 1. What to show is one of
//!
//! - `sequence`: the text form, `1:2 3:1 2:5 x3` ([`lightcraft_gif::Sequence::parse`]);
//! - `frames` (`[{photo, seconds}]`) and `plays` (a count or `"forever"`): the same, structured;
//! - neither: every photo once, in order, for `seconds` each.
//!
//! The GIF has the shape of the first photo shown, its long side `size` pixels; a photo of another
//! shape is centred on black. Photos are rendered with their edits, in sRGB.
//!
//! [`prepare`] reads the session (cheap: render jobs, no pixels) and [`Prepared::run`] does the
//! work on any thread, with progress and a cancel flag. The file is written as `<file>.part` and
//! renamed when complete, so a cancelled or failed export leaves nothing behind. A photo that
//! can't be rendered (file gone, unreadable) is left out with a warning.
//!
//! The sequence, the colour reduction and the encoder are [`lightcraft_gif`]'s; this module is the
//! session's side of it.

use std::collections::{HashMap, HashSet};
use std::io::BufWriter;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};

use lightcraft_catalog::PhotoId;
use lightcraft_gif::{Canvas, GifError, Plays, SIDE_MAX, Sequence, SequenceError, Step};
use lightcraft_pipeline::{OutputDepth, OutputSpace};
use lightcraft_raster::Rgba8;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};

use crate::Session;
use crate::media::RenderJob;
use crate::originals::OriginalGuard;
use crate::slideshow_export::{ExportRun, PartFile};

/// The GIF's long side, in pixels.
pub const SIZE_MIN: usize = 16;
pub const SIZE_MAX: usize = SIDE_MAX;
pub const SIZE_DEFAULT: usize = 800;
/// Seconds each photo is shown when the call gives no sequence.
pub const SECONDS_DEFAULT: f64 = 1.0;

/// The Export GIF dialog's state, and `gif.export`'s params without `path` and `ids`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExportSettings {
    pub frames: Vec<Step>,
    pub plays: Plays,
    pub size: usize,
}

impl ExportSettings {
    /// A group of `photos` photos, each shown once in order for the default time, forever.
    pub fn for_group(photos: usize) -> ExportSettings {
        let frames = (1..=photos).map(|photo| Step { photo, seconds: SECONDS_DEFAULT }).collect();
        ExportSettings { frames, plays: Plays::Forever, size: SIZE_DEFAULT }
    }
}

/// How the call says what to show.
#[derive(Clone, Debug, PartialEq)]
enum Order {
    Text(String),
    Steps(Vec<Step>, Plays),
    Each { seconds: f64, plays: Plays },
}

impl Order {
    fn sequence(&self, photos: usize) -> Result<Sequence, SequenceError> {
        match self {
            Order::Text(text) => Sequence::parse(text, photos),
            Order::Steps(steps, plays) => Sequence::new(steps.clone(), *plays, photos),
            Order::Each { seconds, plays } => Sequence::each(photos, *seconds, *plays),
        }
    }
}

/// `gif.export`'s params, checked.
#[derive(Clone, Debug, PartialEq)]
pub struct Request {
    pub path: String,
    pub size: usize,
    pub ids: Option<Vec<PhotoId>>,
    order: Order,
}

const KEYS: &str = "path, sequence, frames, plays, seconds, size, ids, wait";

/// The value of `key`, unless it is missing or null.
fn given<'a>(o: &'a Map<String, Value>, key: &str) -> Option<&'a Value> {
    o.get(key).filter(|v| !v.is_null())
}

impl Request {
    pub fn parse(p: &Value) -> Result<Request, String> {
        let o = p.as_object().ok_or("params must be an object")?;
        if let Some(k) = o.keys().find(|k| !KEYS.split(", ").any(|x| x == k.as_str())) {
            return Err(format!("unknown key `{k}` (known: {KEYS})"));
        }
        let path = o.get("path").and_then(Value::as_str).map(str::trim).filter(|x| !x.is_empty()).ok_or("missing `path`")?.to_string();
        if let Some(v) = given(o, "wait").filter(|v| !v.is_boolean()) {
            return Err(format!("`wait` must be true or false, not {v}"));
        }
        Ok(Request { path, size: size_param(o)?, ids: ids_param(o)?, order: order_param(o)? })
    }
}

fn size_param(o: &Map<String, Value>) -> Result<usize, String> {
    let Some(v) = given(o, "size") else { return Ok(SIZE_DEFAULT) };
    v.as_u64()
        .and_then(|n| usize::try_from(n).ok())
        .filter(|n| (SIZE_MIN..=SIZE_MAX).contains(n))
        .ok_or_else(|| format!("`size` must be a whole number of pixels from {SIZE_MIN} to {SIZE_MAX}, not {v}"))
}

fn ids_param(o: &Map<String, Value>) -> Result<Option<Vec<PhotoId>>, String> {
    let Some(v) = given(o, "ids") else { return Ok(None) };
    let ids: Option<Vec<PhotoId>> = v.as_array().and_then(|a| a.iter().map(|id| id.as_u64().map(PhotoId)).collect());
    match ids {
        Some(ids) if !ids.is_empty() => Ok(Some(ids)),
        _ => Err(format!("`ids` must be a list of photo ids (whole numbers) with at least one, not {v}")),
    }
}

fn order_param(o: &Map<String, Value>) -> Result<Order, String> {
    let plays = |o: &Map<String, Value>| match given(o, "plays") {
        Some(v) => serde_json::from_value::<Plays>(v.clone()).map_err(|e| format!("`plays`: {e}")),
        None => Ok(Plays::Forever),
    };
    if let Some(v) = given(o, "sequence") {
        if let Some(k) = ["frames", "plays", "seconds"].into_iter().find(|k| given(o, k).is_some()) {
            return Err(format!("`sequence` already says what `{k}` would: give one or the other"));
        }
        let text = v.as_str().ok_or_else(|| format!("`sequence` must be text such as \"1:2 3:1 2:5 x3\", not {v}"))?;
        return Ok(Order::Text(text.to_string()));
    }
    if let Some(v) = given(o, "frames") {
        if given(o, "seconds").is_some() {
            return Err("`frames` already gives each photo's seconds: leave out `seconds`".into());
        }
        let steps = serde_json::from_value::<Vec<Step>>(v.clone()).map_err(|e| format!("`frames` must be a list of {{photo, seconds}}: {e}"))?;
        return Ok(Order::Steps(steps, plays(o)?));
    }
    let seconds = match given(o, "seconds") {
        Some(v) => v.as_f64().ok_or_else(|| format!("`seconds` must be a number, not {v}"))?,
        None => SECONDS_DEFAULT,
    };
    Ok(Order::Each { seconds, plays: plays(o)? })
}

/// An export ready to run: everything it needs from the session.
pub struct Prepared {
    pub path: String,
    sequence: Sequence,
    canvas: Canvas,
    /// The file name of each photo the sequence shows, by its number.
    names: HashMap<usize, String>,
    /// Its render, or why there is none (the photo is not in the library, or can't be developed).
    jobs: HashMap<usize, Result<Box<RenderJob>, String>>,
    guard: OriginalGuard,
}

/// The photos a call without `ids` exports: the selected ones, in the order the view shows them.
pub fn selected_in_view_order(s: &mut Session) -> Vec<PhotoId> {
    let selected: HashSet<PhotoId> = s.selected().into_iter().collect();
    let in_view: Vec<PhotoId> = s.visible_cloned().into_iter().filter(|id| selected.contains(id)).collect();
    if in_view.is_empty() { s.selected() } else { in_view }
}

/// Read the session: the group, its sequence, the GIF's size and a render job per photo shown.
pub fn prepare(s: &mut Session, p: &Value) -> Result<Prepared, String> {
    let request = Request::parse(p)?;
    let group = match &request.ids {
        Some(ids) => ids.clone(),
        None => selected_in_view_order(s),
    };
    if group.is_empty() {
        return Err("no photos selected: select the photos to export, or name them in `ids`".into());
    }
    let sequence = request.order.sequence(group.len()).map_err(|e| e.to_string())?;
    let id_of = |photo: usize| group.get(photo.wrapping_sub(1)).copied();
    let first = sequence.steps().first().and_then(|step| id_of(step.photo));
    let aspect = first.and_then(|id| s.slide_photo_aspect(id)).unwrap_or(1.5);
    let canvas = Canvas::for_aspect(aspect, request.size).map_err(|e| e.to_string())?;
    let mut names = HashMap::new();
    let mut jobs = HashMap::new();
    for step in sequence.steps() {
        let Some(id) = id_of(step.photo).filter(|_| !jobs.contains_key(&step.photo)) else { continue };
        let name = s.catalog.photo(id).map_or_else(|| format!("photo {}", id.0), |p| p.file_name.clone());
        let job = match s.catalog.photo(id) {
            Some(_) => s.export_job(id, canvas.width().max(8), canvas.height().max(8), OutputSpace::Srgb, OutputDepth::U8).map(Box::new),
            None => Err("not in the library".to_string()),
        };
        names.insert(step.photo, name);
        jobs.insert(step.photo, job);
    }
    if jobs.values().all(Result::is_err) {
        return Err("none of the photos can be exported".into());
    }
    s.check_write_target(&request.path)?;
    Ok(Prepared { path: request.path, sequence, canvas, names, jobs, guard: s.original_guard() })
}

/// Progress: (steps done, steps in all, the photo being worked on).
pub type Progress<'a> = &'a dyn Fn(u64, u64, &str);

impl Prepared {
    /// Steps in the sequence: the units of progress.
    pub fn total(&self) -> u64 {
        self.sequence.steps().len() as u64
    }

    pub fn width(&self) -> usize {
        self.canvas.width()
    }

    pub fn height(&self) -> usize {
        self.canvas.height()
    }

    /// Seconds one play lasts.
    pub fn seconds(&self) -> f64 {
        self.sequence.seconds()
    }

    pub fn plays(&self) -> Plays {
        self.sequence.plays()
    }

    /// Photos that can't be shown, found before any pixel is rendered.
    pub fn warnings(&self) -> Vec<String> {
        let mut failed: Vec<(&usize, &String)> = self.jobs.iter().filter_map(|(photo, job)| job.as_ref().err().map(|e| (photo, e))).collect();
        failed.sort();
        failed.into_iter().map(|(photo, e)| self.warning(*photo, e)).collect()
    }

    fn warning(&self, photo: usize, why: &str) -> String {
        format!("{}: {why}; skipped", self.names.get(&photo).map_or("photo", String::as_str))
    }

    /// Write the GIF. `cancel` is checked before each step.
    pub fn run(mut self, progress: Progress, cancel: &AtomicBool) -> Result<Value, String> {
        let total = self.total();
        let (part, file) = PartFile::new(&PathBuf::from(&self.path))?;
        let mut jobs = std::mem::take(&mut self.jobs);
        let mut render = |photo: usize| -> Result<Rgba8, String> {
            let job = jobs.remove(&photo).ok_or("it was not prepared")??;
            Ok(job.run().rendered?.image)
        };
        let mut keep_going = |step: usize, photo: usize| {
            progress(step as u64, total, self.names.get(&photo).map_or("", String::as_str));
            !cancel.load(Ordering::Relaxed)
        };
        let written = lightcraft_gif::assemble(BufWriter::new(file), &self.sequence, self.canvas, &mut render, &mut keep_going);
        let (out, outcome) = written.map_err(|e| e.to_string())?;
        let file = out.into_inner().map_err(|e| format!("GIF: {}", e.error()))?;
        file.sync_all().map_err(|e| format!("GIF: {e}"))?;
        let bytes = file.metadata().map(|m| m.len()).unwrap_or(0);
        drop(file);
        if cancel.load(Ordering::Relaxed) {
            return Err(GifError::Cancelled.to_string());
        }
        part.commit(&self.guard)?;
        progress(total, total, "");
        let skipped: HashSet<usize> = outcome.skipped.iter().map(|s| s.photo).collect();
        let shown = self.sequence.steps().iter().filter(|step| !skipped.contains(&step.photo));
        Ok(json!({
            "format": "gif",
            "path": self.path,
            "width": self.canvas.width(),
            "height": self.canvas.height(),
            "frames": outcome.frames,
            "skipped": outcome.skipped.len(),
            "plays": self.sequence.plays(),
            "seconds": shown.map(|step| f64::from(step.delay()) / 100.0).sum::<f64>(),
            "bytes": bytes,
            "warnings": outcome.skipped.iter().map(|s| self.warning(s.photo, &s.why)).collect::<Vec<_>>(),
        }))
    }
}

/// Run `prepared` to the end, recording progress and the outcome in `run` (and the row).
pub fn run_to_end(prepared: Prepared, run: &ExportRun, task: &crate::activity::TaskGuard) {
    let handle = task.handle();
    let progress = |done: u64, total: u64, detail: &str| {
        run.done.store(done, Ordering::Relaxed);
        run.total.store(total, Ordering::Relaxed);
        handle.progress(done, total);
        handle.detail(detail);
    };
    // a panic in a renderer or the encoder is an error, never a crash (the part file goes with it)
    let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| prepared.run(&progress, &run.cancel)))
        .unwrap_or_else(|_| Err("GIF export failed unexpectedly".into()));
    *run.result.lock().unwrap_or_else(std::sync::PoisonError::into_inner) = Some(r);
    run.finished.store(true, Ordering::Relaxed);
}
