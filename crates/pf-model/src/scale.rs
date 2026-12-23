use serde::{Deserialize, Serialize};

pub const NOTE_NAMES: [&str; 12] = [
    "C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B",
];

/// Scientific pitch name; MIDI 60 is C4.
pub fn note_name(pitch: u8) -> String {
    format!(
        "{}{}",
        NOTE_NAMES[pitch as usize % 12],
        pitch as i32 / 12 - 1
    )
}

/// Frequency in Hz of a (possibly fractional) MIDI pitch, A4 = 440 Hz.
pub fn pitch_hz(pitch: f32) -> f32 {
    440.0 * 2f32.powf((pitch - 69.0) / 12.0)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum Scale {
    Chromatic,
    Major,
    #[default]
    Minor,
    Dorian,
    Phrygian,
    Lydian,
    Mixolydian,
    HarmonicMinor,
    PentatonicMinor,
    PentatonicMajor,
    Blues,
    WholeTone,
}

impl Scale {
    pub const ALL: [Scale; 12] = [
        Scale::Chromatic,
        Scale::Major,
        Scale::Minor,
        Scale::Dorian,
        Scale::Phrygian,
        Scale::Lydian,
        Scale::Mixolydian,
        Scale::HarmonicMinor,
        Scale::PentatonicMinor,
        Scale::PentatonicMajor,
        Scale::Blues,
        Scale::WholeTone,
    ];
    pub fn intervals(self) -> &'static [u8] {
        match self {
            Scale::Chromatic => &[0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11],
            Scale::Major => &[0, 2, 4, 5, 7, 9, 11],
            Scale::Minor => &[0, 2, 3, 5, 7, 8, 10],
            Scale::Dorian => &[0, 2, 3, 5, 7, 9, 10],
            Scale::Phrygian => &[0, 1, 3, 5, 7, 8, 10],
            Scale::Lydian => &[0, 2, 4, 6, 7, 9, 11],
            Scale::Mixolydian => &[0, 2, 4, 5, 7, 9, 10],
            Scale::HarmonicMinor => &[0, 2, 3, 5, 7, 8, 11],
            Scale::PentatonicMinor => &[0, 3, 5, 7, 10],
            Scale::PentatonicMajor => &[0, 2, 4, 7, 9],
            Scale::Blues => &[0, 3, 5, 6, 7, 10],
            Scale::WholeTone => &[0, 2, 4, 6, 8, 10],
        }
    }
    pub fn name(self) -> &'static str {
        match self {
            Scale::Chromatic => "Chromatic",
            Scale::Major => "Major",
            Scale::Minor => "Minor",
            Scale::Dorian => "Dorian",
            Scale::Phrygian => "Phrygian",
            Scale::Lydian => "Lydian",
            Scale::Mixolydian => "Mixolydian",
            Scale::HarmonicMinor => "Harmonic minor",
            Scale::PentatonicMinor => "Pentatonic minor",
            Scale::PentatonicMajor => "Pentatonic major",
            Scale::Blues => "Blues",
            Scale::WholeTone => "Whole tone",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Key {
    /// Pitch class, 0 = C.
    pub root: u8,
    pub scale: Scale,
}

impl Key {
    pub fn contains(self, pitch: u8) -> bool {
        let pc = (pitch as i32 - self.root as i32).rem_euclid(12) as u8;
        self.scale.intervals().contains(&pc)
    }
    /// Nearest pitch in the scale; ties resolve downwards.
    pub fn snap(self, pitch: u8) -> u8 {
        (0..12i32)
            .flat_map(|d| [pitch as i32 - d, pitch as i32 + d])
            .find(|p| (0..128).contains(p) && self.contains(*p as u8))
            .unwrap_or(pitch as i32) as u8
    }
    /// Pitch of a scale degree, where degree 0 is the root at or above `base`.
    pub fn degree(self, base: u8, degree: i32) -> u8 {
        let iv = self.scale.intervals();
        let n = iv.len() as i32;
        let root = base as i32 + (self.root as i32 - base as i32).rem_euclid(12);
        let p = root + 12 * degree.div_euclid(n) + iv[degree.rem_euclid(n) as usize] as i32;
        p.clamp(0, 127) as u8
    }
    /// Move a pitch by scale steps, first snapping it into the scale.
    pub fn transpose(self, pitch: u8, steps: i32) -> u8 {
        let mut p = self.snap(pitch) as i32;
        for _ in 0..steps.abs() {
            let mut q = p + steps.signum();
            while (0..128).contains(&q) && !self.contains(q as u8) {
                q += steps.signum();
            }
            if !(0..128).contains(&q) {
                break;
            }
            p = q;
        }
        p as u8
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_and_snap() {
        assert_eq!(note_name(60), "C4");
        assert_eq!(note_name(36), "C2");
        let k = Key {
            root: 0,
            scale: Scale::Minor,
        };
        assert!(k.contains(63) && !k.contains(64));
        assert_eq!(k.snap(64), 63);
        assert_eq!(k.degree(36, 0), 36);
        assert_eq!(k.degree(36, 7), 48);
        assert_eq!(k.degree(36, -1), 34);
        assert_eq!(k.transpose(60, 2), 63);
        for root in 0..12 {
            for scale in Scale::ALL {
                let k = Key { root, scale };
                for p in 0..128 {
                    assert!(k.contains(k.snap(p)));
                }
            }
        }
    }
}
