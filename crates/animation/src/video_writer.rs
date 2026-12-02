//! The video file: each step a picture and the frames that hold it, as H.264 ([`crate::h264`]) in
//! an MP4 file ([`crate::mp4`]).

use std::io::{Seek, Write};

use lightcraft_raster::Rgba8;

use crate::h264::{COLOUR, Stream};
use crate::mp4::{FILE_BYTES_MAX, LENGTH_BYTES, Mp4Error, Mp4Writer, Track};
use crate::{AnimationError, AnimationWriter, Canvas, Format, Sequence, Step};

pub const FRAMES_PER_SECOND: u32 = 30;
/// The longest video written. With the 4 GB an MP4 file of this kind holds, it bounds the file
/// and its index.
pub const VIDEO_SECONDS_MAX: f64 = 3600.0;
/// Room for the file's header and index beside the frames.
const INDEX_BYTES: u64 = 1 << 20;
const HOLD_BYTES: u64 = 8 + LENGTH_BYTES;

/// Frames a video shows `step` for: its time to the nearest frame, and at least one.
pub fn frames(step: &Step) -> u32 {
    let longest = VIDEO_SECONDS_MAX * f64::from(FRAMES_PER_SECOND);
    // a time that isn't a number counts as the shortest: `clamp` alone would keep the NaN
    let frames = if step.seconds.is_nan() { 1.0 } else { (step.seconds * f64::from(FRAMES_PER_SECOND)).round() };
    frames.clamp(1.0, longest) as u32
}

/// A video being written.
pub struct VideoWriter<W: Write + Seek> {
    file: Mp4Writer<W>,
    stream: Stream,
    canvas: Canvas,
    passes: usize,
}

impl<W: Write + Seek> VideoWriter<W> {
    /// A video of `sequence` on `canvas`, whose sides must be even and which holds at most about
    /// two million pixels. A video too long or too large to write is refused here, before any
    /// photo is rendered.
    pub fn new(out: W, canvas: Canvas, sequence: &Sequence) -> Result<VideoWriter<W>, AnimationError> {
        let stream = checked(canvas, sequence)?;
        let file = Mp4Writer::new(out).map_err(mp4_error)?;
        Ok(VideoWriter { file, stream, canvas, passes: Format::Mp4.passes(sequence.plays()) })
    }

    fn track(&self) -> Track {
        Track {
            width: u16::try_from(self.canvas.width()).unwrap_or(u16::MAX),
            height: u16::try_from(self.canvas.height()).unwrap_or(u16::MAX),
            frames_per_second: FRAMES_PER_SECOND,
            profile: self.stream.profile(),
            parameter_sets: self.stream.parameter_sets(),
            colour: COLOUR,
        }
    }
}

impl<W: Write + Seek> AnimationWriter for VideoWriter<W> {
    /// The photo's samples in the order a picture stores them.
    type Picture = Vec<u8>;
    type Out = W;

    fn canvas(&self) -> Canvas {
        self.canvas
    }

    fn passes(&self) -> usize {
        self.passes
    }

    fn picture(&self, frame: &Rgba8) -> Vec<u8> {
        self.stream.samples(&frame.data)
    }

    fn show(&mut self, picture: &Vec<u8>, step: &Step) -> Result<(), AnimationError> {
        self.file.sync_frame(&self.stream.picture(picture)).map_err(mp4_error)?;
        for _ in 1..frames(step) {
            self.file.frame(&self.stream.hold()).map_err(mp4_error)?;
        }
        Ok(())
    }

    fn finish(self) -> Result<W, AnimationError> {
        let track = self.track();
        self.file.finish(&track).map_err(mp4_error)
    }
}

/// Whether `sequence` on `canvas` can be written as a video: what [`VideoWriter::new`] checks, for
/// asking before there is a file to write to.
pub fn check_video(canvas: Canvas, sequence: &Sequence) -> Result<(), AnimationError> {
    checked(canvas, sequence).map(|_| ())
}

fn checked(canvas: Canvas, sequence: &Sequence) -> Result<Stream, AnimationError> {
    let (width, height) = (canvas.width(), canvas.height());
    let stream = Stream::new(width, height, FRAMES_PER_SECOND).map_err(|_| AnimationError::VideoSize { width, height })?;
    check_length(&stream, sequence)?;
    Ok(stream)
}

/// Refuse a video longer than [`VIDEO_SECONDS_MAX`] or larger than the file can be.
fn check_length(stream: &Stream, sequence: &Sequence) -> Result<(), AnimationError> {
    let passes = Format::Mp4.passes(sequence.plays()) as u64;
    let pictures = (sequence.steps().len() as u64).saturating_mul(passes);
    let frames = sequence.steps().iter().map(|step| u64::from(frames(step))).sum::<u64>().saturating_mul(passes);
    let bytes =
        pictures.saturating_mul(stream.picture_bytes() + LENGTH_BYTES).saturating_add(frames.saturating_mul(HOLD_BYTES)).saturating_add(INDEX_BYTES);
    let seconds = frames as f64 / f64::from(FRAMES_PER_SECOND);
    if seconds > VIDEO_SECONDS_MAX || bytes > FILE_BYTES_MAX {
        return Err(AnimationError::VideoLength { seconds: seconds.round(), megabytes: bytes / 1_000_000 });
    }
    Ok(())
}

fn mp4_error(e: Mp4Error) -> AnimationError {
    match e {
        Mp4Error::Io(e) => AnimationError::Encode(e.to_string()),
        Mp4Error::TooLarge => AnimationError::Encode("the video passed 4 GB".into()),
    }
}

#[cfg(test)]
mod tests {
    use std::io::Cursor;

    use super::*;
    use crate::mp4::tests::{numbers, sample_table};

    fn step(seconds: f64) -> Step {
        Step { photo: 1, seconds }
    }

    fn canvas() -> Canvas {
        Canvas::new(32, 16).unwrap()
    }

    fn written(sequence: &Sequence) -> Vec<u8> {
        let mut video = VideoWriter::new(Cursor::new(Vec::new()), canvas(), sequence).unwrap();
        let picture = video.picture(&Rgba8::filled(32, 16, [255, 0, 0, 255]));
        for step in sequence.steps() {
            video.show(&picture, step).unwrap();
        }
        video.finish().unwrap().into_inner()
    }

    #[test]
    fn a_step_lasts_its_time_in_whole_frames_and_at_least_one() {
        assert_eq!([2.0, 1.0, 0.5, 0.05, 0.02, 0.126].map(|s| frames(&step(s))), [60, 30, 15, 2, 1, 4]);
        // unchecked steps stay in range too
        assert_eq!([f64::NAN, -1.0, 0.0, 1e12, f64::INFINITY].map(|s| frames(&step(s))), [1, 1, 1, 108_000, 108_000]);
    }

    #[test]
    fn each_step_is_a_picture_and_the_frames_that_hold_it() {
        let sequence = Sequence::parse("1:0.1 1:0.2 1:0.05", 1).unwrap();
        let file = written(&sequence);
        let sizes = numbers(sample_table(&file, b"stsz"));
        assert_eq!(sizes[1], 3 + 6 + 2, "frames: 0.1 s, 0.2 s and 0.05 s at 30 a second");
        assert_eq!(numbers(sample_table(&file, b"stss")), [3, 1, 4, 10], "a picture starts each step");
        let picture = 2 * 386 + 3 + 1 + 4;
        assert_eq!(sizes[2], picture, "two macroblocks, the slice header, the unit's header and its length");
        assert!(sizes[3] < 12 && sizes[4] < 12, "holds are a few bytes");
        assert_eq!(numbers(sample_table(&file, b"stts")), [1, 11, 20]);
    }

    #[test]
    fn the_index_carries_the_streams_parameters_and_size() {
        let file = written(&Sequence::parse("1:1", 1).unwrap());
        let description = sample_table(&file, b"stsd");
        let at = |needle: &[u8]| description.windows(needle.len()).position(|w| w == needle);
        assert!(at(b"avc1").is_some() && at(b"avcC").is_some() && at(b"colr").is_some());
        assert!(at(&[0, 32, 0, 16]).is_some(), "32 × 16");
        assert!(at(&[1, 66, 0xC0, 40, 0xFF, 0xE1]).is_some(), "the profile, with four-byte lengths");
    }

    #[test]
    fn a_frame_a_video_cannot_have_is_refused() {
        let sequence = Sequence::parse("1:1", 1).unwrap();
        for (width, height) in [(31, 16), (32, 15), (1936, 1088), (4096, 4096)] {
            let r = VideoWriter::new(Cursor::new(Vec::new()), Canvas::new(width, height).unwrap(), &sequence);
            assert!(matches!(r, Err(AnimationError::VideoSize { .. })), "{width} × {height}");
        }
        assert!(VideoWriter::new(Cursor::new(Vec::new()), Canvas::STORY, &sequence).is_ok());
    }

    #[test]
    fn a_video_too_long_or_too_large_is_refused_before_anything_is_written() {
        let refused = |text: &str, canvas: Canvas| {
            let mut out = Cursor::new(Vec::new());
            let r = VideoWriter::new(&mut out, canvas, &Sequence::parse(text, 1).unwrap()).map(|_| ());
            assert!(r.is_ok() || out.get_ref().is_empty(), "nothing is written for a refused video");
            r
        };
        // 7 × 600 s is over an hour
        let long = refused("1:600 1:600 1:600 1:600 1:600 1:600 1:600 x1", canvas());
        assert!(matches!(long, Err(AnimationError::VideoLength { seconds, .. }) if seconds == 4200.0), "{long:?}");
        // a Story picture is about 3 MB: 1500 of them pass 4 GB
        let large = refused("1:1 x1500", Canvas::STORY);
        assert!(matches!(large, Err(AnimationError::VideoLength { megabytes, .. }) if megabytes > 4000), "{large:?}");
        assert!(refused("1:1 x1000", Canvas::STORY).is_ok());
        assert!(refused("1:600 1:600 1:600 1:600 1:600 1:600 forever", canvas()).is_ok(), "forever is one play");
    }
}
