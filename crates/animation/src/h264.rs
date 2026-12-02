//! Still pictures as an H.264 stream, written from the specification (ITU-T Rec. H.264).
//!
//! A sequence of photos needs two kinds of frame and no more:
//! - a **picture** stores a photo exactly: every macroblock is `I_PCM`, raw samples;
//! - a **hold** shows the picture before it for one more frame: a P slice whose macroblocks are
//!   all skipped, a few bytes long.
//!
//! So there is no prediction, transform or entropy coder here, and nothing is lost between the
//! photo's 4:2:0 samples and the decoder. The price is size: a picture takes 1.5 bytes per pixel.

const MACROBLOCK: usize = 16;
/// Luma, then two quarter-size chroma blocks.
const MACROBLOCK_BYTES: usize = 256 + 64 + 64;
/// Baseline, and flagged as decodable by a Constrained Baseline or Main decoder too.
const PROFILE: u8 = 66;
const PROFILE_COMPATIBILITY: u8 = 0b1100_0000;
/// Level 4: frames of up to 8192 macroblocks, which covers 1080 × 1920 at 30 frames a second.
const LEVEL: u8 = 40;
/// The most macroblocks a frame of this level has.
pub const MACROBLOCKS_MAX: usize = 8192;
/// `frame_num` is written in 4 bits and wraps.
const FRAME_NUM_MODULUS: u32 = 16;
/// Colour primaries, transfer characteristics and matrix coefficients: BT.709 primaries and
/// matrix, with the sRGB curve the photos' samples are in. Players that manage colour then show
/// the photo's own tones; tagged with the BT.709 curve, Apple's players lighten the midtones.
pub const COLOUR: [u8; 3] = [1, 13, 1];

const NAL_HOLD: u8 = 1;
const NAL_PICTURE: u8 = 5;
const NAL_SEQUENCE_PARAMETERS: u8 = 7;
const NAL_PICTURE_PARAMETERS: u8 = 8;
/// `nal_ref_idc`: every frame here is one a later frame refers to.
const REFERENCE: u8 = 3;

/// `mb_type` of `I_PCM` in an I slice.
const MB_TYPE_PCM: u32 = 25;
/// Slice types that promise every slice of the picture has the same type.
const SLICE_TYPE_P: u32 = 5;
const SLICE_TYPE_I: u32 = 7;

/// Bits written most significant first, as the specification's `u(n)`, `ue(v)` and `se(v)`.
#[derive(Default)]
struct Bits {
    bytes: Vec<u8>,
    /// Bits of the last byte still unwritten; 0 when the writer is on a byte boundary.
    free: u8,
}

impl Bits {
    fn u(&mut self, count: u8, value: u32) {
        for bit in (0..count).rev() {
            self.flag((value >> bit) & 1 == 1);
        }
    }

    fn flag(&mut self, on: bool) {
        if self.free == 0 {
            self.bytes.push(0);
            self.free = 8;
        }
        self.free -= 1;
        if on && let Some(last) = self.bytes.last_mut() {
            *last |= 1 << self.free;
        }
    }

    /// Exp-Golomb: `value + 1` in binary, after as many zeros as it has bits less one.
    fn ue(&mut self, value: u32) {
        let code = u64::from(value) + 1;
        let length = 64 - code.leading_zeros();
        for _ in 1..length {
            self.flag(false);
        }
        for bit in (0..length).rev() {
            self.flag((code >> bit) & 1 == 1);
        }
    }

    /// Signed Exp-Golomb of 0, the one signed value written here.
    fn se_zero(&mut self) {
        self.ue(0);
    }

    /// Whole bytes, starting on the next byte boundary.
    fn whole_bytes(&mut self, bytes: &[u8]) {
        self.free = 0;
        self.bytes.extend_from_slice(bytes);
    }

    /// `rbsp_trailing_bits`: a one, then zeros to the byte boundary.
    fn finish(mut self) -> Vec<u8> {
        self.flag(true);
        self.bytes
    }
}

/// A NAL unit: its header byte, then the payload with an `03` put after every two zero bytes that
/// a byte of 0 to 3 follows, so that no start code appears inside it.
fn nal(kind: u8, payload: &[u8]) -> Vec<u8> {
    let mut unit = Vec::with_capacity(payload.len() + payload.len() / 256 + 2);
    unit.push(REFERENCE << 5 | kind);
    let mut zeros = 0;
    for &byte in payload {
        if zeros >= 2 && byte <= 3 {
            unit.push(3);
            zeros = 0;
        }
        unit.push(byte);
        zeros = if byte == 0 { zeros + 1 } else { 0 };
    }
    unit
}

/// The frame size [`Stream::new`] refused.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Unsupported {
    pub width: usize,
    pub height: usize,
}

/// One video's parameter sets, and what its slice headers count.
pub struct Stream {
    width: usize,
    height: usize,
    frames_per_second: u32,
    /// Pictures written so far: two pictures in a row must not carry the same `idr_pic_id`.
    pictures: u32,
    /// Frames since the last picture.
    held: u32,
}

impl Stream {
    /// A stream of `width` × `height` frames: each side even (colour is stored at half size) and
    /// the frame within the level's [`MACROBLOCKS_MAX`].
    pub fn new(width: usize, height: usize, frames_per_second: u32) -> Result<Stream, Unsupported> {
        let stream = Stream { width, height, frames_per_second, pictures: 0, held: 0 };
        let even = width.is_multiple_of(2) && height.is_multiple_of(2);
        let fits = width > 0 && height > 0 && stream.macroblocks() <= MACROBLOCKS_MAX;
        if even && fits { Ok(stream) } else { Err(Unsupported { width, height }) }
    }

    fn columns(&self) -> usize {
        self.width.div_ceil(MACROBLOCK)
    }

    fn rows(&self) -> usize {
        self.height.div_ceil(MACROBLOCK)
    }

    fn macroblocks(&self) -> usize {
        self.columns().saturating_mul(self.rows())
    }

    /// Bytes [`Self::picture`] takes, give or take a few.
    pub fn picture_bytes(&self) -> u64 {
        let type_and_alignment = 2;
        (self.macroblocks() * (MACROBLOCK_BYTES + type_and_alignment)) as u64
    }

    /// `profile_idc`, the compatibility flags and `level_idc`, as the MP4 file repeats them.
    pub fn profile(&self) -> [u8; 3] {
        [PROFILE, PROFILE_COMPATIBILITY, LEVEL]
    }

    /// The sequence and the picture parameter set, each as a NAL unit.
    pub fn parameter_sets(&self) -> (Vec<u8>, Vec<u8>) {
        (nal(NAL_SEQUENCE_PARAMETERS, &self.sequence_parameters()), nal(NAL_PICTURE_PARAMETERS, &picture_parameters()))
    }

    fn sequence_parameters(&self) -> Vec<u8> {
        let mut b = Bits::default();
        for byte in self.profile() {
            b.u(8, u32::from(byte));
        }
        b.ue(0); // seq_parameter_set_id
        b.ue(0); // log2_max_frame_num_minus4: FRAME_NUM_MODULUS is 16
        b.ue(2); // pic_order_cnt_type: frames are shown in the order they are stored
        b.ue(1); // max_num_ref_frames: a hold refers to the frame before it
        b.flag(false); // gaps_in_frame_num_value_allowed_flag
        b.ue(self.columns().saturating_sub(1) as u32); // pic_width_in_mbs_minus1
        b.ue(self.rows().saturating_sub(1) as u32); // pic_height_in_map_units_minus1
        b.flag(true); // frame_mbs_only_flag
        b.flag(true); // direct_8x8_inference_flag
        self.cropping(&mut b);
        b.flag(true); // vui_parameters_present_flag
        self.usability(&mut b);
        b.finish()
    }

    /// The part of the last macroblocks beyond the frame, in chroma samples (half the luma).
    fn cropping(&self, b: &mut Bits) {
        let right = self.columns() * MACROBLOCK - self.width;
        let bottom = self.rows() * MACROBLOCK - self.height;
        b.flag(right + bottom > 0);
        if right + bottom > 0 {
            for offset in [0, right / 2, 0, bottom / 2] {
                b.ue(offset as u32);
            }
        }
    }

    /// Video usability information: the colour the samples are in, the frame rate, and that
    /// frames need no reordering or buffering beyond the one a hold refers to.
    fn usability(&self, b: &mut Bits) {
        b.flag(false); // aspect_ratio_info_present_flag
        b.flag(false); // overscan_info_present_flag
        b.flag(true); // video_signal_type_present_flag
        b.u(3, 5); // video_format: unspecified
        b.flag(false); // video_full_range_flag: 16 to 235
        b.flag(true); // colour_description_present_flag
        for code in COLOUR {
            b.u(8, u32::from(code));
        }
        b.flag(false); // chroma_loc_info_present_flag
        b.flag(true); // timing_info_present_flag
        b.u(32, 1); // num_units_in_tick
        b.u(32, self.frames_per_second.saturating_mul(2)); // time_scale: two ticks a frame
        b.flag(true); // fixed_frame_rate_flag
        b.flag(false); // nal_hrd_parameters_present_flag
        b.flag(false); // vcl_hrd_parameters_present_flag
        b.flag(false); // pic_struct_present_flag
        b.flag(true); // bitstream_restriction_flag
        b.flag(true); // motion_vectors_over_pic_boundaries_flag
        b.ue(0); // max_bytes_per_pic_denom: no limit
        b.ue(0); // max_bits_per_mb_denom: no limit
        b.ue(16); // log2_max_mv_length_horizontal
        b.ue(16); // log2_max_mv_length_vertical
        b.ue(0); // max_num_reorder_frames
        b.ue(1); // max_dec_frame_buffering
    }

    /// The samples of a picture in the order a slice stores them ([`Self::picture`] takes them):
    /// macroblock by macroblock, each one's luma, then its two colour blocks. Pixels beyond the
    /// frame's edge repeat the edge. `pixels` holds `width × height` RGBA values in rows from the
    /// top; missing ones are black.
    pub fn samples(&self, pixels: &[[u8; 4]]) -> Vec<u8> {
        let mut samples = Vec::with_capacity(self.macroblocks() * MACROBLOCK_BYTES);
        let at = |x: usize, y: usize| {
            let (x, y) = (x.min(self.width - 1), y.min(self.height - 1));
            pixels.get(y * self.width + x).copied().unwrap_or([0, 0, 0, 255])
        };
        for (row, column) in grid(self.rows(), self.columns()) {
            let (left, top) = (column * MACROBLOCK, row * MACROBLOCK);
            for (y, x) in grid(MACROBLOCK, MACROBLOCK) {
                samples.push(luma(at(left + x, top + y)));
            }
            for difference in [blue_difference, red_difference] {
                for (y, x) in grid(MACROBLOCK / 2, MACROBLOCK / 2) {
                    let quad = [(0, 0), (1, 0), (0, 1), (1, 1)].map(|(dx, dy)| at(left + 2 * x + dx, top + 2 * y + dy));
                    samples.push(difference(mean(quad)));
                }
            }
        }
        samples
    }

    /// A picture: the NAL unit of an IDR slice holding `samples` ([`Self::samples`]).
    pub fn picture(&mut self, samples: &[u8]) -> Vec<u8> {
        let mut b = Bits::default();
        b.ue(0); // first_mb_in_slice
        b.ue(SLICE_TYPE_I);
        b.ue(0); // pic_parameter_set_id
        b.u(4, 0); // frame_num
        b.ue(self.pictures % 2); // idr_pic_id
        b.flag(false); // no_output_of_prior_pics_flag
        b.flag(false); // long_term_reference_flag
        b.se_zero(); // slice_qp_delta
        b.ue(1); // disable_deblocking_filter_idc: off
        for macroblock in samples.chunks(MACROBLOCK_BYTES) {
            b.ue(MB_TYPE_PCM);
            b.whole_bytes(macroblock); // after pcm_alignment_zero_bit
        }
        self.pictures = self.pictures.wrapping_add(1);
        self.held = 0;
        nal(NAL_PICTURE, &b.finish())
    }

    /// One more frame of the picture before: the NAL unit of a P slice that skips every macroblock.
    pub fn hold(&mut self) -> Vec<u8> {
        self.held = (self.held + 1) % FRAME_NUM_MODULUS;
        let mut b = Bits::default();
        b.ue(0); // first_mb_in_slice
        b.ue(SLICE_TYPE_P);
        b.ue(0); // pic_parameter_set_id
        b.u(4, self.held); // frame_num
        b.flag(false); // num_ref_idx_active_override_flag
        b.flag(false); // ref_pic_list_modification_flag_l0
        b.flag(false); // adaptive_ref_pic_marking_mode_flag
        b.se_zero(); // slice_qp_delta
        b.ue(1); // disable_deblocking_filter_idc: off
        b.ue(self.macroblocks() as u32); // mb_skip_run
        nal(NAL_HOLD, &b.finish())
    }
}

fn picture_parameters() -> Vec<u8> {
    let mut b = Bits::default();
    b.ue(0); // pic_parameter_set_id
    b.ue(0); // seq_parameter_set_id
    b.flag(false); // entropy_coding_mode_flag: CAVLC
    b.flag(false); // bottom_field_pic_order_in_frame_present_flag
    b.ue(0); // num_slice_groups_minus1
    b.ue(0); // num_ref_idx_l0_default_active_minus1
    b.ue(0); // num_ref_idx_l1_default_active_minus1
    b.flag(false); // weighted_pred_flag
    b.u(2, 0); // weighted_bipred_idc
    b.se_zero(); // pic_init_qp_minus26
    b.se_zero(); // pic_init_qs_minus26
    b.se_zero(); // chroma_qp_index_offset
    b.flag(true); // deblocking_filter_control_present_flag: slices turn the filter off
    b.flag(false); // constrained_intra_pred_flag
    b.flag(false); // redundant_pic_cnt_present_flag
    b.finish()
}

/// `(row, column)` of every cell of a grid, row by row.
fn grid(rows: usize, columns: usize) -> impl Iterator<Item = (usize, usize)> {
    (0..rows).flat_map(move |row| (0..columns).map(move |column| (row, column)))
}

/// Red, green and blue of a pixel, each 0 to 1.
fn unit(pixel: [u8; 4]) -> [f64; 3] {
    [0, 1, 2].map(|channel| f64::from(pixel[channel]) / 255.0)
}

/// The average colour of four pixels.
fn mean(pixels: [[u8; 4]; 4]) -> [f64; 3] {
    let sum = pixels.iter().map(|pixel| unit(*pixel)).fold([0.0; 3], |sum, rgb| [sum[0] + rgb[0], sum[1] + rgb[1], sum[2] + rgb[2]]);
    sum.map(|channel| channel / 4.0)
}

/// BT.709 luma of red, green and blue.
fn brightness([red, green, blue]: [f64; 3]) -> f64 {
    0.2126 * red + 0.7152 * green + 0.0722 * blue
}

/// Limited range: 16 is black and 235 white.
fn luma(pixel: [u8; 4]) -> u8 {
    (16.0 + 219.0 * brightness(unit(pixel))).round().clamp(16.0, 235.0) as u8
}

fn blue_difference(rgb: [f64; 3]) -> u8 {
    difference((rgb[2] - brightness(rgb)) / 1.8556)
}

fn red_difference(rgb: [f64; 3]) -> u8 {
    difference((rgb[0] - brightness(rgb)) / 1.5748)
}

/// A colour difference of -0.5 to 0.5 as a sample of 16 to 240, with no colour at 128.
fn difference(value: f64) -> u8 {
    (128.0 + 224.0 * value).round().clamp(16.0, 240.0) as u8
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Reads back what [`Bits`] wrote.
    struct Reader<'a> {
        bytes: &'a [u8],
        at: usize,
    }

    impl Reader<'_> {
        fn u(&mut self, count: u8) -> u32 {
            (0..count).fold(0, |value, _| {
                let bit = self.bytes[self.at / 8] >> (7 - self.at % 8) & 1;
                self.at += 1;
                value << 1 | u32::from(bit)
            })
        }

        fn ue(&mut self) -> u32 {
            let mut zeros = 0;
            while self.u(1) == 0 {
                zeros += 1;
            }
            (1 << zeros) - 1 + self.u(zeros)
        }
    }

    /// The payload of a NAL unit: without its header byte and the bytes that prevent start codes.
    fn payload(unit: &[u8]) -> Vec<u8> {
        let mut out = Vec::new();
        let mut zeros = 0;
        for &byte in &unit[1..] {
            if zeros >= 2 && byte == 3 {
                zeros = 0;
                continue;
            }
            zeros = if byte == 0 { zeros + 1 } else { 0 };
            out.push(byte);
        }
        out
    }

    fn flat(stream: &Stream, colour: [u8; 3]) -> Vec<u8> {
        stream.samples(&vec![[colour[0], colour[1], colour[2], 255]; stream.width * stream.height])
    }

    #[test]
    fn bits_are_written_as_the_specification_codes_them() {
        let mut b = Bits::default();
        b.u(3, 0b101);
        for value in [0, 1, 2, 7, 25] {
            b.ue(value);
        }
        // 101 | 1 | 010 | 011 | 0001000 | 000011010 | then the stop bit and padding
        assert_eq!(b.finish(), [0b1011_0100, 0b1100_0100, 0b0000_0110, 0b1010_0000]);
    }

    #[test]
    fn exp_golomb_codes_read_back() {
        let values = [0, 1, 2, 3, 6, 7, 8, 25, 254, 255, 8160, u32::from(u16::MAX), u32::MAX - 1];
        let mut b = Bits::default();
        values.iter().for_each(|v| b.ue(*v));
        let bytes = b.finish();
        let mut r = Reader { bytes: &bytes, at: 0 };
        assert_eq!(values.map(|_| r.ue()), values);
    }

    #[test]
    fn no_start_code_can_appear_inside_a_unit() {
        let unit = nal(NAL_PICTURE, &[0, 0, 0, 0, 0, 1, 0, 0, 2, 0, 0, 3, 0, 0, 4, 0, 0]);
        assert_eq!(unit[1..], [0, 0, 3, 0, 0, 3, 0, 1, 0, 0, 3, 2, 0, 0, 3, 3, 0, 0, 4, 0, 0]);
        assert_eq!(payload(&unit), [0, 0, 0, 0, 0, 1, 0, 0, 2, 0, 0, 3, 0, 0, 4, 0, 0]);
        assert!(!unit.windows(3).any(|w| w[0] == 0 && w[1] == 0 && w[2] <= 2));
    }

    #[test]
    fn the_sequence_parameters_give_the_frame_size_by_macroblocks_and_cropping() {
        let stream = Stream::new(1080, 1920, 30).unwrap();
        let (unit, _) = stream.parameter_sets();
        assert_eq!(unit[0], 0x67, "a sequence parameter set, as a reference");
        let bytes = payload(&unit);
        let mut r = Reader { bytes: &bytes, at: 0 };
        assert_eq!([r.u(8), r.u(8), r.u(8)], [66, 0b1100_0000, 40], "profile, compatibility, level");
        assert_eq!([r.ue(), r.ue(), r.ue(), r.ue()], [0, 0, 2, 1], "id, frame_num bits, order type, reference frames");
        assert_eq!(r.u(1), 0);
        assert_eq!([r.ue() + 1, r.ue() + 1], [68, 120], "macroblocks across and down");
        assert_eq!([r.u(1), r.u(1), r.u(1)], [1, 1, 1], "frames only, 8×8 inference, cropped");
        assert_eq!([r.ue(), r.ue(), r.ue(), r.ue()], [0, 4, 0, 0], "68 × 16 = 1088: 8 pixels off the right, in half pixels");
        assert_eq!([r.u(1), r.u(1), r.u(1), r.u(1)], [1, 0, 0, 1], "usability information with the signal type");
        assert_eq!([r.u(3), r.u(1), r.u(1)], [5, 0, 1], "limited range, colour described");
        assert_eq!([r.u(8), r.u(8), r.u(8)], [1, 13, 1], "BT.709 primaries, sRGB curve, BT.709 matrix");
        assert_eq!([r.u(1), r.u(1)], [0, 1]);
        assert_eq!([r.u(32), r.u(32), r.u(1)], [1, 60, 1], "30 frames a second, fixed");
    }

    #[test]
    fn a_frame_of_whole_macroblocks_is_not_cropped() {
        let stream = Stream::new(32, 16, 30).unwrap();
        let bytes = payload(&stream.parameter_sets().0);
        let mut r = Reader { bytes: &bytes, at: 24 };
        let _ = [r.ue(), r.ue(), r.ue(), r.ue(), r.u(1)];
        assert_eq!([r.ue() + 1, r.ue() + 1], [2, 1]);
        assert_eq!([r.u(1), r.u(1), r.u(1)], [1, 1, 0]);
    }

    #[test]
    fn a_frame_too_large_odd_or_empty_is_refused() {
        assert!(Stream::new(1920, 1080, 30).is_ok());
        assert!(Stream::new(1080, 1920, 30).is_ok());
        for (width, height) in [(0, 16), (16, 0), (15, 16), (16, 15), (1936, 1088), (usize::MAX - 1, usize::MAX - 1)] {
            assert_eq!(Stream::new(width, height, 30).err(), Some(Unsupported { width, height }), "{width} × {height}");
        }
    }

    #[test]
    fn samples_are_limited_range_bt709_macroblock_by_macroblock() {
        let stream = Stream::new(16, 16, 30).unwrap();
        let block = |colour| flat(&stream, colour);
        let parts = |samples: &[u8]| (samples[0], samples[256], samples[320]);
        assert_eq!(block([0, 0, 0]).len(), 384);
        assert_eq!(parts(&block([0, 0, 0])), (16, 128, 128));
        assert_eq!(parts(&block([255, 255, 255])), (235, 128, 128));
        assert_eq!(parts(&block([255, 0, 0])), (63, 102, 240));
        assert_eq!(parts(&block([0, 255, 0])), (173, 42, 26));
        assert_eq!(parts(&block([0, 0, 255])), (32, 240, 118));
    }

    #[test]
    fn samples_follow_the_pixels_and_repeat_the_edge_beyond_the_frame() {
        // 18 × 2: two macroblocks across, the second 2 pixels of picture and 14 of repeated edge
        let stream = Stream::new(18, 2, 30).unwrap();
        let mut pixels = vec![[0, 0, 0, 255]; 18 * 2];
        pixels[17] = [255, 255, 255, 255];
        pixels[18 + 17] = [255, 255, 255, 255];
        let samples = stream.samples(&pixels);
        assert_eq!(samples.len(), 2 * 384);
        let second = &samples[384..];
        assert_eq!(second[..16], [16, 235, 235, 235, 235, 235, 235, 235, 235, 235, 235, 235, 235, 235, 235, 235]);
        assert_eq!(second[15 * 16..16 * 16], second[..16], "the last row repeats the bottom edge");
        assert_eq!(second[256], 128, "black and white average to grey, which has no colour");
        // pixels that are missing are black, not a crash
        assert_eq!(stream.samples(&[])[..2], [16, 16]);
    }

    #[test]
    fn a_picture_is_an_idr_slice_of_raw_macroblocks() {
        let mut stream = Stream::new(32, 16, 30).unwrap();
        let samples = flat(&stream, [255, 0, 0]);
        let unit = stream.picture(&samples);
        assert_eq!(unit[0], 0x65, "an IDR slice, as a reference");
        let bytes = payload(&unit);
        let mut r = Reader { bytes: &bytes, at: 0 };
        assert_eq!([r.ue(), r.ue(), r.ue()], [0, 7, 0], "first macroblock, I slice, parameter set");
        assert_eq!([r.u(4), r.ue(), r.u(2), r.ue(), r.ue()], [0, 0, 0, 0, 1], "frame 0, id 0, marking, QP, no deblocking");
        assert_eq!(r.ue(), 25, "I_PCM");
        let start = r.at.div_ceil(8);
        assert_eq!(bytes[start..start + 384], samples[..384]);
        let mut r = Reader { bytes: &bytes, at: (start + 384) * 8 };
        assert_eq!(r.ue(), 25, "the second macroblock");
        assert_eq!(*bytes.last().unwrap(), 0x80, "the stop bit");
        assert_eq!(bytes.len() as u64, stream.picture_bytes() + 3, "the size promised, and the slice header");
    }

    #[test]
    fn pictures_in_a_row_carry_different_ids() {
        let mut stream = Stream::new(16, 16, 30).unwrap();
        let samples = flat(&stream, [9, 9, 9]);
        let ids: Vec<u32> = (0..3)
            .map(|_| {
                let bytes = payload(&stream.picture(&samples));
                let mut r = Reader { bytes: &bytes, at: 0 };
                let _ = [r.ue(), r.ue(), r.ue(), r.u(4)];
                r.ue()
            })
            .collect();
        assert_eq!(ids, [0, 1, 0]);
    }

    #[test]
    fn a_hold_skips_every_macroblock_and_counts_frames_from_the_picture() {
        let mut stream = Stream::new(1080, 1920, 30).unwrap();
        let samples = flat(&stream, [0, 0, 0]);
        let mut frame_numbers = Vec::new();
        for _ in 0..2 {
            stream.picture(&samples);
            for _ in 0..18 {
                let unit = stream.hold();
                assert_eq!(unit[0], 0x61, "a slice that is not IDR, as a reference");
                assert!(unit.len() < 8, "a hold is a few bytes");
                let bytes = payload(&unit);
                let mut r = Reader { bytes: &bytes, at: 0 };
                assert_eq!([r.ue(), r.ue(), r.ue()], [0, 5, 0], "first macroblock, P slice, parameter set");
                frame_numbers.push(r.u(4));
                assert_eq!([r.u(1), r.u(1), r.u(1), r.ue(), r.ue()], [0, 0, 0, 0, 1]);
                assert_eq!(r.ue(), 68 * 120, "every macroblock skipped");
            }
        }
        let after_a_picture = [1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 0, 1, 2];
        assert_eq!(frame_numbers, [after_a_picture, after_a_picture].concat());
    }
}
