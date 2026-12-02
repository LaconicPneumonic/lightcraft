//! `gif.export`: the order, time per photo and plays of the GIF it writes, validation, the
//! activity row, cancel, photos that can't be rendered and paths it must not write.

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use lightcraft_catalog::{Op, Photo, PhotoId, Source};
use serde_json::{Value, json};

use crate::Session;

/// A scratch folder that goes away with the test, however it ends.
struct Scratch(PathBuf);

impl Scratch {
    fn new(tag: &str) -> Scratch {
        let dir = std::env::temp_dir().join(format!("lc-gifexp-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        Scratch(dir)
    }
    fn path(&self, rel: &str) -> String {
        self.0.join(rel).to_string_lossy().to_string()
    }
    fn files(&self) -> Vec<String> {
        let mut v: Vec<String> = std::fs::read_dir(&self.0).unwrap().flatten().map(|e| e.file_name().to_string_lossy().to_string()).collect();
        v.sort();
        v
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// A demo session and its first `n` photos as ids.
fn session(n: usize) -> (Session, Vec<u64>) {
    let s = Session::with_demo();
    let ids = s.catalog.photos().take(n).map(|p| p.id.0).collect();
    (s, ids)
}

fn export(s: &mut Session, p: Value) -> Value {
    let mut p = p;
    p["wait"] = json!(true);
    s.execute("gif.export", &p).unwrap_or_else(|e| panic!("{p}: {e}"))
}

/// What a GIF file plays: its size, each frame's pixels and delay, and its loop count.
struct Played {
    width: u16,
    height: u16,
    frames: Vec<(Vec<u8>, u16)>,
    /// The NETSCAPE2.0 loop count: `None` plays once, 0 forever, n repeats n times after the first.
    loops: Option<u16>,
}

fn played(path: &str) -> Played {
    let file = std::fs::read(path).unwrap();
    let loops = file.windows(11).position(|w| w == b"NETSCAPE2.0").map(|at| u16::from_le_bytes([file[at + 13], file[at + 14]]));
    let mut options = gif::DecodeOptions::new();
    options.set_color_output(gif::ColorOutput::RGBA);
    let mut decoder = options.read_info(file.as_slice()).unwrap();
    let (width, height) = (decoder.width(), decoder.height());
    let mut frames = Vec::new();
    while let Some(f) = decoder.read_next_frame().unwrap() {
        frames.push((f.buffer.to_vec(), f.delay));
    }
    Played { width, height, frames, loops }
}

fn delays(p: &Played) -> Vec<u16> {
    p.frames.iter().map(|f| f.1).collect()
}

#[test]
fn every_parameter_is_checked() {
    let (mut s, ids) = session(3);
    for p in [
        json!({"ids": ids}),
        json!({"path": "  ", "ids": ids}),
        json!({"path": "x.gif", "ids": ids, "colour": "red"}),
        json!({"path": "x.gif", "ids": ids, "wait": "yes"}),
        json!({"path": "x.gif", "ids": ids, "size": 8}),
        json!({"path": "x.gif", "ids": ids, "size": 100_000}),
        json!({"path": "x.gif", "ids": ids, "size": "big"}),
        json!({"path": "x.gif", "ids": ids, "size": 320.5}),
        json!({"path": "x.gif", "ids": "all"}),
        json!({"path": "x.gif", "ids": ["one"]}),
        json!({"path": "x.gif", "ids": []}),
        json!({"path": "x.gif", "ids": ids, "sequence": 3}),
        json!({"path": "x.gif", "ids": ids, "sequence": ""}),
        json!({"path": "x.gif", "ids": ids, "sequence": "1:1 two"}),
        json!({"path": "x.gif", "ids": ids, "sequence": "4:1"}),
        json!({"path": "x.gif", "ids": ids, "sequence": "1:0"}),
        json!({"path": "x.gif", "ids": ids, "sequence": "1:1 x0"}),
        json!({"path": "x.gif", "ids": ids, "sequence": "1:1", "plays": 2}),
        json!({"path": "x.gif", "ids": ids, "sequence": "1:1", "seconds": 2}),
        json!({"path": "x.gif", "ids": ids, "sequence": "1:1", "frames": [{"photo": 1, "seconds": 1}]}),
        json!({"path": "x.gif", "ids": ids, "frames": []}),
        json!({"path": "x.gif", "ids": ids, "frames": "1:1"}),
        json!({"path": "x.gif", "ids": ids, "frames": [{"photo": 1}]}),
        json!({"path": "x.gif", "ids": ids, "frames": [{"photo": "1", "seconds": 1}]}),
        json!({"path": "x.gif", "ids": ids, "frames": [{"photo": 9, "seconds": 1}]}),
        json!({"path": "x.gif", "ids": ids, "frames": [{"photo": 1, "seconds": 1}], "seconds": 2}),
        json!({"path": "x.gif", "ids": ids, "plays": 0}),
        json!({"path": "x.gif", "ids": ids, "plays": 1.5}),
        json!({"path": "x.gif", "ids": ids, "plays": "twice"}),
        json!({"path": "x.gif", "ids": ids, "seconds": "long"}),
        json!({"path": "x.gif", "ids": ids, "seconds": 0}),
        json!({"path": "x.gif", "ids": ids, "seconds": 601}),
    ] {
        let e = s.execute("gif.export", &p);
        assert!(matches!(e, Err(crate::EngineError::BadParams { .. })), "{p} should be refused: {e:?}");
    }
    assert!(s.activity.list().is_empty(), "a refused export starts nothing");
    assert!(s.gif_export.is_none());
}

#[test]
fn the_sequence_sets_the_order_the_time_per_photo_and_the_plays() {
    let dir = Scratch::new("seq");
    let (mut s, ids) = session(3);
    let singles: Vec<Played> = (1..=3)
        .map(|n| {
            let path = dir.path(&format!("single-{n}.gif"));
            export(&mut s, json!({"path": path, "ids": ids, "sequence": format!("{n}:1"), "size": 96}));
            played(&path)
        })
        .collect();
    let path = dir.path("three.gif");
    let r = export(&mut s, json!({"path": path, "ids": ids, "sequence": "1:2 3:1 2:5 x3", "size": 96}));
    assert_eq!(
        (r["frames"].as_u64(), r["skipped"].as_u64(), r["plays"].as_u64(), r["seconds"].as_f64()),
        (Some(3), Some(0), Some(3), Some(8.0)),
        "{r}"
    );
    let gif = played(&path);
    assert_eq!(delays(&gif), [200, 100, 500]);
    assert_eq!(gif.loops, Some(2), "three plays: the first and two repeats");
    assert_eq!(u64::from(gif.width.max(gif.height)), 96);
    assert_eq!((r["width"].as_u64(), r["height"].as_u64()), (Some(u64::from(gif.width)), Some(u64::from(gif.height))));
    // frame by frame it shows photo 1, then photo 3, then photo 2
    for (frame, photo) in gif.frames.iter().zip([1, 3, 2]) {
        assert!(frame.0 == singles[photo - 1].frames[0].0, "a frame does not show photo {photo}");
    }
    assert!(singles[0].frames[0].0 != singles[1].frames[0].0, "the demo photos differ, so the check above means something");
    assert_eq!(r["bytes"].as_u64(), Some(std::fs::metadata(&path).unwrap().len()));
}

#[test]
fn frames_and_plays_say_the_same_as_the_text_form() {
    let dir = Scratch::new("frames");
    let (mut s, ids) = session(3);
    let (text, structured) = (dir.path("text.gif"), dir.path("structured.gif"));
    export(&mut s, json!({"path": text, "ids": ids, "sequence": "2:0.5 1:1.5 2:0.5 x2", "size": 64}));
    let frames = json!([{"photo": 2, "seconds": 0.5}, {"photo": 1, "seconds": 1.5}, {"photo": 2, "seconds": 0.5}]);
    export(&mut s, json!({"path": structured, "ids": ids, "frames": frames, "plays": 2, "size": 64}));
    assert!(std::fs::read(&text).unwrap() == std::fs::read(&structured).unwrap(), "the two forms write the same file");
    assert_eq!(delays(&played(&text)), [50, 150, 50]);
}

#[test]
fn without_a_sequence_every_photo_shows_once_in_order() {
    let dir = Scratch::new("each");
    let (mut s, ids) = session(3);
    let path = dir.path("each.gif");
    let r = export(&mut s, json!({"path": path, "ids": ids, "size": 64}));
    assert_eq!((r["frames"].as_u64(), r["plays"].as_str(), r["seconds"].as_f64()), (Some(3), Some("forever"), Some(3.0)), "{r}");
    let gif = played(&path);
    assert_eq!((delays(&gif), gif.loops), (vec![100, 100, 100], Some(0)));
    // `seconds` and `plays` apply to that default; one play writes no loop count at all
    export(&mut s, json!({"path": path, "ids": ids, "size": 64, "seconds": 0.25, "plays": 1}));
    let gif = played(&path);
    assert_eq!((delays(&gif), gif.loops), (vec![25, 25, 25], None));
}

#[test]
fn without_ids_the_selected_photos_are_exported_in_view_order() {
    let dir = Scratch::new("sel");
    let (mut s, _) = session(0);
    let view = s.visible_cloned();
    let (a, b) = (view[1], view[3]);
    s.selection.ids = vec![b, a];
    s.selection.active = Some(b);
    let (by_selection, by_ids) = (dir.path("selection.gif"), dir.path("ids.gif"));
    export(&mut s, json!({"path": by_selection, "size": 64}));
    export(&mut s, json!({"path": by_ids, "size": 64, "ids": [a.0, b.0]}));
    assert!(std::fs::read(&by_selection).unwrap() == std::fs::read(&by_ids).unwrap(), "photo 1 is the first selected photo in the view");
    s.selection.ids.clear();
    s.selection.active = None;
    let e = s.execute("gif.export", &json!({"path": dir.path("none.gif")})).unwrap_err();
    assert!(e.to_string().contains("no photos selected"), "{e}");
}

fn wait_for(s: &Session) -> Value {
    let deadline = Instant::now() + Duration::from_secs(120);
    loop {
        let run = s.gif_export.clone().unwrap();
        if !run.running() {
            return run.json();
        }
        assert!(Instant::now() < deadline, "export did not finish");
        std::thread::sleep(Duration::from_millis(10));
    }
}

#[test]
fn background_export_has_an_activity_row_and_reports_its_result() {
    let dir = Scratch::new("bg");
    let (mut s, ids) = session(4);
    let path = dir.path("bg.gif");
    let r = s.execute("gif.export", &json!({"path": path, "size": 96, "ids": ids, "sequence": "1:1 2:1 3:1 4:1 1:1"})).unwrap();
    assert_eq!((r["background"].as_bool(), r["frames"].as_u64(), r["total"].as_u64()), (Some(true), Some(5), Some(5)), "{r}");
    let rows = s.activity.list();
    let row = rows.iter().find(|t| t.id == r["taskId"].as_u64().unwrap()).expect("a row in the activity stack");
    assert_eq!((row.kind, row.label.as_str(), row.total), ("export", "Exporting GIF", 5));
    assert!(row.cancellable);
    assert!(s.execute("gif.export", &json!({"path": dir.path("other.gif"), "ids": ids})).is_err(), "one at a time");
    let status = wait_for(&s);
    assert_eq!(status["result"]["frames"], 5, "{status}");
    assert_eq!(status["done"], 5);
    assert!(s.activity.list().is_empty(), "the row goes when the export ends");
    assert_eq!(s.execute("gif.exportStatus", &json!({})).unwrap()["result"]["path"], json!(path));
    assert!(Path::new(&path).exists());
}

#[test]
fn cancel_leaves_no_file_behind() {
    let dir = Scratch::new("cancel");
    let (mut s, ids) = session(12);
    let path = dir.path("c.gif");
    let r = s.execute("gif.export", &json!({"path": path, "ids": ids, "size": 1200})).unwrap();
    s.execute("activity.cancel", &json!({"id": r["taskId"]})).unwrap();
    let status = wait_for(&s);
    assert!(status["error"].as_str().is_some_and(|e| e.contains("cancelled")), "{status}");
    assert!(status["cancelled"].as_bool().unwrap());
    assert!(dir.files().is_empty(), "no file and no part file: {:?}", dir.files());
    assert!(s.activity.list().is_empty());
}

/// Add a photo whose file is `path` to the library.
fn add_file_photo(s: &mut Session, path: &str, name: &str) -> PhotoId {
    let id = s.catalog.alloc_photo_id();
    let photo = Photo::new(id, Source::File { path: path.to_string() }, name, "JPEG", 60, 40, "2026-01-01T10:00:00");
    s.catalog.apply(Op::AddPhoto { photo: Box::new(photo) }).unwrap();
    id
}

#[test]
fn a_photo_that_cannot_render_is_skipped_with_a_warning() {
    let dir = Scratch::new("skip");
    let (mut s, mut ids) = session(2);
    let gone = add_file_photo(&mut s, &dir.path("gone.jpg"), "gone.jpg");
    ids.insert(1, gone.0);
    let path = dir.path("s.gif");
    let r = export(&mut s, json!({"path": path, "size": 64, "ids": ids, "sequence": "1:1 2:4 3:1 2:4"}));
    assert_eq!((r["frames"].as_u64(), r["skipped"].as_u64(), r["seconds"].as_f64()), (Some(2), Some(1), Some(2.0)), "{r}");
    assert_eq!(r["warnings"].as_array().map(Vec::len), Some(1), "the photo is named once, however often it was to show: {r}");
    assert!(r["warnings"][0].as_str().unwrap().contains("gone.jpg"), "{r}");
    assert_eq!(delays(&played(&path)), [100, 100]);
    // a photo that is not in the library at all is skipped the same way
    let r = export(&mut s, json!({"path": path, "size": 64, "ids": [ids[0], 999_999_999u64]}));
    assert_eq!((r["frames"].as_u64(), r["skipped"].as_u64()), (Some(1), Some(1)), "{r}");
    // only the broken photo: nothing to write, and nothing written
    let e = s.execute("gif.export", &json!({"path": dir.path("none.gif"), "ids": [gone.0], "wait": true})).unwrap_err();
    assert!(e.to_string().contains("none of the photos"), "{e}");
    assert_eq!(dir.files(), ["s.gif"]);
    assert!(s.activity.list().is_empty());
}

#[test]
fn an_original_or_a_folder_is_never_written_over() {
    let dir = Scratch::new("guard");
    let (mut s, ids) = session(2);
    let original = dir.path("IMG_1.jpg");
    std::fs::write(&original, b"the original").unwrap();
    add_file_photo(&mut s, &original, "IMG_1.jpg");
    let e = s.execute("gif.export", &json!({"path": original, "size": 64, "ids": ids, "wait": true}));
    assert!(e.is_err(), "a catalogued original is not a place to write");
    assert_eq!(std::fs::read(&original).unwrap(), b"the original");
    std::fs::create_dir_all(dir.path("taken.gif")).unwrap();
    let e = s.execute("gif.export", &json!({"path": dir.path("taken.gif"), "size": 64, "ids": ids, "wait": true}));
    assert!(e.is_err(), "a folder where the file should go");
    assert_eq!(dir.files(), ["IMG_1.jpg", "taken.gif"]);
    assert!(s.activity.list().is_empty());
}
