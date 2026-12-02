//! The size of an animation's frames, and how a photo of another shape sits on it.

use lightcraft_raster::Rgba8;

use crate::AnimationError;

/// The longest side of a frame, in pixels.
pub const SIDE_MAX: usize = 4096;

const BACKGROUND: [u8; 4] = [0, 0, 0, 255];

/// The size every frame of an animation has.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Canvas {
    width: usize,
    height: usize,
}

impl Canvas {
    /// A phone held upright, full screen: the frame of an Instagram Story.
    pub const STORY: Canvas = Canvas { width: 1080, height: 1920 };

    pub fn new(width: usize, height: usize) -> Result<Canvas, AnimationError> {
        let side = 1..=SIDE_MAX;
        if side.contains(&width) && side.contains(&height) { Ok(Canvas { width, height }) } else { Err(AnimationError::Size { width, height }) }
    }

    /// The canvas with a long side of `long` pixels for a picture of `aspect` (width / height).
    /// An aspect that isn't a positive number gives a square.
    pub fn for_aspect(aspect: f64, long: usize) -> Result<Canvas, AnimationError> {
        let aspect = if aspect.is_finite() && aspect > 0.0 { aspect } else { 1.0 };
        let short = ((long as f64 / aspect.max(1.0 / aspect)).round() as usize).max(1);
        if aspect >= 1.0 { Canvas::new(long, short) } else { Canvas::new(short, long) }
    }

    pub fn width(&self) -> usize {
        self.width
    }

    pub fn height(&self) -> usize {
        self.height
    }

    pub fn pixels(&self) -> usize {
        self.width * self.height
    }

    /// `image` centred on the canvas: black around a smaller one, the middle of a bigger one.
    pub fn place(&self, image: &Rgba8) -> Rgba8 {
        let mut out = Rgba8::filled(self.width, self.height, BACKGROUND);
        let (w, h) = (image.width.min(self.width), image.height.min(self.height));
        let (from_x, from_y) = ((image.width - w) / 2, (image.height - h) / 2);
        let (to_x, to_y) = ((self.width - w) / 2, (self.height - h) / 2);
        for y in 0..h {
            let from = (from_y + y) * image.width + from_x;
            let to = (to_y + y) * self.width + to_x;
            // an image whose data is shorter than its size says leaves the rest black
            if let (Some(src), Some(dst)) = (image.data.get(from..from + w), out.data.get_mut(to..to + w)) {
                dst.copy_from_slice(src);
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RED: [u8; 4] = [255, 0, 0, 255];

    #[test]
    fn the_long_side_follows_the_pictures_shape() {
        let size = |aspect, long| Canvas::for_aspect(aspect, long).map(|c| (c.width(), c.height())).unwrap();
        assert_eq!(size(1.5, 600), (600, 400));
        assert_eq!(size(2.0 / 3.0, 600), (400, 600));
        assert_eq!(size(1.0, 64), (64, 64));
        assert_eq!(size(1000.0, 100), (100, 1));
        for odd in [f64::NAN, f64::INFINITY, 0.0, -1.5] {
            assert_eq!(size(odd, 32), (32, 32));
        }
    }

    #[test]
    fn a_side_outside_the_range_is_refused() {
        for (w, h) in [(0, 10), (10, 0), (SIDE_MAX + 1, 10), (10, SIDE_MAX + 1)] {
            assert!(matches!(Canvas::new(w, h), Err(AnimationError::Size { .. })), "{w} × {h}");
        }
        assert!(Canvas::for_aspect(1.5, SIDE_MAX + 1).is_err());
        assert!(Canvas::new(SIDE_MAX, 1).is_ok());
    }

    #[test]
    fn a_smaller_picture_is_centred_on_black() {
        let placed = Canvas::new(6, 4).unwrap().place(&Rgba8::filled(2, 4, RED));
        assert_eq!((placed.width, placed.height), (6, 4));
        for y in 0..4 {
            let row = &placed.data[y * 6..y * 6 + 6];
            assert_eq!(row, [BACKGROUND, BACKGROUND, RED, RED, BACKGROUND, BACKGROUND]);
        }
    }

    #[test]
    fn a_bigger_picture_keeps_its_middle() {
        let image = Rgba8::from_fn(5, 3, |x, y| [x as u8, y as u8, 0, 255]);
        let placed = Canvas::new(3, 1).unwrap().place(&image);
        assert_eq!(placed.data, [[1, 1, 0, 255], [2, 1, 0, 255], [3, 1, 0, 255]]);
    }

    #[test]
    fn a_picture_with_missing_rows_does_not_panic() {
        let mut image = Rgba8::filled(4, 4, RED);
        image.data.truncate(6);
        let placed = Canvas::new(4, 4).unwrap().place(&image);
        assert_eq!(placed.data.iter().filter(|p| **p == RED).count(), 4);
    }
}
