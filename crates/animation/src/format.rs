//! The file formats an animation is written in, and what each does with a step's time and with
//! the plays.

use serde::{Deserialize, Serialize};

use crate::{Plays, Step, video_writer};

/// A file format for an animation.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Format {
    /// An animated GIF: 256 colours a frame, and a play count the viewer follows.
    Gif,
    /// An H.264 video in an MP4 file: full colour, without sound.
    Mp4,
}

impl Format {
    pub const ALL: [Format; 2] = [Format::Gif, Format::Mp4];

    /// The name the format has in commands, and the extension of its files.
    pub fn extension(self) -> &'static str {
        match self {
            Format::Gif => "gif",
            Format::Mp4 => "mp4",
        }
    }

    /// The format a file of this name is in, by its extension.
    pub fn of_path(path: &str) -> Option<Format> {
        let (_, extension) = path.rsplit_once('.')?;
        Format::ALL.into_iter().find(|format| extension.eq_ignore_ascii_case(format.extension()))
    }

    /// Seconds the format shows `step` for: a GIF counts hundredths of a second, a video frames.
    pub fn seconds(self, step: &Step) -> f64 {
        match self {
            Format::Gif => f64::from(step.delay()) / 100.0,
            Format::Mp4 => f64::from(video_writer::frames(step)) / f64::from(video_writer::FRAMES_PER_SECOND),
        }
    }

    /// Times the file holds the steps. A GIF holds them once and tells the viewer how often to
    /// play them. A video has to hold every play, and "forever" is one: a video has an end.
    pub fn passes(self, plays: Plays) -> usize {
        match (self, plays) {
            (Format::Mp4, Plays::Times(n)) => usize::from(n.get()),
            (Format::Mp4, Plays::Forever) | (Format::Gif, _) => 1,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_name_says_its_format() {
        assert_eq!(Format::of_path("trip.gif"), Some(Format::Gif));
        assert_eq!(Format::of_path("/a/b.c/Story.MP4"), Some(Format::Mp4));
        for other in ["trip", "trip.", "trip.mov", "gif", ".mp4x", ""] {
            assert_eq!(Format::of_path(other), None, "{other}");
        }
    }

    #[test]
    fn formats_are_named_by_their_extension_in_json() {
        assert_eq!(serde_json::to_string(&Format::ALL).unwrap(), r#"["gif","mp4"]"#);
        assert_eq!(serde_json::from_str::<Format>(r#""mp4""#).unwrap(), Format::Mp4);
        assert!(serde_json::from_str::<Format>(r#""mov""#).is_err());
    }

    #[test]
    fn a_gif_times_a_step_in_hundredths_and_a_video_in_frames() {
        let step = |seconds| Step { photo: 1, seconds };
        assert_eq!((Format::Gif.seconds(&step(2.0)), Format::Mp4.seconds(&step(2.0))), (2.0, 2.0));
        assert_eq!(Format::Gif.seconds(&step(0.126)), 0.13);
        assert_eq!(Format::Mp4.seconds(&step(0.126)), 4.0 / 30.0);
        assert_eq!(Format::Mp4.seconds(&step(0.01)), 1.0 / 30.0, "a step lasts at least a frame");
    }

    #[test]
    fn a_gif_holds_its_steps_once_and_a_video_once_a_play() {
        let three = Plays::times(3).unwrap();
        assert_eq!((Format::Gif.passes(three), Format::Gif.passes(Plays::Forever)), (1, 1));
        assert_eq!((Format::Mp4.passes(three), Format::Mp4.passes(Plays::Forever)), (3, 1));
    }
}
