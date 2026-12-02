//! File ▸ Export as GIF…: the selected photos as one animated GIF. The dialog lists the frames in
//! playing order (which photo, for how long), the number of plays and the size; its choices go to
//! `app.gifExport`, which asks where to write and starts the engine's `gif.export` in the
//! background. The export's row in the activity stack shows its progress and ✕ (the engine owns
//! the row); [`poll`] tells the user how it ended.

use lightcraft_engine::catalog::PhotoId;
use lightcraft_engine::gif::{PLAYS_MAX, Plays, SECONDS_MAX, SECONDS_MIN, STEPS_MAX, Step};
use lightcraft_engine::gif_export::{ExportSettings, SECONDS_DEFAULT};
use serde_json::{Value, json};

use super::Tokens;
use super::frame::{choices, field};
use crate::LightcraftApp;
use crate::icons::Icon;
use crate::pick::{PickRequest, Picked};
use crate::state::Dialog;

/// `dialog.gifExport`: open the dialog on the selected photos, each shown once in view order.
pub fn open(app: &mut LightcraftApp) -> Result<Value, String> {
    let ids: Vec<u64> = lightcraft_engine::gif_export::selected_in_view_order(&mut app.session).into_iter().map(|id| id.0).collect();
    if ids.is_empty() {
        return Err("select the photos to export as a GIF".into());
    }
    app.ui.dialog = Some(Dialog::GifExport { settings: ExportSettings::for_group(ids.len()), ids });
    Ok(Value::Null)
}

/// `app.gifExport {frames, plays, size, ids, path?}`: without a path, a save dialog asks for one first.
pub fn start(app: &mut LightcraftApp, id: &str, p: &Value) -> Result<Value, String> {
    if app.session.gif_export.as_ref().is_some_and(|r| r.running()) {
        return Err("a GIF export is already running".into());
    }
    let mut params = p.clone();
    if p.get("path").and_then(Value::as_str).is_none_or(|x| x.trim().is_empty()) {
        let req = PickRequest::save(crate::i18n::tr("Export as GIF"), "GIF", &["gif"], "Animation.gif");
        let paths = match crate::pick::ask(app, id, p, "path", req, |_| None) {
            Picked::Now(paths) => paths,
            Picked::Later => return Ok(Value::Null),
            Picked::Unavailable => return Err("no save dialog on this platform; supply path".into()),
        };
        let Some(path) = paths.into_iter().next() else { return Ok(Value::Null) };
        params["path"] = json!(path);
    }
    let r = app.run("gif.export", params)?;
    app.gif_export_reported = false;
    Ok(r)
}

/// Each frame: when the export has ended, say how (once).
pub fn poll(app: &mut LightcraftApp, ctx: &egui::Context) {
    if app.gif_export_reported {
        return;
    }
    let Some(run) = app.session.gif_export.clone() else { return };
    if run.running() {
        return;
    }
    app.gif_export_reported = true;
    let msg = match run.result() {
        Some(Ok(r)) => {
            let frames = r["frames"].as_u64().unwrap_or(0);
            let mut m = crate::i18n::tr_format!("GIF exported: {n} frame{}", crate::i18n::plural_s(frames as usize), n = frames);
            if let Some(n) = r["skipped"].as_u64().filter(|n| *n > 0) {
                m += &crate::i18n::tr_format!(" · {n} skipped (could not be rendered)", n = n);
            }
            m
        }
        Some(Err(e)) => e,
        None => crate::i18n::tr("Export stopped unexpectedly").to_string(),
    };
    app.toast(ctx, msg);
}

/// What a click in a frame's row asks for.
enum RowEdit {
    Up(usize),
    Down(usize),
    Remove(usize),
}

impl RowEdit {
    fn apply(self, frames: &mut Vec<Step>) {
        match self {
            RowEdit::Up(i) if i > 0 && i < frames.len() => frames.swap(i - 1, i),
            RowEdit::Down(i) if i + 1 < frames.len() => frames.swap(i, i + 1),
            RowEdit::Remove(i) if i < frames.len() && frames.len() > 1 => drop(frames.remove(i)),
            _ => {}
        }
    }
}

/// File ▸ Export as GIF…: the frames, the plays and the size; where comes after (a save dialog).
pub(super) fn gif_export_body(app: &mut LightcraftApp, ui: &mut egui::Ui, settings: &mut ExportSettings, ids: &[u64]) {
    let t = Tokens::get(ui.ctx());
    let names: Vec<String> = ids.iter().map(|id| photo_name(app, *id)).collect();
    ui.label(egui::RichText::new(summary(settings, ids.len())).color(t.text_dim));
    frame_rows(ui, &mut settings.frames, &names);
    ui.horizontal(|ui| {
        let full = settings.frames.len() >= STEPS_MAX;
        if ui.add_enabled(!full, egui::Button::new(crate::i18n::tr("Add Frame"))).clicked() {
            add_frame(&mut settings.frames, ids.len());
        }
        every_frame_seconds(ui, &mut settings.frames);
    });
    plays_row(ui, &mut settings.plays);
    choices(ui, "Size", "gifExportSize", &[(480, "480 px"), (800, "800 px"), (1200, "1200 px")], &mut settings.size);
    let note =
        "The GIF takes the shape of the first frame's photo; a photo of another shape is centred on black. Photos are exported with their edits.";
    ui.label(egui::RichText::new(crate::i18n::tr(note)).color(t.text_dim));
}

fn photo_name(app: &LightcraftApp, id: u64) -> String {
    app.session.catalog.photo(PhotoId(id)).map(|p| p.file_name.clone()).unwrap_or_default()
}

/// "N photos · M frames · one play lasts S s".
fn summary(settings: &ExportSettings, photos: usize) -> String {
    let frames = settings.frames.len();
    let seconds: f64 = settings.frames.iter().map(|f| f64::from(f.delay()) / 100.0).sum();
    crate::i18n::tr_format!(
        "{n} photo{} · {frames} frame{} · one play lasts {seconds} s",
        crate::i18n::plural_s(photos),
        crate::i18n::plural_s(frames),
        n = photos,
        frames = frames,
        seconds = (seconds * 100.0).round() / 100.0
    )
}

/// The frames in playing order, one row each: its photo, its seconds, and move up / down / remove.
fn frame_rows(ui: &mut egui::Ui, frames: &mut Vec<Step>, names: &[String]) {
    let mut edit = None;
    let count = frames.len();
    egui::ScrollArea::vertical().max_height(super::list_height(ui, 280.0)).auto_shrink([false, true]).show(ui, |ui| {
        for (i, frame) in frames.iter_mut().enumerate() {
            if let Some(e) = frame_row(ui, i, count, frame, names) {
                edit = Some(e);
            }
        }
    });
    if let Some(edit) = edit {
        edit.apply(frames);
    }
}

fn frame_row(ui: &mut egui::Ui, i: usize, count: usize, frame: &mut Step, names: &[String]) -> Option<RowEdit> {
    let mut edit = None;
    ui.horizontal(|ui| {
        ui.add_sized([28.0, 20.0], egui::Label::new(format!("{}.", i + 1)));
        photo_choice(ui, i, frame, names);
        seconds_field(ui, &format!("gifExportSeconds-{i}"), "Seconds on screen", &mut frame.seconds);
        let button = egui::vec2(24.0, 24.0);
        if crate::widgets::icon_button(ui, &format!("gifExportUp-{i}"), Icon::ChevronUp, button, false, i > 0, "Show earlier").clicked() {
            edit = Some(RowEdit::Up(i));
        }
        if crate::widgets::icon_button(ui, &format!("gifExportDown-{i}"), Icon::ChevronDown, button, false, i + 1 < count, "Show later").clicked() {
            edit = Some(RowEdit::Down(i));
        }
        if crate::widgets::icon_button(ui, &format!("gifExportRemove-{i}"), Icon::Close, button, false, count > 1, "Remove this frame").clicked() {
            edit = Some(RowEdit::Remove(i));
        }
    });
    edit
}

/// Which photo of the group the frame shows.
fn photo_choice(ui: &mut egui::Ui, i: usize, frame: &mut Step, names: &[String]) {
    let label = |photo: usize| format!("{photo}  {}", names.get(photo.wrapping_sub(1)).map_or("", String::as_str));
    let combo = crate::widgets::combo_box(("gifExportPhoto", i)).width(220.0).selected_text(label(frame.photo)).show_ui(ui, |ui| {
        for photo in 1..=names.len() {
            ui.selectable_value(&mut frame.photo, photo, label(photo));
        }
    });
    crate::widgets::name_combo(&combo.response, crate::i18n::tr("Photo"));
    crate::widgets::register(ui, format!("combo:gifExportPhoto-{i}"), combo.response.rect);
}

fn seconds_field(ui: &mut egui::Ui, id: &str, name: &str, seconds: &mut f64) -> egui::Response {
    let drag = egui::DragValue::new(seconds).range(SECONDS_MIN..=SECONDS_MAX).speed(0.05).max_decimals(2).suffix(" s");
    let r = crate::widgets::named(ui.add(drag), crate::i18n::tr(name));
    crate::widgets::register(ui, format!("drag:{id}"), r.rect);
    r
}

/// A new last frame: the photo after the last one shown (the first after the group's last), for the
/// last frame's time.
fn add_frame(frames: &mut Vec<Step>, photos: usize) {
    let last = frames.last().copied().unwrap_or(Step { photo: photos, seconds: SECONDS_DEFAULT });
    frames.push(Step { photo: last.photo % photos.max(1) + 1, seconds: last.seconds });
}

/// One field that sets every frame's seconds. It shows the frames' common time, or the first
/// frame's when they differ.
fn every_frame_seconds(ui: &mut egui::Ui, frames: &mut [Step]) {
    let mut seconds = frames.first().map_or(SECONDS_DEFAULT, |f| f.seconds);
    ui.label(crate::i18n::tr("Every frame"));
    if seconds_field(ui, "gifExportEverySeconds", "Seconds on screen for every frame", &mut seconds).changed() {
        frames.iter_mut().for_each(|f| f.seconds = seconds);
    }
}

/// Forever, or a number of plays.
fn plays_row(ui: &mut egui::Ui, plays: &mut Plays) {
    let mut forever = *plays == Plays::Forever;
    let mut times = match plays {
        Plays::Times(n) => n.get(),
        Plays::Forever => 3,
    };
    field(ui, "Plays", |ui| {
        ui.spacing_mut().item_spacing.x = 4.0;
        if crate::widgets::text_button(ui, "gifExportPlays-forever", "Forever", forever).clicked() {
            forever = true;
        }
        if crate::widgets::text_button(ui, "gifExportPlays-times", "Times", !forever).clicked() {
            forever = false;
        }
        if !forever {
            let drag = egui::DragValue::new(&mut times).range(1..=PLAYS_MAX);
            let r = crate::widgets::named(ui.add(drag), crate::i18n::tr("Number of plays"));
            crate::widgets::register(ui, "drag:gifExportPlaysCount", r.rect);
        }
    });
    *plays = if forever { Plays::Forever } else { Plays::times(u64::from(times)).unwrap_or(Plays::Forever) };
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pick::PickKind;
    use crate::tests_fixtures::SyntheticLibrary;
    use std::sync::{Arc, Mutex};
    use std::time::{Duration, Instant};

    /// The app, with three real file-backed photos selected and a picker that answers `answer`
    /// and remembers what it was asked. Keep the returned fixture alive until the app is dropped.
    fn app_answering(tag: &str, answer: String) -> (SyntheticLibrary, LightcraftApp, Arc<Mutex<Vec<PickRequest>>>) {
        let files = SyntheticLibrary::with_photos(tag, 3);
        let asked = Arc::new(Mutex::new(Vec::<PickRequest>::new()));
        let requests = asked.clone();
        let services = crate::Services {
            picker: Some(Box::new(move |req| {
                requests.lock().unwrap().push(req);
                let (tx, rx) = std::sync::mpsc::channel();
                tx.send(vec![answer.clone()]).unwrap();
                Ok(rx)
            })),
            ..Default::default()
        };
        let mut app = files.app();
        app.services = services;
        app.session.selection.ids = app.session.visible_cloned();
        (files, app, asked)
    }

    fn run_dialog(h: &mut crate::headless::Headless) -> Value {
        let dialog = h.app.ui.dialog.take().unwrap();
        crate::panels::dialogs::confirm_dialog(&mut h.app, &dialog).unwrap();
        let deadline = Instant::now() + Duration::from_secs(300);
        let mut seen_row = false;
        loop {
            h.step();
            seen_row |= h.app.session.activity.list().iter().any(|t| t.kind == "export" && t.label == "Exporting GIF");
            if h.app.gif_export_reported && h.app.session.gif_export.is_some() {
                break;
            }
            assert!(Instant::now() < deadline, "export did not finish");
            std::thread::sleep(Duration::from_millis(5));
        }
        let run = h.app.session.gif_export.clone().unwrap();
        let mut r = run.result().unwrap().unwrap();
        r["sawRow"] = json!(seen_row);
        r["toast"] = json!(h.app.ui.toast.as_ref().map(|t| t.0.clone()));
        r
    }

    #[test]
    fn menu_dialog_picker_and_background_gif_export() {
        let dir = std::env::temp_dir().join(format!("lc-ui-gifexp-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let path = dir.join("Trip.gif").to_string_lossy().to_string();
        let (_files, mut app, asked) = app_answering("gifexp", path.clone());
        assert!(crate::menus::ui_enabled(&app, "dialog.gifExport"));
        app.run("dialog.gifExport", json!({})).unwrap();
        let Some(Dialog::GifExport { settings, ids }) = app.ui.dialog.as_mut() else { panic!("no GIF export dialog") };
        assert_eq!(ids.len(), 3);
        assert_eq!(settings.frames, [1, 2, 3].map(|photo| Step { photo, seconds: 1.0 }), "every selected photo once, in order");
        assert_eq!((settings.plays, settings.size), (Plays::Forever, 800));
        // photo 1 for 2 s, photo 3 for 1 s, photo 2 for 5 s, three plays
        settings.frames = vec![Step { photo: 1, seconds: 2.0 }, Step { photo: 3, seconds: 1.0 }, Step { photo: 2, seconds: 5.0 }];
        settings.plays = Plays::times(3).unwrap();
        settings.size = 480;
        let mut h = crate::headless::Headless::new(app, [1000.0, 800.0], 1.0);
        h.step();
        let r = run_dialog(&mut h);
        let req = asked.lock().unwrap();
        assert_eq!(req[0].kind, PickKind::Save);
        assert_eq!(req[0].filter.as_ref().unwrap().1, &["gif"]);
        assert_eq!((r["frames"].as_u64(), r["plays"].as_u64(), r["seconds"].as_f64()), (Some(3), Some(3), Some(8.0)), "{r}");
        assert_eq!(r["width"].as_u64().max(r["height"].as_u64()), Some(480));
        assert!(r["sawRow"].as_bool().unwrap(), "the export showed in the activity stack");
        assert!(std::fs::read(&path).unwrap().starts_with(b"GIF89a"));
        assert!(r["toast"].as_str().unwrap().contains("GIF exported: 3 frames"), "{r}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_dialog_needs_a_selection() {
        let (_files, mut app, _) = app_answering("gifexp-none", String::new());
        app.session.selection.ids.clear();
        app.session.selection.active = None;
        assert!(!crate::menus::ui_enabled(&app, "dialog.gifExport"));
        assert!(app.run("dialog.gifExport", json!({})).is_err());
        assert!(app.ui.dialog.is_none());
    }

    #[test]
    fn row_edits_reorder_remove_and_add_frames() {
        let step = |photo| Step { photo, seconds: 1.0 };
        let mut frames = vec![step(1), step(2), step(3)];
        RowEdit::Down(0).apply(&mut frames);
        assert_eq!(frames, [step(2), step(1), step(3)]);
        RowEdit::Up(2).apply(&mut frames);
        assert_eq!(frames, [step(2), step(3), step(1)]);
        RowEdit::Up(0).apply(&mut frames);
        RowEdit::Down(2).apply(&mut frames);
        RowEdit::Remove(9).apply(&mut frames);
        assert_eq!(frames, [step(2), step(3), step(1)], "edits past either end change nothing");
        RowEdit::Remove(1).apply(&mut frames);
        assert_eq!(frames, [step(2), step(1)]);
        add_frame(&mut frames, 3);
        add_frame(&mut frames, 3);
        add_frame(&mut frames, 3);
        assert_eq!(frames, [step(2), step(1), step(2), step(3), step(1)], "a new frame shows the next photo, wrapping round");
        frames.truncate(1);
        RowEdit::Remove(0).apply(&mut frames);
        assert_eq!(frames.len(), 1, "the last frame stays");
    }
}
