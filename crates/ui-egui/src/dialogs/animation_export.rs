//! File ▸ Export as GIF or Video…: the selected photos as one animated GIF or one video. The dialog
//! has the format, the frames in playing order (which photo, for how long), the number of plays
//! and a GIF's size; its choices go to `app.animationExport`, which asks where to write and starts
//! the engine's `animation.export` in the background. The export's row in the activity stack shows
//! its progress and ✕ (the engine owns the row); [`poll`] tells the user how it ended.

use lightcraft_engine::animation::{Canvas, FRAMES_PER_SECOND, Format, PLAYS_MAX, Plays, SECONDS_MAX, SECONDS_MIN, STEPS_MAX, Step};
use lightcraft_engine::animation_export::{ExportSettings, SECONDS_DEFAULT};
use lightcraft_engine::catalog::PhotoId;
use serde_json::{Value, json};

use super::Tokens;
use super::frame::{choices, field};
use crate::LightcraftApp;
use crate::icons::Icon;
use crate::pick::{PickRequest, Picked};
use crate::state::Dialog;

/// `dialog.animationExport`: open the dialog on the selected photos, each shown once in view order.
pub fn open(app: &mut LightcraftApp) -> Result<Value, String> {
    let ids: Vec<u64> = lightcraft_engine::animation_export::selected_in_view_order(&mut app.session).into_iter().map(|id| id.0).collect();
    if ids.is_empty() {
        return Err("select the photos to export as a GIF or video".into());
    }
    app.ui.dialog = Some(Dialog::AnimationExport { settings: ExportSettings::for_group(ids.len()), ids });
    Ok(Value::Null)
}

/// `app.animationExport {format, frames, plays, size?, ids, path?}`: without a path, a save dialog
/// for the format's kind of file asks for one first.
pub fn start(app: &mut LightcraftApp, id: &str, p: &Value) -> Result<Value, String> {
    if app.session.animation_export.as_ref().is_some_and(|r| r.running()) {
        return Err("a GIF or video export is already running".into());
    }
    let mut params = p.clone();
    if p.get("path").and_then(Value::as_str).is_none_or(|x| x.trim().is_empty()) {
        let req = save_request(p.get("format").and_then(|f| serde_json::from_value(f.clone()).ok()).unwrap_or(Format::Gif));
        let paths = match crate::pick::ask(app, id, p, "path", req, |_| None) {
            Picked::Now(paths) => paths,
            Picked::Later => return Ok(Value::Null),
            Picked::Unavailable => return Err("no save dialog on this platform; supply path".into()),
        };
        let Some(path) = paths.into_iter().next() else { return Ok(Value::Null) };
        params["path"] = json!(path);
    }
    let r = app.run("animation.export", params)?;
    app.animation_export_reported = false;
    Ok(r)
}

/// The save dialog for a file of `format`.
fn save_request(format: Format) -> PickRequest {
    match format {
        Format::Gif => PickRequest::save(crate::i18n::tr("Export as GIF"), "GIF", &["gif"], "Animation.gif"),
        Format::Mp4 => PickRequest::save(crate::i18n::tr("Export as Video"), "MP4", &["mp4"], "Story.mp4"),
    }
}

/// "GIF exported: 3 frames", or "Video exported: 24 s".
fn exported(r: &Value) -> String {
    if r["format"] == json!(Format::Mp4) {
        let seconds = r["seconds"].as_f64().unwrap_or(0.0) * r["plays"].as_f64().unwrap_or(1.0);
        return crate::i18n::tr_format!("Video exported: {seconds} s", seconds = rounded(seconds));
    }
    let frames = r["frames"].as_u64().unwrap_or(0);
    crate::i18n::tr_format!("GIF exported: {n} frame{}", crate::i18n::plural_s(frames as usize), n = frames)
}

/// Seconds to the hundredth, for showing.
fn rounded(seconds: f64) -> f64 {
    (seconds * 100.0).round() / 100.0
}

/// Each frame: when the export has ended, say how (once).
pub fn poll(app: &mut LightcraftApp, ctx: &egui::Context) {
    if app.animation_export_reported {
        return;
    }
    let Some(run) = app.session.animation_export.clone() else { return };
    if run.running() {
        return;
    }
    app.animation_export_reported = true;
    let msg = match run.result() {
        Some(Ok(r)) => {
            let mut m = exported(&r);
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

/// File ▸ Export as GIF or Video…: the format, the frames, the plays and a GIF's size; where comes
/// after (a save dialog).
pub(super) fn animation_export_body(app: &mut LightcraftApp, ui: &mut egui::Ui, settings: &mut ExportSettings, ids: &[u64]) {
    let t = Tokens::get(ui.ctx());
    let names: Vec<String> = ids.iter().map(|id| photo_name(app, *id)).collect();
    choices(ui, "Format", "animationExportFormat", &[(Format::Gif, "GIF"), (Format::Mp4, "Story video")], &mut settings.format);
    ui.label(egui::RichText::new(summary(settings, ids.len())).color(t.text_dim));
    frame_rows(ui, &mut settings.frames, &names);
    ui.horizontal(|ui| {
        let full = settings.frames.len() >= STEPS_MAX;
        if ui.add_enabled(!full, egui::Button::new(crate::i18n::tr("Add Frame"))).clicked() {
            add_frame(&mut settings.frames, ids.len());
        }
        every_frame_seconds(ui, &mut settings.frames);
    });
    let note = match settings.format {
        Format::Gif => gif_rows(ui, settings),
        Format::Mp4 => video_rows(ui, settings),
    };
    ui.label(egui::RichText::new(note).color(t.text_dim));
}

/// A GIF's plays and size, and the note under them.
fn gif_rows(ui: &mut egui::Ui, settings: &mut ExportSettings) -> String {
    plays_row(ui, &mut settings.plays);
    choices(ui, "Size", "animationExportSize", &[(480, "480 px"), (800, "800 px"), (1200, "1200 px")], &mut settings.size);
    let note =
        "The GIF takes the shape of the first frame's photo; a photo of another shape is centred on black. Photos are exported with their edits.";
    crate::i18n::tr(note).to_string()
}

/// A video's plays and its one size, and the note under them. A video cannot loop forever, so
/// "forever" becomes one play.
fn video_rows(ui: &mut egui::Ui, settings: &mut ExportSettings) -> String {
    let mut times = match settings.plays {
        Plays::Times(n) => n.get(),
        Plays::Forever => 1,
    };
    let mut changed = false;
    field(ui, "Plays", |ui| changed = plays_count(ui, &mut times).changed());
    if changed {
        // left alone, "forever" stays for the GIF the user may switch back to
        settings.plays = Plays::times(u64::from(times)).unwrap_or(settings.plays);
    }
    let story = Canvas::STORY;
    field(ui, "Size", |ui| {
        ui.label(crate::i18n::tr_format!("{w} × {h} px · {fps} frames a second", w = story.width(), h = story.height(), fps = FRAMES_PER_SECOND));
    });
    let note = "The video is the frame of an Instagram Story, without sound; a photo of another shape is centred on black. It holds every play, and each photo without loss: about 3 MB a frame. Photos are exported with their edits.";
    crate::i18n::tr(note).to_string()
}

fn photo_name(app: &LightcraftApp, id: u64) -> String {
    app.session.catalog.photo(PhotoId(id)).map(|p| p.file_name.clone()).unwrap_or_default()
}

/// "N photos · M frames · one play lasts S s", the seconds as the format will time them. A video
/// holds every play, so its whole length follows.
fn summary(settings: &ExportSettings, photos: usize) -> String {
    let frames = settings.frames.len();
    let seconds: f64 = settings.frames.iter().map(|f| settings.format.seconds(f)).sum();
    let one_play = crate::i18n::tr_format!(
        "{n} photo{} · {frames} frame{} · one play lasts {seconds} s",
        crate::i18n::plural_s(photos),
        crate::i18n::plural_s(frames),
        n = photos,
        frames = frames,
        seconds = rounded(seconds)
    );
    if settings.format == Format::Gif {
        return one_play;
    }
    let whole = seconds * settings.format.passes(settings.plays) as f64;
    one_play + &crate::i18n::tr_format!(" · the video lasts {seconds} s", seconds = rounded(whole))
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
        seconds_field(ui, &format!("animationExportSeconds-{i}"), "Seconds on screen", &mut frame.seconds);
        let button = egui::vec2(24.0, 24.0);
        if crate::widgets::icon_button(ui, &format!("animationExportUp-{i}"), Icon::ChevronUp, button, false, i > 0, "Show earlier").clicked() {
            edit = Some(RowEdit::Up(i));
        }
        if crate::widgets::icon_button(ui, &format!("animationExportDown-{i}"), Icon::ChevronDown, button, false, i + 1 < count, "Show later")
            .clicked()
        {
            edit = Some(RowEdit::Down(i));
        }
        if crate::widgets::icon_button(ui, &format!("animationExportRemove-{i}"), Icon::Close, button, false, count > 1, "Remove this frame")
            .clicked()
        {
            edit = Some(RowEdit::Remove(i));
        }
    });
    edit
}

/// Which photo of the group the frame shows.
fn photo_choice(ui: &mut egui::Ui, i: usize, frame: &mut Step, names: &[String]) {
    let label = |photo: usize| format!("{photo}  {}", names.get(photo.wrapping_sub(1)).map_or("", String::as_str));
    let combo = crate::widgets::combo_box(("animationExportPhoto", i)).width(220.0).selected_text(label(frame.photo)).show_ui(ui, |ui| {
        for photo in 1..=names.len() {
            ui.selectable_value(&mut frame.photo, photo, label(photo));
        }
    });
    crate::widgets::name_combo(&combo.response, crate::i18n::tr("Photo"));
    crate::widgets::register(ui, format!("combo:animationExportPhoto-{i}"), combo.response.rect);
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
    if seconds_field(ui, "animationExportEverySeconds", "Seconds on screen for every frame", &mut seconds).changed() {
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
        if crate::widgets::text_button(ui, "animationExportPlays-forever", "Forever", forever).clicked() {
            forever = true;
        }
        if crate::widgets::text_button(ui, "animationExportPlays-times", "Times", !forever).clicked() {
            forever = false;
        }
        if !forever {
            plays_count(ui, &mut times);
        }
    });
    *plays = if forever { Plays::Forever } else { Plays::times(u64::from(times)).unwrap_or(Plays::Forever) };
}

fn plays_count(ui: &mut egui::Ui, times: &mut u16) -> egui::Response {
    let drag = egui::DragValue::new(times).range(1..=PLAYS_MAX);
    let r = crate::widgets::named(ui.add(drag), crate::i18n::tr("Number of plays"));
    crate::widgets::register(ui, "drag:animationExportPlaysCount", r.rect);
    r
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
            seen_row |= h.app.session.activity.list().iter().any(|t| t.kind == "export" && t.label.starts_with("Exporting "));
            if h.app.animation_export_reported && h.app.session.animation_export.is_some() {
                break;
            }
            assert!(Instant::now() < deadline, "export did not finish");
            std::thread::sleep(Duration::from_millis(5));
        }
        let run = h.app.session.animation_export.clone().unwrap();
        let mut r = run.result().unwrap().unwrap();
        r["sawRow"] = json!(seen_row);
        r["toast"] = json!(h.app.ui.toast.as_ref().map(|t| t.0.clone()));
        r
    }

    #[test]
    fn menu_dialog_picker_and_background_animation_export() {
        let dir = std::env::temp_dir().join(format!("lc-ui-gifexp-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let path = dir.join("Trip.gif").to_string_lossy().to_string();
        let (_files, mut app, asked) = app_answering("gifexp", path.clone());
        assert!(crate::menus::ui_enabled(&app, "dialog.animationExport"));
        app.run("dialog.animationExport", json!({})).unwrap();
        let Some(Dialog::AnimationExport { settings, ids }) = app.ui.dialog.as_mut() else { panic!("no export dialog") };
        assert_eq!(ids.len(), 3);
        assert_eq!(settings.frames, [1, 2, 3].map(|photo| Step { photo, seconds: 1.0 }), "every selected photo once, in order");
        assert_eq!((settings.format, settings.plays, settings.size), (Format::Gif, Plays::Forever, 800));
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
    fn the_dialog_exports_a_story_video_when_that_format_is_chosen() {
        let dir = std::env::temp_dir().join(format!("lc-ui-videoexp-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let path = dir.join("Story.mp4").to_string_lossy().to_string();
        let (_files, mut app, asked) = app_answering("videoexp", path.clone());
        app.run("dialog.animationExport", json!({})).unwrap();
        let Some(Dialog::AnimationExport { settings, .. }) = app.ui.dialog.as_mut() else { panic!("no export dialog") };
        settings.format = Format::Mp4;
        settings.frames = vec![Step { photo: 2, seconds: 0.2 }, Step { photo: 1, seconds: 0.1 }];
        settings.plays = Plays::times(2).unwrap();
        let mut h = crate::headless::Headless::new(app, [1000.0, 800.0], 1.0);
        h.step();
        h.step();
        let on_screen = |id: &str| crate::control::widget_rect(&h.app, id).is_some();
        assert_eq!(["button:animationExportFormat-1", "drag:animationExportPlaysCount"].map(on_screen), [true, true]);
        assert!(!on_screen("button:animationExportSize-0") && !on_screen("button:animationExportPlays-forever"), "a video has one size and an end");
        let r = run_dialog(&mut h);
        let req = asked.lock().unwrap();
        assert_eq!(req[0].filter.as_ref().unwrap().1, &["mp4"]);
        assert_eq!((r["format"].as_str(), r["width"].as_u64(), r["height"].as_u64()), (Some("mp4"), Some(1080), Some(1920)), "{r}");
        assert_eq!((r["frames"].as_u64(), r["plays"].as_u64()), (Some(2), Some(2)), "{r}");
        assert!(r["sawRow"].as_bool().unwrap(), "the export showed in the activity stack");
        assert_eq!(std::fs::read(&path).unwrap()[4..8], *b"ftyp");
        assert!(r["toast"].as_str().unwrap().contains("Video exported: 0.6 s"), "{r}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_summary_times_one_play_and_a_videos_whole_length() {
        let mut settings = ExportSettings::for_group(3);
        settings.frames = vec![Step { photo: 1, seconds: 2.0 }, Step { photo: 3, seconds: 1.0 }, Step { photo: 2, seconds: 5.0 }];
        settings.plays = Plays::times(3).unwrap();
        assert_eq!(summary(&settings, 3), "3 photos · 3 frames · one play lasts 8 s");
        settings.format = Format::Mp4;
        assert_eq!(summary(&settings, 3), "3 photos · 3 frames · one play lasts 8 s · the video lasts 24 s");
        settings.plays = Plays::Forever;
        assert_eq!(summary(&settings, 3), "3 photos · 3 frames · one play lasts 8 s · the video lasts 8 s", "forever is one play");
    }

    #[test]
    fn a_video_takes_no_size_and_a_gif_does() {
        let mut settings = ExportSettings::for_group(2);
        assert_eq!(settings.params()["size"], 800);
        settings.format = Format::Mp4;
        assert_eq!(settings.params(), json!({"format": "mp4", "frames": settings.frames, "plays": "forever"}));
    }

    #[test]
    fn the_dialog_needs_a_selection() {
        let (_files, mut app, _) = app_answering("gifexp-none", String::new());
        app.session.selection.ids.clear();
        app.session.selection.active = None;
        assert!(!crate::menus::ui_enabled(&app, "dialog.animationExport"));
        assert!(app.run("dialog.animationExport", json!({})).is_err());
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
