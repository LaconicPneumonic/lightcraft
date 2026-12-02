//! Animated GIFs for LightCraft: a group of photos shown in a chosen order, each for its own time,
//! the whole played a chosen number of times.
//!
//! - [`Sequence`] is what to show: steps of (photo, seconds) and how often the GIF [`Plays`]. It is
//!   written as text, `1:2 3:1 2:5 x3` (photo 1 for 2 s, photo 3 for 1 s, photo 2 for 5 s, three
//!   plays), or built from steps. A `Sequence` is always valid for the group it was made for.
//! - [`Canvas`] is the GIF's size; a photo of another shape is centred on black.
//! - [`quantize`] reduces a frame to the 256 colours a GIF frame can hold, with error diffusion so
//!   skies and skin keep their gradients.
//! - [`GifWriter`] streams frames to any writer; [`assemble`] drives all of the above from a
//!   render callback, rendering each photo once however often the sequence shows it.
//!
//! No UI, no catalog and no files here: the engine's `gif.export` command supplies the photos'
//! pixels and the output file (`lightcraft_engine::gif_export`).
//!
//! **Never crash:** every number that reaches this crate is checked ([`Sequence::new`],
//! [`Canvas::new`]) and a frame of the wrong size is an error ([`GifWriter::write`]).
#![forbid(unsafe_code)]
#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable)]

mod assemble;
mod canvas;
mod encode;
mod quantize;
mod sequence;

pub use assemble::{Outcome, Skipped, assemble};
pub use canvas::{Canvas, SIDE_MAX};
pub use encode::GifWriter;
pub use quantize::{Indexed, quantize};
pub use sequence::{PLAYS_MAX, Plays, SECONDS_MAX, SECONDS_MIN, STEPS_MAX, Sequence, SequenceError, Step};

/// Why a GIF could not be written.
#[derive(Debug, thiserror::Error)]
pub enum GifError {
    #[error(transparent)]
    Sequence(#[from] SequenceError),
    #[error("a GIF is 1–{max} pixels on each side, not {width} × {height}", max = SIDE_MAX)]
    Size { width: usize, height: usize },
    #[error("a frame of {pixels} pixels and {colours} palette bytes does not fit a {width} × {height} GIF")]
    Frame { width: usize, height: usize, pixels: usize, colours: usize },
    #[error("none of the photos could be rendered")]
    NothingRendered,
    #[error("GIF export cancelled")]
    Cancelled,
    #[error("writing the GIF failed: {0}")]
    Encode(String),
}
