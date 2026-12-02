//! What [`crate::assemble`] needs of a file format.

use lightcraft_raster::Rgba8;

use crate::{AnimationError, Canvas, Step};

/// An animation file being written. Each format keeps a photo in its own form
/// ([`Self::Picture`]), made once however often the photo is shown.
pub trait AnimationWriter {
    /// A photo as the file stores it.
    type Picture;
    /// What [`Self::finish`] hands back: the writer the file went to.
    type Out;

    /// The size of every frame.
    fn canvas(&self) -> Canvas;

    /// Times the steps are written to the file ([`crate::Format::passes`]).
    fn passes(&self) -> usize;

    /// `frame`, which is the size of the canvas, as the file stores it.
    fn picture(&self, frame: &Rgba8) -> Self::Picture;

    /// Append `picture`, shown for the time of `step`.
    fn show(&mut self, picture: &Self::Picture, step: &Step) -> Result<(), AnimationError>;

    /// End the file.
    fn finish(self) -> Result<Self::Out, AnimationError>;
}
