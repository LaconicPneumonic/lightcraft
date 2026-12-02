//! A whole GIF from a sequence and a way to render its photos.

use std::collections::HashMap;
use std::io::Write;

use lightcraft_raster::Rgba8;

use crate::{Canvas, GifError, GifWriter, Indexed, Sequence, quantize};

/// A photo left out of the GIF, and why.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Skipped {
    /// The photo's position in the group, from 1.
    pub photo: usize,
    pub why: String,
}

/// What [`assemble`] wrote.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Outcome {
    /// Frames in the file: the steps whose photo could be rendered.
    pub frames: usize,
    /// Photos that could not be rendered, each named once, in the order they were first needed.
    pub skipped: Vec<Skipped>,
}

/// Write `sequence` to `out` as an animated GIF on `canvas`.
///
/// - `render` gives a photo's pixels, by its position in the group from 1. It is called once per
///   photo, when the photo is first shown; an `Err` leaves that photo's steps out.
/// - `keep_going` is asked before each step, with the step's index from 0 and its photo; `false`
///   stops with [`GifError::Cancelled`].
///
/// A photo's frame is kept only until its last step, so a long sequence holds few frames at once.
pub fn assemble<W: Write>(
    out: W,
    sequence: &Sequence,
    canvas: Canvas,
    render: &mut dyn FnMut(usize) -> Result<Rgba8, String>,
    keep_going: &mut dyn FnMut(usize, usize) -> bool,
) -> Result<(W, Outcome), GifError> {
    let mut gif = GifWriter::new(out, canvas, sequence.plays())?;
    let mut frames = Frames { canvas, render, last_step: last_steps(sequence), ready: HashMap::new(), skipped: Vec::new() };
    for (i, step) in sequence.steps().iter().enumerate() {
        if !keep_going(i, step.photo) {
            return Err(GifError::Cancelled);
        }
        if let Some(frame) = frames.of(step.photo) {
            gif.write(frame, step.delay())?;
        }
        frames.done_with(step.photo, i);
    }
    if gif.frames() == 0 {
        return Err(GifError::NothingRendered);
    }
    let outcome = Outcome { frames: gif.frames(), skipped: frames.skipped };
    Ok((gif.finish()?, outcome))
}

/// The index of the last step that shows each photo.
fn last_steps(sequence: &Sequence) -> HashMap<usize, usize> {
    sequence.steps().iter().enumerate().map(|(i, step)| (step.photo, i)).collect()
}

/// The photos' frames, each rendered and reduced on first use and dropped after its last.
struct Frames<'a> {
    canvas: Canvas,
    render: &'a mut dyn FnMut(usize) -> Result<Rgba8, String>,
    last_step: HashMap<usize, usize>,
    ready: HashMap<usize, Indexed>,
    skipped: Vec<Skipped>,
}

impl Frames<'_> {
    /// The frame of `photo`, or `None` when it can't be rendered.
    fn of(&mut self, photo: usize) -> Option<&Indexed> {
        if self.skipped.iter().any(|s| s.photo == photo) {
            return None;
        }
        if !self.ready.contains_key(&photo) {
            match (self.render)(photo) {
                Ok(image) => self.ready.insert(photo, quantize(&self.canvas.place(&image))),
                Err(why) => {
                    self.skipped.push(Skipped { photo, why });
                    return None;
                }
            };
        }
        self.ready.get(&photo)
    }

    /// Step `step` has shown `photo`: forget its frame if no later step shows it.
    fn done_with(&mut self, photo: usize, step: usize) {
        if self.last_step.get(&photo) == Some(&step) {
            self.ready.remove(&photo);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const COLOURS: [[u8; 3]; 3] = [[255, 0, 0], [0, 255, 0], [0, 0, 255]];

    fn canvas() -> Canvas {
        Canvas::new(6, 4).unwrap()
    }

    /// Photo `n` is a flat picture of `COLOURS[n - 1]`.
    fn photo(n: usize) -> Result<Rgba8, String> {
        let c = COLOURS[n - 1];
        Ok(Rgba8::filled(6, 4, [c[0], c[1], c[2], 255]))
    }

    /// (first pixel's colour, delay) of each frame in `file`.
    fn frames_of(file: &[u8]) -> Vec<([u8; 3], u16)> {
        let mut options = gif::DecodeOptions::new();
        options.set_color_output(gif::ColorOutput::RGBA);
        let mut decoder = options.read_info(file).unwrap();
        let mut seen = Vec::new();
        while let Some(f) = decoder.read_next_frame().unwrap() {
            seen.push(([f.buffer[0], f.buffer[1], f.buffer[2]], f.delay));
        }
        seen
    }

    #[test]
    fn the_gif_shows_the_photos_in_sequence_order_for_their_times() {
        let sequence = Sequence::parse("1:2 3:1 2:5 x3", 3).unwrap();
        let (file, outcome) = assemble(Vec::new(), &sequence, canvas(), &mut photo, &mut |_, _| true).unwrap();
        assert_eq!(outcome, Outcome { frames: 3, skipped: Vec::new() });
        assert_eq!(frames_of(&file), [(COLOURS[0], 200), (COLOURS[2], 100), (COLOURS[1], 500)]);
    }

    #[test]
    fn a_photo_shown_several_times_is_rendered_once() {
        let sequence = Sequence::parse("1:1 2:1 1:0.5 2:0.5 1:2", 2).unwrap();
        let mut rendered = Vec::new();
        let mut render = |n: usize| {
            rendered.push(n);
            photo(n)
        };
        let (file, outcome) = assemble(Vec::new(), &sequence, canvas(), &mut render, &mut |_, _| true).unwrap();
        assert_eq!(rendered, [1, 2]);
        assert_eq!(outcome.frames, 5);
        assert_eq!(frames_of(&file).iter().map(|f| f.1).collect::<Vec<_>>(), [100, 100, 50, 50, 200]);
    }

    #[test]
    fn a_photo_that_cannot_be_rendered_is_left_out_and_named_once() {
        let sequence = Sequence::parse("1:1 2:1 3:1 2:1", 3).unwrap();
        let mut asked = 0;
        let mut render = |n: usize| {
            asked += 1;
            if n == 2 { Err("file is missing".to_string()) } else { photo(n) }
        };
        let (file, outcome) = assemble(Vec::new(), &sequence, canvas(), &mut render, &mut |_, _| true).unwrap();
        assert_eq!(asked, 3, "the failed photo is not tried again");
        assert_eq!(outcome, Outcome { frames: 2, skipped: vec![Skipped { photo: 2, why: "file is missing".into() }] });
        assert_eq!(frames_of(&file), [(COLOURS[0], 100), (COLOURS[2], 100)]);
    }

    #[test]
    fn a_gif_with_no_frame_is_an_error() {
        let sequence = Sequence::parse("1:1 2:1", 2).unwrap();
        let mut render = |_: usize| Err::<Rgba8, _>("unreadable".to_string());
        let r = assemble(Vec::new(), &sequence, canvas(), &mut render, &mut |_, _| true);
        assert!(matches!(r, Err(GifError::NothingRendered)));
    }

    #[test]
    fn it_stops_when_told_to_before_the_next_step() {
        let sequence = Sequence::parse("1:1 2:1 3:1", 3).unwrap();
        let mut asked = Vec::new();
        let mut keep_going = |step: usize, photo: usize| {
            asked.push((step, photo));
            step < 1
        };
        let mut rendered = 0;
        let mut render = |n: usize| {
            rendered += 1;
            photo(n)
        };
        let r = assemble(Vec::new(), &sequence, canvas(), &mut render, &mut keep_going);
        assert!(matches!(r, Err(GifError::Cancelled)));
        assert_eq!(asked, [(0, 1), (1, 2)]);
        assert_eq!(rendered, 1);
    }

    #[test]
    fn a_photo_of_another_shape_is_centred_on_the_canvas() {
        let sequence = Sequence::parse("1:1", 1).unwrap();
        let mut render = |_: usize| Ok(Rgba8::filled(2, 4, [255, 255, 255, 255]));
        let (file, _) = assemble(Vec::new(), &sequence, canvas(), &mut render, &mut |_, _| true).unwrap();
        let mut options = gif::DecodeOptions::new();
        options.set_color_output(gif::ColorOutput::RGBA);
        let mut decoder = options.read_info(file.as_slice()).unwrap();
        let frame = decoder.read_next_frame().unwrap().unwrap();
        let row: Vec<u8> = frame.buffer.chunks(4).take(6).map(|p| p[0]).collect();
        assert_eq!(row, [0, 0, 255, 255, 0, 0]);
    }
}
