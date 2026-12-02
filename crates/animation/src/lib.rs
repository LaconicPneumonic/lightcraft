//! Animations for LightCraft: a group of photos shown in a chosen order, each for its own time,
//! the whole played a chosen number of times, as an animated GIF or as a video.
//!
//! - [`Sequence`] is what to show: steps of (photo, seconds) and how often it [`Plays`]. It is
//!   written as text, `1:2 3:1 2:5 x3` (photo 1 for 2 s, photo 3 for 1 s, photo 2 for 5 s, three
//!   plays), or built from steps. A `Sequence` is always valid for the group it was made for.
//! - [`Canvas`] is the size of the frames; a photo of another shape is centred on black.
//! - [`Format`] is the file format, and [`AnimationWriter`] what the formats have in common:
//!   - [`GifWriter`] writes a GIF. [`quantize`] reduces each photo to the 256 colours a GIF frame
//!     can hold, with error diffusion so skies and skin keep their gradients.
//!   - [`VideoWriter`] writes an H.264 video in an MP4 file. Each photo is stored exactly (`h264`)
//!     and held for its time by frames a few bytes long, so the video shows the photos unchanged.
//! - [`assemble`] drives a writer from a render callback, rendering each photo once however often
//!   the sequence shows it.
//!
//! No UI, no catalog and no files here: the engine's `animation.export` command supplies the
//! photos' pixels and the output file (`lightcraft_engine::animation_export`).
//!
//! **Never crash:** every number that reaches this crate is checked ([`Sequence::new`],
//! [`Canvas::new`], [`VideoWriter::new`]) and a frame of the wrong size is an error
//! ([`GifWriter::write`]) or is cut or padded to the canvas (`h264::Stream::samples`).
#![forbid(unsafe_code)]
#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable)]

mod assemble;
mod canvas;
mod format;
mod gif_writer;
mod h264;
mod mp4;
mod quantize;
mod sequence;
mod video_writer;
mod writer;

pub use assemble::{Outcome, Skipped, assemble};
pub use canvas::{Canvas, SIDE_MAX};
pub use format::Format;
pub use gif_writer::GifWriter;
pub use quantize::{Indexed, quantize};
pub use sequence::{PLAYS_MAX, Plays, SECONDS_MAX, SECONDS_MIN, STEPS_MAX, Sequence, SequenceError, Step};
pub use video_writer::{FRAMES_PER_SECOND, VIDEO_SECONDS_MAX, VideoWriter, check_video};
pub use writer::AnimationWriter;

/// Why an animation could not be written.
#[derive(Debug, thiserror::Error)]
pub enum AnimationError {
    #[error(transparent)]
    Sequence(#[from] SequenceError),
    #[error("a frame is 1–{max} pixels on each side, not {width} × {height}", max = SIDE_MAX)]
    Size { width: usize, height: usize },
    #[error("a frame of {pixels} pixels and {colours} palette bytes does not fit a {width} × {height} GIF")]
    Frame { width: usize, height: usize, pixels: usize, colours: usize },
    #[error("a video frame has an even number of pixels on each side and about two million at most (1080 × 1920), not {width} × {height}")]
    VideoSize { width: usize, height: usize },
    #[error(
        "the video would last {seconds} s and take about {megabytes} MB; a video is at most {max} s and 4000 MB: use fewer or shorter steps, or fewer plays",
        max = VIDEO_SECONDS_MAX
    )]
    VideoLength { seconds: f64, megabytes: u64 },
    #[error("none of the photos could be rendered")]
    NothingRendered,
    #[error("export cancelled")]
    Cancelled,
    #[error("writing the file failed: {0}")]
    Encode(String),
}
