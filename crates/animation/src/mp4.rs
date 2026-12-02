//! An MP4 file holding one H.264 video track, written from ISO/IEC 14496-12 (the file) and
//! 14496-15 (H.264 inside it).
//!
//! Frames are written as they arrive and the index (`moov`) follows them, so only the index is
//! held in memory: four bytes a frame.

use std::io::{self, Seek, SeekFrom, Write};

/// Offsets and sizes in the file are 32 bits wide.
pub const FILE_BYTES_MAX: u64 = u32::MAX as u64;
const MDAT_HEADER_BYTES: u64 = 8;
/// Each frame is stored after its length.
pub const LENGTH_BYTES: u64 = 4;
/// Units of time per second, for the file and its track alike: a whole number of them per frame
/// at 24, 25, 30 and 60 frames a second.
const TIMESCALE: u32 = 600;
const IDENTITY_MATRIX: [u32; 9] = [0x0001_0000, 0, 0, 0, 0x0001_0000, 0, 0, 0, 0x4000_0000];

/// What the index says about the video beyond its frames.
pub struct Track {
    pub width: u16,
    pub height: u16,
    pub frames_per_second: u32,
    /// `profile_idc`, the compatibility flags and `level_idc` of the stream.
    pub profile: [u8; 3],
    /// The sequence and the picture parameter set, each as a NAL unit.
    pub parameter_sets: (Vec<u8>, Vec<u8>),
    /// Colour primaries, transfer characteristics and matrix coefficients, as the stream has them.
    pub colour: [u8; 3],
}

impl Track {
    fn frame_ticks(&self) -> u32 {
        TIMESCALE / self.frames_per_second.max(1)
    }
}

#[derive(Debug)]
pub enum Mp4Error {
    Io(io::Error),
    /// The file would pass [`FILE_BYTES_MAX`].
    TooLarge,
}

impl From<io::Error> for Mp4Error {
    fn from(error: io::Error) -> Self {
        Mp4Error::Io(error)
    }
}

/// An MP4 file being written.
pub struct Mp4Writer<W: Write + Seek> {
    out: W,
    mdat_start: u64,
    /// The size of every frame written, in order.
    sizes: Vec<u32>,
    /// The frames a player may start at, counted from 1.
    sync: Vec<u32>,
    /// Bytes of `mdat` so far, its header included.
    bytes: u64,
}

impl<W: Write + Seek> Mp4Writer<W> {
    pub fn new(mut out: W) -> Result<Self, Mp4Error> {
        let mut brands = Vec::from(*b"isom");
        brands.extend(0x200u32.to_be_bytes());
        brands.extend(b"isomiso2avc1mp41");
        out.write_all(&atom(b"ftyp", &brands))?;
        let mdat_start = out.stream_position()?;
        out.write_all(&atom(b"mdat", &[]))?;
        Ok(Mp4Writer { out, mdat_start, sizes: Vec::new(), sync: Vec::new(), bytes: MDAT_HEADER_BYTES })
    }

    /// A frame a player may start at: a picture that needs no other.
    pub fn sync_frame(&mut self, unit: &[u8]) -> Result<(), Mp4Error> {
        self.frame(unit)?;
        self.sync.push(self.sizes.len() as u32);
        Ok(())
    }

    /// One frame: a NAL unit.
    pub fn frame(&mut self, unit: &[u8]) -> Result<(), Mp4Error> {
        let size = unit.len() as u64 + LENGTH_BYTES;
        self.check_room(size)?;
        self.out.write_all(&(unit.len() as u32).to_be_bytes())?;
        self.out.write_all(unit)?;
        self.sizes.push(size as u32);
        self.bytes += size;
        Ok(())
    }

    fn check_room(&self, more: u64) -> Result<(), Mp4Error> {
        let end = self.mdat_start.saturating_add(self.bytes).saturating_add(more);
        if end > FILE_BYTES_MAX { Err(Mp4Error::TooLarge) } else { Ok(()) }
    }

    /// Write the index and hand the writer back.
    pub fn finish(mut self, track: &Track) -> Result<W, Mp4Error> {
        let index = self.index(track);
        self.check_room(index.len() as u64)?;
        self.out.write_all(&index)?;
        self.out.seek(SeekFrom::Start(self.mdat_start))?;
        self.out.write_all(&(self.bytes as u32).to_be_bytes())?;
        self.out.seek(SeekFrom::End(0))?;
        self.out.flush()?;
        Ok(self.out)
    }

    fn duration(&self, track: &Track) -> u32 {
        (self.sizes.len() as u32).saturating_mul(track.frame_ticks())
    }

    /// `moov`: the file's header and its one track.
    fn index(&self, track: &Track) -> Vec<u8> {
        let normal_rate = 0x0001_0000;
        let mut header = full(0, 0);
        header.extend(words(&[0, 0, TIMESCALE, self.duration(track), normal_rate]));
        header.extend([1, 0]); // volume
        header.extend([0; 10]);
        header.extend(words(&IDENTITY_MATRIX));
        header.extend([0; 24]);
        header.extend(words(&[2])); // next_track_ID
        atoms(b"moov", &[atom(b"mvhd", &header), self.track(track)])
    }

    fn track(&self, track: &Track) -> Vec<u8> {
        let (enabled_and_in_the_movie, id) = (3, 1);
        let mut header = full(0, enabled_and_in_the_movie);
        header.extend(words(&[0, 0, id, 0, self.duration(track), 0, 0, 0, 0]));
        header.extend(words(&IDENTITY_MATRIX));
        header.extend(words(&[u32::from(track.width) << 16, u32::from(track.height) << 16]));
        atoms(b"trak", &[atom(b"tkhd", &header), self.media(track)])
    }

    fn media(&self, track: &Track) -> Vec<u8> {
        let undetermined_language = 0x55C4_0000;
        let mut header = full(0, 0);
        header.extend(words(&[0, 0, TIMESCALE, self.duration(track), undetermined_language]));
        let mut handler = full(0, 0);
        handler.extend(words(&[0]));
        handler.extend(b"vide");
        handler.extend([0; 12]);
        handler.extend(b"VideoHandler\0");
        atoms(b"mdia", &[atom(b"mdhd", &header), atom(b"hdlr", &handler), self.media_information(track)])
    }

    fn media_information(&self, track: &Track) -> Vec<u8> {
        let mut video_header = full(0, 1);
        video_header.extend([0; 8]);
        let data_is_in_this_file = full(0, 1);
        let mut references = table(&[1]);
        references.extend(atom(b"url ", &data_is_in_this_file));
        atoms(b"minf", &[atom(b"vmhd", &video_header), atoms(b"dinf", &[atom(b"dref", &references)]), self.sample_table(track)])
    }

    /// `stbl`: what the frames are, how long each lasts, and where each is.
    fn sample_table(&self, track: &Track) -> Vec<u8> {
        let count = self.sizes.len() as u32;
        let mut descriptions = table(&[1]);
        descriptions.extend(sample_entry(track));
        let mut sync = vec![self.sync.len() as u32];
        sync.extend(&self.sync);
        let mut sizes = vec![0, count];
        sizes.extend(&self.sizes);
        let first_frame = (self.mdat_start + MDAT_HEADER_BYTES) as u32;
        let tables = [
            atom(b"stsd", &descriptions),
            atom(b"stts", &table(&[1, count, track.frame_ticks()])),
            atom(b"stss", &table(&sync)),
            // one chunk holds every frame
            atom(b"stsc", &table(&[1, 1, count, 1])),
            atom(b"stsz", &table(&sizes)),
            atom(b"stco", &table(&[1, first_frame])),
        ];
        atoms(b"stbl", &tables)
    }
}

/// The `avc1` entry: the frame's size, the decoder's configuration, and the colour.
fn sample_entry(track: &Track) -> Vec<u8> {
    let dots_per_inch_72 = 0x0048_0000;
    let mut entry = vec![0; 6];
    entry.extend([0, 1]); // data_reference_index
    entry.extend([0; 16]);
    entry.extend(track.width.to_be_bytes());
    entry.extend(track.height.to_be_bytes());
    entry.extend(words(&[dots_per_inch_72, dots_per_inch_72, 0]));
    entry.extend([0, 1]); // frame_count
    entry.extend([0; 32]); // compressorname
    entry.extend([0, 24]); // depth
    entry.extend([0xFF, 0xFF]);
    entry.extend(atom(b"avcC", &decoder_configuration(track)));
    entry.extend(atom(b"colr", &colour(track)));
    atom(b"avc1", &entry)
}

fn decoder_configuration(track: &Track) -> Vec<u8> {
    let (sequence, picture) = &track.parameter_sets;
    let (four_byte_lengths, one_sequence_set, one_picture_set) = (0xFF, 0xE1, 1);
    let mut record = vec![1];
    record.extend(track.profile);
    record.extend([four_byte_lengths, one_sequence_set]);
    record.extend((sequence.len() as u16).to_be_bytes());
    record.extend(sequence);
    record.push(one_picture_set);
    record.extend((picture.len() as u16).to_be_bytes());
    record.extend(picture);
    record
}

/// The colour again, for players that read it from the file and not the stream; limited range.
fn colour(track: &Track) -> Vec<u8> {
    let mut colour = Vec::from(*b"nclx");
    colour.extend(track.colour.iter().flat_map(|code| u16::from(*code).to_be_bytes()));
    colour.push(0);
    colour
}

fn atom(kind: &[u8; 4], body: &[u8]) -> Vec<u8> {
    let mut atom = Vec::with_capacity(body.len() + 8);
    atom.extend((body.len() as u32 + 8).to_be_bytes());
    atom.extend(kind);
    atom.extend(body);
    atom
}

fn atoms(kind: &[u8; 4], children: &[Vec<u8>]) -> Vec<u8> {
    atom(kind, &children.concat())
}

/// The version and flags a "full" box starts with.
fn full(version: u8, flags: u32) -> Vec<u8> {
    (u32::from(version) << 24 | flags).to_be_bytes().to_vec()
}

fn words(values: &[u32]) -> Vec<u8> {
    values.iter().flat_map(|value| value.to_be_bytes()).collect()
}

/// A full box of 32-bit numbers.
fn table(values: &[u32]) -> Vec<u8> {
    let mut table = full(0, 0);
    table.extend(words(values));
    table
}

#[cfg(test)]
pub(crate) mod tests {
    use std::io::Cursor;

    use super::*;

    /// The body of the first box of type `path[0]` in `bytes`, then of `path[1]` inside that, …
    pub(crate) fn find<'a>(bytes: &'a [u8], path: &[&[u8; 4]]) -> &'a [u8] {
        let Some((kind, rest)) = path.split_first() else { return bytes };
        let mut at = 0;
        while at + 8 <= bytes.len() {
            let size = u32::from_be_bytes(bytes[at..at + 4].try_into().unwrap()) as usize;
            if &bytes[at + 4..at + 8] == *kind {
                return find(&bytes[at + 8..at + size], rest);
            }
            at += size;
        }
        panic!("no {:?} box", String::from_utf8_lossy(*kind));
    }

    /// The 32-bit numbers of a full box, after its version and flags.
    pub(crate) fn numbers(body: &[u8]) -> Vec<u32> {
        body[4..].as_chunks::<4>().0.iter().map(|word| u32::from_be_bytes(*word)).collect()
    }

    pub(crate) const STBL: [&[u8; 4]; 4] = [b"moov", b"trak", b"mdia", b"minf"];

    pub(crate) fn sample_table<'a>(file: &'a [u8], kind: &[u8; 4]) -> &'a [u8] {
        find(file, &[STBL[0], STBL[1], STBL[2], STBL[3], b"stbl", kind])
    }

    fn track() -> Track {
        Track {
            width: 1080,
            height: 1920,
            frames_per_second: 30,
            profile: [66, 0xC0, 40],
            parameter_sets: (vec![0x67, 1, 2, 3], vec![0x68, 9]),
            colour: [1, 13, 1],
        }
    }

    fn written() -> Vec<u8> {
        let mut file = Mp4Writer::new(Cursor::new(Vec::new())).unwrap();
        file.sync_frame(&[0x65, 1, 2, 3, 4, 5]).unwrap();
        file.frame(&[0x61, 7]).unwrap();
        file.frame(&[0x61, 8]).unwrap();
        file.sync_frame(&[0x65, 9, 9, 9]).unwrap();
        file.finish(&track()).unwrap().into_inner()
    }

    #[test]
    fn the_file_is_a_type_box_the_frames_and_the_index() {
        let file = written();
        assert_eq!(file[4..8], *b"ftyp");
        assert_eq!(find(&file, &[b"ftyp"])[..4], *b"isom");
        let frames = find(&file, &[b"mdat"]);
        assert_eq!(frames, [0, 0, 0, 6, 0x65, 1, 2, 3, 4, 5, 0, 0, 0, 2, 0x61, 7, 0, 0, 0, 2, 0x61, 8, 0, 0, 0, 4, 0x65, 9, 9, 9]);
        let end_of_frames = frames.as_ptr() as usize - file.as_ptr() as usize + frames.len();
        assert_eq!(file[end_of_frames + 4..end_of_frames + 8], *b"moov", "the index follows the frames");
    }

    #[test]
    fn the_index_says_where_each_frame_is_and_which_a_player_may_start_at() {
        let file = written();
        let frames_start = (find(&file, &[b"mdat"]).as_ptr() as usize - file.as_ptr() as usize) as u32;
        assert_eq!(numbers(sample_table(&file, b"stsz")), [0, 4, 10, 6, 6, 8], "each frame's size, its length included");
        assert_eq!(numbers(sample_table(&file, b"stss")), [2, 1, 4], "the pictures");
        assert_eq!(numbers(sample_table(&file, b"stsc")), [1, 1, 4, 1], "one chunk of four frames");
        assert_eq!(numbers(sample_table(&file, b"stco")), [1, frames_start]);
    }

    #[test]
    fn the_index_times_the_frames() {
        let file = written();
        assert_eq!(numbers(sample_table(&file, b"stts")), [1, 4, 20], "four frames of a thirtieth of a second");
        let movie = numbers(find(&file, &[b"moov", b"mvhd"]));
        assert_eq!(movie[2..4], [600, 80], "ticks a second, and four frames in ticks");
        let media = numbers(find(&file, &[b"moov", b"trak", b"mdia", b"mdhd"]));
        assert_eq!(media[2..4], [600, 80]);
        let track = numbers(find(&file, &[b"moov", b"trak", b"tkhd"]));
        assert_eq!((track[2], track[4]), (1, 80), "track 1, as long as the movie");
        assert_eq!(track[track.len() - 2..], [1080 << 16, 1920 << 16]);
    }

    #[test]
    fn the_index_describes_the_stream_to_the_decoder() {
        let file = written();
        let entry = &sample_table(&file, b"stsd")[8..];
        assert_eq!(entry[4..8], *b"avc1");
        assert_eq!(entry[8 + 24..8 + 28], [0x04, 0x38, 0x07, 0x80], "1080 × 1920");
        let boxes = &entry[8 + 78..];
        let configuration = find(boxes, &[b"avcC"]);
        assert_eq!(configuration, [1, 66, 0xC0, 40, 0xFF, 0xE1, 0, 4, 0x67, 1, 2, 3, 1, 0, 2, 0x68, 9]);
        assert_eq!(find(boxes, &[b"colr"]), [b'n', b'c', b'l', b'x', 0, 1, 0, 13, 0, 1, 0]);
        assert_eq!(find(&file, &[b"moov", b"trak", b"mdia", b"hdlr"])[8..12], *b"vide");
    }

    #[test]
    fn a_file_that_would_pass_4_gb_is_refused() {
        /// A writer that counts what it is given and keeps none of it.
        struct Nowhere(u64);
        impl Write for Nowhere {
            fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
                self.0 += bytes.len() as u64;
                Ok(bytes.len())
            }
            fn flush(&mut self) -> io::Result<()> {
                Ok(())
            }
        }
        impl Seek for Nowhere {
            fn seek(&mut self, _: SeekFrom) -> io::Result<u64> {
                Ok(self.0)
            }
        }
        let megabyte = vec![0x65; 1 << 20];
        let mut file = Mp4Writer::new(Nowhere(0)).unwrap();
        for _ in 0..4095 {
            file.frame(&megabyte).unwrap();
        }
        assert!(matches!(file.frame(&megabyte), Err(Mp4Error::TooLarge)));
        assert_eq!(file.sizes.len(), 4095, "the refused frame is not in the index");
    }
}
