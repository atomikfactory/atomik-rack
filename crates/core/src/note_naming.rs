//! How a MIDI key is named: which octave number middle C (key 60) carries.
//!
//! Two conventions are in use: middle C is `C4` (the default here) or `C3`. The choice is a
//! display preference, never saved in a project: every place that shows or reads a note name
//! goes through this module so one setting moves them all. The pure functions take the
//! convention as an argument; the `*_now` ones read the process-wide setting the app sets from
//! its workflow preferences.

use std::sync::atomic::{AtomicU8, Ordering};

/// The names of the twelve pitch classes (sharps), C first.
const NAMES: [&str; 12] = [
    "C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B",
];

/// Which octave number key 60 (middle C) carries.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum MiddleC {
    /// Middle C is `C4`: key 0 is `C-1`, key 127 is `G9`.
    #[default]
    C4,
    /// Middle C is `C3`: key 0 is `C-2`, key 127 is `G8`.
    C3,
}

impl MiddleC {
    /// How many octaves the C3 convention sits below the C4 one.
    const fn shift(self) -> i32 {
        match self {
            Self::C4 => 0,
            Self::C3 => 1,
        }
    }

    /// The octave number of a MIDI key.
    pub fn octave(self, key: i32) -> i32 {
        key.div_euclid(12) - 1 - self.shift()
    }

    /// The name of a MIDI key with its octave (`C4`, `C#-1`).
    pub fn name(self, key: i32) -> String {
        format!("{}{}", NAMES[key.rem_euclid(12) as usize], self.octave(key))
    }

    /// The key of an octave number and a pitch class (`0..12`), unchecked against `0..=127`.
    pub fn key_of(self, octave: i32, pitch_class: i32) -> i32 {
        (octave + 1 + self.shift()) * 12 + pitch_class
    }

    /// The octave shift against the default convention (0 for `C4`, 1 for `C3`).
    pub fn octave_shift(self) -> i32 {
        self.shift()
    }

    /// The other convention.
    pub fn next(self) -> Self {
        match self {
            Self::C4 => Self::C3,
            Self::C3 => Self::C4,
        }
    }

    /// The name used in the settings file.
    pub fn id(self) -> &'static str {
        match self {
            Self::C4 => "c4",
            Self::C3 => "c3",
        }
    }

    /// The convention a settings-file name stands for.
    pub fn from_id(id: &str) -> Option<Self> {
        match id {
            "c4" => Some(Self::C4),
            "c3" => Some(Self::C3),
            _ => None,
        }
    }
}

static CURRENT: AtomicU8 = AtomicU8::new(0);

/// Sets the convention every `*_now` function (and every note label of the app) follows.
pub fn set_middle_c(m: MiddleC) {
    CURRENT.store(u8::from(m == MiddleC::C3), Ordering::Relaxed);
}

/// The convention in force.
pub fn middle_c() -> MiddleC {
    if CURRENT.load(Ordering::Relaxed) == 0 {
        MiddleC::C4
    } else {
        MiddleC::C3
    }
}

/// The name of a MIDI key with its octave, in the convention in force.
pub fn key_name_now(key: i32) -> String {
    middle_c().name(key)
}

/// The octave number of a MIDI key, in the convention in force.
pub fn key_octave_now(key: i32) -> i32 {
    middle_c().octave(key)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn both_conventions_name_the_keys() {
        assert_eq!(MiddleC::C4.name(60), "C4");
        assert_eq!(MiddleC::C3.name(60), "C3");
        assert_eq!(MiddleC::C4.name(0), "C-1");
        assert_eq!(MiddleC::C3.name(0), "C-2");
        assert_eq!(MiddleC::C4.name(127), "G9");
        assert_eq!(MiddleC::C3.name(127), "G8");
        assert_eq!(MiddleC::C4.name(69), "A4");
        assert_eq!(MiddleC::C3.name(61), "C#3");
    }

    #[test]
    fn names_and_keys_round_trip() {
        for m in [MiddleC::C4, MiddleC::C3] {
            for key in 0..=127 {
                assert_eq!(m.key_of(m.octave(key), key.rem_euclid(12)), key);
            }
        }
    }

    #[test]
    fn ids_round_trip() {
        for m in [MiddleC::C4, MiddleC::C3] {
            assert_eq!(MiddleC::from_id(m.id()), Some(m));
        }
        assert_eq!(MiddleC::from_id("c5"), None);
    }
}
