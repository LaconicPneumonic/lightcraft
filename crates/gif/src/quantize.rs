//! A frame reduced to the 256 colours a GIF frame can hold.
//!
//! A frame that has no more than 256 colours keeps them exactly. Any other gets a palette fitted to
//! it by NeuQuant (the `color_quant` crate) and Floyd–Steinberg error diffusion, which trades the
//! banding of a plain nearest-colour mapping for fine noise.

use std::collections::HashMap;

use color_quant::NeuQuant;
use lightcraft_raster::Rgba8;

/// The most colours a GIF frame holds.
const COLOURS: usize = 256;
/// NeuQuant's sampling step: it learns from every `n`th pixel, 1 (slowest) to 30. On 800-pixel
/// photos 10 reduces as faithfully as 1 in a tenth of the time; a small frame has too few pixels
/// to skip any.
const SAMPLING: i32 = 10;
const SMALL_FRAME: usize = 256 * 256;

/// A frame as a GIF stores it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Indexed {
    /// The colours, three bytes each (red, green, blue): at most 256 of them.
    pub palette: Vec<u8>,
    /// One palette index per pixel, in rows from the top.
    pub pixels: Vec<u8>,
}

/// `image` with a palette of its own. Transparency is not kept: every pixel is opaque.
pub fn quantize(image: &Rgba8) -> Indexed {
    exact(image).unwrap_or_else(|| diffused(image))
}

/// The frame with its own colours, when it has few enough.
fn exact(image: &Rgba8) -> Option<Indexed> {
    let mut index_of: HashMap<[u8; 3], u8> = HashMap::new();
    let mut palette = Vec::new();
    let mut pixels = Vec::with_capacity(image.data.len());
    for p in &image.data {
        let colour = [p[0], p[1], p[2]];
        let index = match index_of.get(&colour) {
            Some(index) => *index,
            None => {
                let index = u8::try_from(index_of.len()).ok()?;
                index_of.insert(colour, index);
                palette.extend(colour);
                index
            }
        };
        pixels.push(index);
    }
    // a GIF frame has at least one colour, even with no pixels
    if palette.is_empty() {
        palette.extend([0, 0, 0]);
    }
    Some(Indexed { palette, pixels })
}

/// The frame in a fitted palette, each pixel's rounding error spread over its neighbours to come.
fn diffused(image: &Rgba8) -> Indexed {
    let opaque: Vec<u8> = image.data.iter().flat_map(|p| [p[0], p[1], p[2], 255]).collect();
    let sampling = if image.data.len() < SMALL_FRAME { 1 } else { SAMPLING };
    let net = NeuQuant::new(sampling, COLOURS, &opaque);
    let palette = net.color_map_rgb();
    let width = image.width.max(1);
    let mut pixels = Vec::with_capacity(image.data.len());
    // the error owed to this row and to the next, with a spare cell at each end
    let mut owed = vec![[0f32; 3]; width + 2];
    let mut owed_below = vec![[0f32; 3]; width + 2];
    for row in image.data.chunks(width) {
        for (x, p) in row.iter().enumerate() {
            let wanted = [0, 1, 2].map(|c| (f32::from(p[c]) + owed[x + 1][c]).clamp(0.0, 255.0));
            let index = net.index_of(&[wanted[0] as u8, wanted[1] as u8, wanted[2] as u8, 255]);
            let got = palette.get(index * 3..index * 3 + 3).unwrap_or(&[0, 0, 0]);
            for c in 0..3 {
                let error = wanted[c] - f32::from(got[c]);
                owed[x + 2][c] += error * 7.0 / 16.0;
                owed_below[x][c] += error * 3.0 / 16.0;
                owed_below[x + 1][c] += error * 5.0 / 16.0;
                owed_below[x + 2][c] += error * 1.0 / 16.0;
            }
            pixels.push(index as u8);
        }
        std::mem::swap(&mut owed, &mut owed_below);
        owed_below.fill([0.0; 3]);
    }
    Indexed { palette, pixels }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn colour_at(frame: &Indexed, i: usize) -> [u8; 3] {
        let at = usize::from(frame.pixels[i]) * 3;
        [frame.palette[at], frame.palette[at + 1], frame.palette[at + 2]]
    }

    /// A smooth picture with far more than 256 colours.
    fn gradient(w: usize, h: usize) -> Rgba8 {
        Rgba8::from_fn(w, h, |x, y| [(x * 255 / (w - 1)) as u8, (y * 255 / (h - 1)) as u8, ((x + y) * 255 / (w + h - 2)) as u8, 255])
    }

    #[test]
    fn a_frame_of_few_colours_keeps_them_exactly() {
        let image = Rgba8::from_fn(20, 10, |x, y| [(x * 12) as u8, (y * 25) as u8, 7, 255]);
        let frame = quantize(&image);
        assert_eq!(frame.palette.len(), 200 * 3);
        for (i, p) in image.data.iter().enumerate() {
            assert_eq!(colour_at(&frame, i), [p[0], p[1], p[2]]);
        }
    }

    #[test]
    fn transparency_is_dropped() {
        let frame = quantize(&Rgba8::filled(2, 2, [10, 20, 30, 0]));
        assert_eq!(frame.palette, [10, 20, 30]);
        assert_eq!(frame.pixels, [0; 4]);
    }

    #[test]
    fn an_empty_frame_still_has_a_colour() {
        let frame = quantize(&Rgba8::filled(0, 0, [0; 4]));
        assert_eq!((frame.palette.len(), frame.pixels.len()), (3, 0));
    }

    #[test]
    fn a_photo_gets_256_colours_and_one_index_per_pixel() {
        let image = gradient(96, 64);
        let frame = quantize(&image);
        assert_eq!(frame.palette.len(), COLOURS * 3);
        assert_eq!(frame.pixels.len(), 96 * 64);
    }

    /// A procedural demo photo, as 8-bit sRGB-like pixels.
    fn demo_photo(max_edge: usize) -> Rgba8 {
        let scene = lightcraft_scenes::demo_library().into_iter().next().unwrap();
        let linear = scene.render_fit_serial(max_edge);
        let level = |v: f32| (v.clamp(0.0, 1.0).powf(1.0 / 2.2) * 255.0).round() as u8;
        let data = linear.data.iter().map(|p| [level(p[0]), level(p[1]), level(p[2]), 255]).collect();
        Rgba8 { width: linear.width, height: linear.height, data }
    }

    /// The largest difference, over the three channels, between the two pictures' averages of an 8 × 8 block.
    fn block_error(image: &Rgba8, frame: &Indexed, bx: usize, by: usize) -> f64 {
        let mut sum = [0f64; 3];
        for y in by..by + 8 {
            for x in bx..bx + 8 {
                let i = y * image.width + x;
                let got = colour_at(frame, i);
                for c in 0..3 {
                    sum[c] += f64::from(got[c]) - f64::from(image.data[i][c]);
                }
            }
        }
        sum.iter().map(|s| (s / 64.0).abs()).fold(0.0, f64::max)
    }

    #[test]
    fn diffusion_keeps_a_photos_local_average_colour() {
        for max_edge in [160, 400] {
            let image = demo_photo(max_edge);
            let frame = quantize(&image);
            let blocks: Vec<f64> = (0..image.height - 8)
                .step_by(8)
                .flat_map(|by| (0..image.width - 8).step_by(8).map(move |bx| (bx, by)))
                .map(|(bx, by)| block_error(&image, &frame, bx, by))
                .collect();
            let mean = blocks.iter().sum::<f64>() / blocks.len() as f64;
            // measured 0.3–0.6 levels on the demo photos; plain nearest-colour mapping gives several
            assert!(mean < 1.5, "{max_edge} px: blocks are off by {mean:.2} levels on average");
        }
    }

    #[test]
    fn the_same_frame_reduces_the_same_way_twice() {
        let image = gradient(64, 48);
        assert_eq!(quantize(&image), quantize(&image));
    }
}
