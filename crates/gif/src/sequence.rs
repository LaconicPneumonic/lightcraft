//! What an animated GIF shows: [`Step`]s of (photo, seconds) in playing order, and how many times
//! the whole sequence [`Plays`].
//!
//! Photos are numbered from 1, by their position in the group being exported. A photo may appear
//! in several steps, or in none.

use std::fmt;
use std::num::NonZeroU16;
use std::str::FromStr;

use serde::{Deserialize, Deserializer, Serialize, Serializer};

/// The shortest time a step lasts. Browsers play anything shorter at their own, slower, pace.
pub const SECONDS_MIN: f64 = 0.02;
/// The longest time a step lasts. A GIF stores a frame's delay as 16 bits of hundredths of a second.
pub const SECONDS_MAX: f64 = 600.0;
/// The most steps a sequence takes.
pub const STEPS_MAX: usize = 2000;
/// The most times a GIF can be told to play.
pub const PLAYS_MAX: u16 = u16::MAX;

/// One photo held on screen for a time.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Step {
    /// The photo's position in the group, from 1.
    pub photo: usize,
    pub seconds: f64,
}

impl Step {
    /// The step's time as a GIF stores it: hundredths of a second.
    pub fn delay(&self) -> u16 {
        // a time that isn't a number counts as the shortest: `clamp` alone would keep the NaN
        let seconds = if self.seconds.is_nan() { SECONDS_MIN } else { self.seconds };
        (seconds * 100.0).round().clamp(SECONDS_MIN * 100.0, SECONDS_MAX * 100.0) as u16
    }
}

/// How many times the sequence plays before it stops on its last step.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Plays {
    Forever,
    Times(NonZeroU16),
}

impl Plays {
    /// `n` plays in total (1–[`PLAYS_MAX`]).
    pub fn times(n: u64) -> Result<Plays, SequenceError> {
        u16::try_from(n).ok().and_then(NonZeroU16::new).map(Plays::Times).ok_or_else(|| SequenceError::Plays(n.to_string()))
    }
}

impl fmt::Display for Plays {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Plays::Forever => f.write_str("forever"),
            Plays::Times(n) => write!(f, "x{n}"),
        }
    }
}

impl FromStr for Plays {
    type Err = SequenceError;

    /// `forever`, or `x3` / `X3` / `×3` for three plays.
    fn from_str(token: &str) -> Result<Plays, SequenceError> {
        if token.eq_ignore_ascii_case("forever") {
            return Ok(Plays::Forever);
        }
        let count = token.strip_prefix(['x', 'X', '×']).and_then(|n| n.parse::<u64>().ok());
        count.ok_or_else(|| SequenceError::Token(token.to_string())).and_then(Plays::times)
    }
}

/// In JSON: a whole number of plays, or `"forever"`.
impl Serialize for Plays {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        match self {
            Plays::Forever => s.serialize_str("forever"),
            Plays::Times(n) => s.serialize_u16(n.get()),
        }
    }
}

impl<'de> Deserialize<'de> for Plays {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Plays, D::Error> {
        #[derive(Deserialize)]
        #[serde(untagged)]
        enum Written {
            Count(u64),
            Word(String),
        }
        let plays = match Written::deserialize(d)? {
            Written::Count(n) => Plays::times(n),
            Written::Word(w) if w.trim().eq_ignore_ascii_case("forever") => Ok(Plays::Forever),
            Written::Word(w) => Err(SequenceError::Plays(w)),
        };
        plays.map_err(serde::de::Error::custom)
    }
}

/// Why a sequence was refused.
#[derive(Clone, Debug, PartialEq, thiserror::Error)]
pub enum SequenceError {
    #[error("there are no photos to show")]
    NoPhotos,
    #[error("the sequence has no steps: write `<photo>:<seconds>` for each, for example `1:2 3:1 2:5 x3`")]
    Empty,
    #[error("a GIF takes at most {max} steps, not {0}", max = STEPS_MAX)]
    TooLong(usize),
    #[error("`{0}` is neither a step (`<photo>:<seconds>`, for example `3:1.5`) nor a number of plays (`x3`, `forever`)")]
    Token(String),
    #[error("the number of plays (`{0}`) comes last")]
    PlaysNotLast(String),
    #[error("a GIF plays 1–{max} times or forever, not {0}", max = PLAYS_MAX)]
    Plays(String),
    #[error("step {step} shows photo {photo}, but the photos are numbered 1–{photos}")]
    Photo { step: usize, photo: usize, photos: usize },
    #[error("step {step} lasts {seconds} s; a step lasts {min}–{max} s", min = SECONDS_MIN, max = SECONDS_MAX)]
    Seconds { step: usize, seconds: f64 },
}

/// Steps in playing order and the number of plays, checked against the size of a group of photos.
#[derive(Clone, Debug, PartialEq)]
pub struct Sequence {
    steps: Vec<Step>,
    plays: Plays,
}

impl Sequence {
    /// `steps` over a group of `photos` photos.
    pub fn new(steps: Vec<Step>, plays: Plays, photos: usize) -> Result<Sequence, SequenceError> {
        if photos == 0 {
            return Err(SequenceError::NoPhotos);
        }
        if steps.is_empty() {
            return Err(SequenceError::Empty);
        }
        if steps.len() > STEPS_MAX {
            return Err(SequenceError::TooLong(steps.len()));
        }
        for (i, step) in steps.iter().enumerate() {
            check_step(i + 1, step, photos)?;
        }
        Ok(Sequence { steps, plays })
    }

    /// Every photo of the group once, in order, each for `seconds`.
    pub fn each(photos: usize, seconds: f64, plays: Plays) -> Result<Sequence, SequenceError> {
        Sequence::new((1..=photos).map(|photo| Step { photo, seconds }).collect(), plays, photos)
    }

    /// The text form: steps `<photo>:<seconds>` separated by spaces or commas, then optionally the
    /// plays (`x3`, `forever`; forever when left out). `1:2 3:1 2:5 x3` is photo 1 for 2 s, photo 3
    /// for 1 s, photo 2 for 5 s, played three times.
    pub fn parse(text: &str, photos: usize) -> Result<Sequence, SequenceError> {
        let mut steps = Vec::new();
        let mut plays: Option<(&str, Plays)> = None;
        for token in text.split(|c: char| c.is_whitespace() || c == ',').filter(|t| !t.is_empty()) {
            if let Some((written, _)) = plays {
                return Err(SequenceError::PlaysNotLast(written.to_string()));
            }
            match parse_step(token) {
                Some(step) => steps.push(step),
                None => plays = Some((token, token.parse()?)),
            }
        }
        Sequence::new(steps, plays.map_or(Plays::Forever, |(_, p)| p), photos)
    }

    pub fn steps(&self) -> &[Step] {
        &self.steps
    }

    pub fn plays(&self) -> Plays {
        self.plays
    }

    /// Seconds one play lasts, as the GIF will time it.
    pub fn seconds(&self) -> f64 {
        self.steps.iter().map(|s| f64::from(s.delay()) / 100.0).sum()
    }
}

/// The text form [`Sequence::parse`] reads.
impl fmt::Display for Sequence {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for step in &self.steps {
            write!(f, "{}:{} ", step.photo, step.seconds)?;
        }
        write!(f, "{}", self.plays)
    }
}

/// `<photo>:<seconds>`, the seconds optionally followed by `s`. `None` when `token` isn't one.
fn parse_step(token: &str) -> Option<Step> {
    let (photo, seconds) = token.split_once(':')?;
    let seconds = seconds.strip_suffix(['s', 'S']).unwrap_or(seconds);
    Some(Step { photo: photo.parse().ok()?, seconds: seconds.parse().ok()? })
}

fn check_step(number: usize, step: &Step, photos: usize) -> Result<(), SequenceError> {
    if !(1..=photos).contains(&step.photo) {
        return Err(SequenceError::Photo { step: number, photo: step.photo, photos });
    }
    // written so that NaN fails it
    if !(SECONDS_MIN..=SECONDS_MAX).contains(&step.seconds) {
        return Err(SequenceError::Seconds { step: number, seconds: step.seconds });
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn step(photo: usize, seconds: f64) -> Step {
        Step { photo, seconds }
    }

    #[test]
    fn the_text_form_gives_order_time_per_photo_and_plays() {
        let s = Sequence::parse("1:2 3:1 2:5 x3", 3).unwrap();
        assert_eq!(s.steps(), [step(1, 2.0), step(3, 1.0), step(2, 5.0)]);
        assert_eq!(s.plays(), Plays::times(3).unwrap());
        assert_eq!(s.seconds(), 8.0);
    }

    #[test]
    fn commas_a_seconds_suffix_and_repeated_photos_are_read() {
        let s = Sequence::parse(" 2:0.5s, 1:1.25S,2:0.5 ,  forever ", 2).unwrap();
        assert_eq!(s.steps(), [step(2, 0.5), step(1, 1.25), step(2, 0.5)]);
        assert_eq!(s.plays(), Plays::Forever);
    }

    #[test]
    fn a_sequence_without_plays_plays_forever() {
        assert_eq!(Sequence::parse("1:1", 1).unwrap().plays(), Plays::Forever);
    }

    #[test]
    fn the_text_form_round_trips() {
        for text in ["1:2 3:1 2:5 x3", "2:0.5 1:1.25 forever", "1:0.02 x1"] {
            let s = Sequence::parse(text, 3).unwrap();
            assert_eq!(s.to_string(), text);
            assert_eq!(Sequence::parse(&s.to_string(), 3).unwrap(), s);
        }
    }

    #[test]
    fn each_shows_every_photo_once_in_order() {
        let s = Sequence::each(3, 0.5, Plays::Forever).unwrap();
        assert_eq!(s.steps(), [step(1, 0.5), step(2, 0.5), step(3, 0.5)]);
    }

    #[test]
    fn what_cannot_be_played_is_refused_with_the_reason() {
        use SequenceError::{Empty, NoPhotos, Photo, Plays as BadPlays, PlaysNotLast, Seconds, Token, TooLong};
        let refused = |text: &str, photos: usize| Sequence::parse(text, photos).unwrap_err();
        assert_eq!(refused("1:1", 0), NoPhotos);
        assert_eq!(refused("", 3), Empty);
        assert_eq!(refused("x3", 3), Empty);
        assert_eq!(refused("1:1 two", 3), Token("two".into()));
        assert_eq!(refused("1:fast", 3), Token("1:fast".into()));
        assert_eq!(refused("-1:1", 3), Token("-1:1".into()));
        assert_eq!(refused("1:1 x3 2:1", 3), PlaysNotLast("x3".into()));
        assert_eq!(refused("1:1 x0", 3), BadPlays("0".into()));
        assert_eq!(refused("1:1 x65536", 3), BadPlays("65536".into()));
        assert_eq!(refused("1:1 4:1", 3), Photo { step: 2, photo: 4, photos: 3 });
        assert_eq!(refused("0:1", 3), Photo { step: 1, photo: 0, photos: 3 });
        assert_eq!(refused("1:0.001", 3), Seconds { step: 1, seconds: 0.001 });
        assert_eq!(refused("1:601", 3), Seconds { step: 1, seconds: 601.0 });
        assert_eq!(refused("1:-2", 3), Seconds { step: 1, seconds: -2.0 });
        assert_eq!(refused("1:inf", 3), Seconds { step: 1, seconds: f64::INFINITY });
        assert!(matches!(refused("1:NaN", 3), Seconds { step: 1, .. }));
        let long = vec![step(1, 1.0); STEPS_MAX + 1];
        assert_eq!(Sequence::new(long, Plays::Forever, 1).unwrap_err(), TooLong(STEPS_MAX + 1));
    }

    #[test]
    fn a_step_is_timed_in_hundredths_of_a_second() {
        assert_eq!(step(1, 2.0).delay(), 200);
        assert_eq!(step(1, 0.126).delay(), 13);
        assert_eq!(step(1, SECONDS_MIN).delay(), 2);
        assert_eq!(step(1, SECONDS_MAX).delay(), 60_000);
        // unchecked steps stay in range too
        assert_eq!(step(1, f64::NAN).delay(), 2);
        assert_eq!(step(1, 1e9).delay(), 60_000);
    }

    #[test]
    fn plays_are_a_count_or_forever_in_json() {
        assert_eq!(serde_json::to_string(&Plays::times(3).unwrap()).unwrap(), "3");
        assert_eq!(serde_json::to_string(&Plays::Forever).unwrap(), "\"forever\"");
        assert_eq!(serde_json::from_str::<Plays>("3").unwrap(), Plays::times(3).unwrap());
        assert_eq!(serde_json::from_str::<Plays>("\"Forever\"").unwrap(), Plays::Forever);
        for bad in ["0", "65536", "-1", "1.5", "\"thrice\"", "null", "[3]"] {
            assert!(serde_json::from_str::<Plays>(bad).is_err(), "{bad}");
        }
    }
}
