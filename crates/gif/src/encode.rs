//! The GIF file: frames streamed to a writer, each with its own palette and time on screen.
//! Encoding (LZW, blocks) is the `gif` crate's.

use std::borrow::Cow;
use std::io::Write;

use gif::{Encoder, Frame, Repeat};

use crate::{Canvas, GifError, Indexed, Plays};

/// An animated GIF being written.
pub struct GifWriter<W: Write> {
    encoder: Encoder<W>,
    canvas: Canvas,
    frames: usize,
}

impl<W: Write> GifWriter<W> {
    pub fn new(out: W, canvas: Canvas, plays: Plays) -> Result<GifWriter<W>, GifError> {
        let (width, height) = (side(canvas.width(), canvas)?, side(canvas.height(), canvas)?);
        let mut encoder = Encoder::new(out, width, height, &[]).map_err(encode_error)?;
        encoder.set_repeat(repeat(plays)).map_err(encode_error)?;
        Ok(GifWriter { encoder, canvas, frames: 0 })
    }

    /// Append a frame the size of the canvas, shown for `delay` hundredths of a second.
    pub fn write(&mut self, frame: &Indexed, delay: u16) -> Result<(), GifError> {
        let (width, height) = (self.canvas.width(), self.canvas.height());
        let colours = frame.palette.len();
        if frame.pixels.len() != self.canvas.pixels() || colours == 0 || !colours.is_multiple_of(3) || colours > 256 * 3 {
            return Err(GifError::Frame { width, height, pixels: frame.pixels.len(), colours });
        }
        let frame = Frame {
            width: side(width, self.canvas)?,
            height: side(height, self.canvas)?,
            delay,
            palette: Some(frame.palette.clone()),
            buffer: Cow::Borrowed(&frame.pixels),
            ..Frame::default()
        };
        self.encoder.write_frame(&frame).map_err(encode_error)?;
        self.frames += 1;
        Ok(())
    }

    /// Frames written so far.
    pub fn frames(&self) -> usize {
        self.frames
    }

    /// End the file and hand the writer back.
    pub fn finish(self) -> Result<W, GifError> {
        self.encoder.into_inner().map_err(encode_error)
    }
}

/// The loop count a GIF carries is the number of plays *after the first*: none written plays once,
/// 0 plays forever.
fn repeat(plays: Plays) -> Repeat {
    match plays {
        Plays::Forever => Repeat::Infinite,
        Plays::Times(n) => Repeat::Finite(n.get() - 1),
    }
}

fn side(pixels: usize, canvas: Canvas) -> Result<u16, GifError> {
    u16::try_from(pixels).map_err(|_| GifError::Size { width: canvas.width(), height: canvas.height() })
}

fn encode_error(e: impl std::fmt::Display) -> GifError {
    GifError::Encode(e.to_string())
}

#[cfg(test)]
mod tests {
    use lightcraft_raster::Rgba8;

    use super::*;
    use crate::quantize;

    fn flat(canvas: Canvas, colour: [u8; 3]) -> Indexed {
        quantize(&Rgba8::filled(canvas.width(), canvas.height(), [colour[0], colour[1], colour[2], 255]))
    }

    fn written(plays: Plays, frames: &[([u8; 3], u16)]) -> Vec<u8> {
        let canvas = Canvas::new(4, 3).unwrap();
        let mut gif = GifWriter::new(Vec::new(), canvas, plays).unwrap();
        for (colour, delay) in frames {
            gif.write(&flat(canvas, *colour), *delay).unwrap();
        }
        assert_eq!(gif.frames(), frames.len());
        gif.finish().unwrap()
    }

    /// The loop count in the file's NETSCAPE2.0 block, if it has one.
    fn loop_count(file: &[u8]) -> Option<u16> {
        let at = file.windows(11).position(|w| w == b"NETSCAPE2.0")?;
        let block = file.get(at + 11..at + 16)?;
        assert_eq!(&block[..2], [3, 1]);
        Some(u16::from_le_bytes([block[2], block[3]]))
    }

    #[test]
    fn frames_come_back_in_order_with_their_colours_and_times() {
        let file = written(Plays::Forever, &[([255, 0, 0], 200), ([0, 255, 0], 100), ([0, 0, 255], 500)]);
        let mut options = gif::DecodeOptions::new();
        options.set_color_output(gif::ColorOutput::RGBA);
        let mut decoder = options.read_info(file.as_slice()).unwrap();
        assert_eq!((decoder.width(), decoder.height()), (4, 3));
        let mut seen = Vec::new();
        while let Some(frame) = decoder.read_next_frame().unwrap() {
            assert_eq!((frame.width, frame.height, frame.buffer.len()), (4, 3, 4 * 3 * 4));
            seen.push(([frame.buffer[0], frame.buffer[1], frame.buffer[2]], frame.delay));
        }
        assert_eq!(seen, [([255, 0, 0], 200), ([0, 255, 0], 100), ([0, 0, 255], 500)]);
    }

    #[test]
    fn plays_are_written_as_the_loop_count_viewers_expect() {
        let one = [([9, 9, 9], 10)];
        assert_eq!(loop_count(&written(Plays::Forever, &one)), Some(0));
        assert_eq!(loop_count(&written(Plays::times(1).unwrap(), &one)), None, "no loop block: play once");
        assert_eq!(loop_count(&written(Plays::times(3).unwrap(), &one)), Some(2), "three plays: repeat twice");
        assert_eq!(loop_count(&written(Plays::times(65_535).unwrap(), &one)), Some(65_534));
    }

    #[test]
    fn a_frame_of_another_size_or_without_a_usable_palette_is_refused() {
        let canvas = Canvas::new(4, 3).unwrap();
        let mut gif = GifWriter::new(Vec::new(), canvas, Plays::Forever).unwrap();
        let good = flat(canvas, [1, 2, 3]);
        let refused = [
            Indexed { pixels: vec![0; 11], ..good.clone() },
            Indexed { palette: Vec::new(), ..good.clone() },
            Indexed { palette: vec![0; 4], ..good.clone() },
            Indexed { palette: vec![0; 257 * 3], ..good.clone() },
        ];
        for frame in &refused {
            assert!(matches!(gif.write(frame, 10), Err(GifError::Frame { .. })));
        }
        assert_eq!(gif.frames(), 0);
    }
}
