//! A whole animation from a sequence and a way to render its photos.

use std::collections::HashMap;

use lightcraft_raster::Rgba8;

use crate::{AnimationError, AnimationWriter, Canvas, Sequence};

/// A photo left out of the animation, and why.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Skipped {
    /// The photo's position in the group, from 1.
    pub photo: usize,
    pub why: String,
}

/// What [`assemble`] wrote.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Outcome {
    /// Steps of one play that are in the file: those whose photo could be rendered.
    pub frames: usize,
    /// Photos that could not be rendered, each named once, in the order they were first needed.
    pub skipped: Vec<Skipped>,
}

/// Write `sequence` to `writer`, and hand back what the writer wrote to.
///
/// - `render` gives a photo's pixels, by its position in the group from 1. It is called once per
///   photo, when the photo is first shown; an `Err` leaves that photo's steps out.
/// - `keep_going` is asked before each step, with the count of steps written before it (over every
///   pass the writer makes) and the step's photo; `false` stops with [`AnimationError::Cancelled`].
///
/// A photo's picture is kept only until its last step, so a long sequence holds few at once.
pub fn assemble<A: AnimationWriter>(
    mut writer: A,
    sequence: &Sequence,
    render: &mut dyn FnMut(usize) -> Result<Rgba8, String>,
    keep_going: &mut dyn FnMut(usize, usize) -> bool,
) -> Result<(A::Out, Outcome), AnimationError> {
    let steps = sequence.steps();
    let passes = writer.passes();
    let mut pictures = Pictures { canvas: writer.canvas(), render, ready: HashMap::new(), skipped: Vec::new() };
    let last_use = last_uses(sequence, passes);
    let mut shown = 0;
    for (i, step) in (0..passes).flat_map(|_| steps).enumerate() {
        if !keep_going(i, step.photo) {
            return Err(AnimationError::Cancelled);
        }
        if let Some(picture) = pictures.of(step.photo, &writer) {
            writer.show(picture, step)?;
            shown += 1;
        }
        if last_use.get(&step.photo) == Some(&i) {
            pictures.ready.remove(&step.photo);
        }
    }
    if shown == 0 {
        return Err(AnimationError::NothingRendered);
    }
    let outcome = Outcome { frames: shown / passes.max(1), skipped: pictures.skipped };
    Ok((writer.finish()?, outcome))
}

/// For each photo, the count of steps written before the last one that shows it.
fn last_uses(sequence: &Sequence, passes: usize) -> HashMap<usize, usize> {
    let before_the_last_pass = passes.saturating_sub(1) * sequence.steps().len();
    sequence.steps().iter().enumerate().map(|(i, step)| (step.photo, before_the_last_pass + i)).collect()
}

/// The photos' pictures in a writer's form, each rendered on first use.
struct Pictures<'a, P> {
    canvas: Canvas,
    render: &'a mut dyn FnMut(usize) -> Result<Rgba8, String>,
    ready: HashMap<usize, P>,
    skipped: Vec<Skipped>,
}

impl<P> Pictures<'_, P> {
    /// The picture of `photo` for `writer`, or `None` when the photo can't be rendered.
    fn of<A: AnimationWriter<Picture = P>>(&mut self, photo: usize, writer: &A) -> Option<&P> {
        if self.skipped.iter().any(|s| s.photo == photo) {
            return None;
        }
        if !self.ready.contains_key(&photo) {
            match (self.render)(photo) {
                Ok(image) => self.ready.insert(photo, writer.picture(&self.canvas.place(&image))),
                Err(why) => {
                    self.skipped.push(Skipped { photo, why });
                    return None;
                }
            };
        }
        self.ready.get(&photo)
    }
}

#[cfg(test)]
mod tests {
    use std::io::Cursor;

    use super::*;
    use crate::mp4::tests::{numbers, sample_table};
    use crate::{GifWriter, VideoWriter};

    const COLOURS: [[u8; 3]; 3] = [[255, 0, 0], [0, 255, 0], [0, 0, 255]];

    fn canvas() -> Canvas {
        Canvas::new(6, 4).unwrap()
    }

    /// Photo `n` is a flat picture of `COLOURS[n - 1]`.
    fn photo(n: usize) -> Result<Rgba8, String> {
        let c = COLOURS[n - 1];
        Ok(Rgba8::filled(6, 4, [c[0], c[1], c[2], 255]))
    }

    /// `sequence` as a GIF of flat-coloured photos, and what `assemble` says of it.
    fn gif(sequence: &Sequence, render: &mut dyn FnMut(usize) -> Result<Rgba8, String>) -> Result<(Vec<u8>, Outcome), AnimationError> {
        let writer = GifWriter::new(Vec::new(), canvas(), sequence.plays())?;
        assemble(writer, sequence, render, &mut |_, _| true)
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
        let (file, outcome) = gif(&sequence, &mut photo).unwrap();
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
        let (file, outcome) = gif(&sequence, &mut render).unwrap();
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
        let (file, outcome) = gif(&sequence, &mut render).unwrap();
        assert_eq!(asked, 3, "the failed photo is not tried again");
        assert_eq!(outcome, Outcome { frames: 2, skipped: vec![Skipped { photo: 2, why: "file is missing".into() }] });
        assert_eq!(frames_of(&file), [(COLOURS[0], 100), (COLOURS[2], 100)]);
    }

    #[test]
    fn a_gif_with_no_frame_is_an_error() {
        let sequence = Sequence::parse("1:1 2:1", 2).unwrap();
        let mut render = |_: usize| Err::<Rgba8, _>("unreadable".to_string());
        let r = gif(&sequence, &mut render);
        assert!(matches!(r, Err(AnimationError::NothingRendered)));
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
        let writer = GifWriter::new(Vec::new(), canvas(), sequence.plays()).unwrap();
        let r = assemble(writer, &sequence, &mut render, &mut keep_going);
        assert!(matches!(r, Err(AnimationError::Cancelled)));
        assert_eq!(asked, [(0, 1), (1, 2)]);
        assert_eq!(rendered, 1);
    }

    #[test]
    fn a_photo_of_another_shape_is_centred_on_the_canvas() {
        let sequence = Sequence::parse("1:1", 1).unwrap();
        let mut render = |_: usize| Ok(Rgba8::filled(2, 4, [255, 255, 255, 255]));
        let (file, _) = gif(&sequence, &mut render).unwrap();
        let mut options = gif::DecodeOptions::new();
        options.set_color_output(gif::ColorOutput::RGBA);
        let mut decoder = options.read_info(file.as_slice()).unwrap();
        let frame = decoder.read_next_frame().unwrap().unwrap();
        let row: Vec<u8> = frame.buffer.chunks(4).take(6).map(|p| p[0]).collect();
        assert_eq!(row, [0, 0, 255, 255, 0, 0]);
    }

    /// Photo `n` at the size of the video's frame, so its colour is the frame's first sample.
    fn frame_filling(n: usize) -> Result<Rgba8, String> {
        photo(n).map(|small| Rgba8::filled(32, 16, small.data[0]))
    }

    /// `sequence` as a 32 × 16 video.
    fn video(sequence: &Sequence, render: &mut dyn FnMut(usize) -> Result<Rgba8, String>) -> (Vec<u8>, Outcome, Vec<(usize, usize)>) {
        let writer = VideoWriter::new(Cursor::new(Vec::new()), Canvas::new(32, 16).unwrap(), sequence).unwrap();
        let mut asked = Vec::new();
        let mut keep_going = |written: usize, photo: usize| {
            asked.push((written, photo));
            true
        };
        let (file, outcome) = assemble(writer, sequence, render, &mut keep_going).unwrap();
        (file.into_inner(), outcome, asked)
    }

    /// The luma of the first sample of each picture in a video `file`, in order.
    fn first_lumas(file: &[u8]) -> Vec<u8> {
        let sizes = numbers(sample_table(file, b"stsz"));
        let offsets: Vec<usize> = sizes[2..]
            .iter()
            .scan(numbers(sample_table(file, b"stco"))[1] as usize, |at, size| {
                let here = *at;
                *at += *size as usize;
                Some(here)
            })
            .collect();
        let pictures = numbers(sample_table(file, b"stss"));
        // a length, the unit's header, four bytes of slice header and the first macroblock's type
        pictures[1..].iter().map(|number| file[offsets[*number as usize - 1] + 4 + 1 + 4]).collect()
    }

    #[test]
    fn a_video_holds_every_play_of_the_sequence() {
        let sequence = Sequence::parse("1:0.1 3:0.2 2:0.1 x3", 3).unwrap();
        let mut rendered = Vec::new();
        let mut render = |n: usize| {
            rendered.push(n);
            frame_filling(n)
        };
        let (file, outcome, asked) = video(&sequence, &mut render);
        assert_eq!(rendered, [1, 3, 2], "each photo is rendered once for all three plays");
        assert_eq!(outcome, Outcome { frames: 3, skipped: Vec::new() });
        assert_eq!(asked, [(0, 1), (1, 3), (2, 2), (3, 1), (4, 3), (5, 2), (6, 1), (7, 3), (8, 2)]);
        let (red, green, blue) = (63, 173, 32);
        assert_eq!(first_lumas(&file), [red, blue, green, red, blue, green, red, blue, green]);
        assert_eq!(numbers(sample_table(&file, b"stss")), [9, 1, 4, 10, 13, 16, 22, 25, 28, 34], "3, 6 and 3 frames, three times");
        assert_eq!(numbers(sample_table(&file, b"stsz"))[1], 36);
    }

    #[test]
    fn a_video_told_to_play_forever_holds_one_play() {
        let sequence = Sequence::parse("1:0.1 2:0.1 forever", 2).unwrap();
        let (file, outcome, _) = video(&sequence, &mut frame_filling);
        assert_eq!(outcome.frames, 2);
        assert_eq!(numbers(sample_table(&file, b"stss")), [2, 1, 4]);
    }

    #[test]
    fn a_video_leaves_out_a_photo_that_cannot_be_rendered_in_every_play() {
        let sequence = Sequence::parse("1:0.1 2:0.1 3:0.1 x2", 3).unwrap();
        let mut render = |n: usize| if n == 2 { Err("file is missing".to_string()) } else { frame_filling(n) };
        let (file, outcome, _) = video(&sequence, &mut render);
        assert_eq!(outcome, Outcome { frames: 2, skipped: vec![Skipped { photo: 2, why: "file is missing".into() }] });
        assert_eq!(first_lumas(&file), [63, 32, 63, 32]);
    }

    #[test]
    fn a_picture_is_kept_until_the_last_play_shows_it() {
        let sequence = Sequence::parse("1:1 2:1 1:1", 2).unwrap();
        assert_eq!(last_uses(&sequence, 1), HashMap::from([(1, 2), (2, 1)]));
        assert_eq!(last_uses(&sequence, 3), HashMap::from([(1, 8), (2, 7)]));
    }
}
