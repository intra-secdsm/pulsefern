//! Musical time. All positions are integer ticks; conversion to samples is
//! done from exact rationals so rounding never accumulates.
use serde::{Deserialize, Serialize};

/// Ticks per quarter note.
pub const PPQ: u32 = 960;
/// Ticks in one sixteenth-note step.
pub const STEP: u32 = PPQ / 4;

pub const MIN_BPM: f64 = 40.0;
pub const MAX_BPM: f64 = 300.0;

/// Tempo stored as thousandths of a BPM so it is exact and hashable.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Tempo(pub u32);

impl Tempo {
    pub fn from_bpm(bpm: f64) -> Self {
        let bpm = if bpm.is_finite() { bpm.clamp(MIN_BPM, MAX_BPM) } else { 120.0 };
        Self((bpm * 1000.0).round() as u32)
    }
    pub fn bpm(self) -> f64 {
        self.0 as f64 / 1000.0
    }
    pub fn is_valid(self) -> bool {
        (MIN_BPM..=MAX_BPM).contains(&self.bpm())
    }
    /// Length of `ticks` in samples, as Q32 fixed point. The multiplication is
    /// carried out before the single division, so the only error is the final
    /// truncation below 2^-32 samples.
    pub fn ticks_to_q32(self, ticks: u64, sample_rate: u32) -> u128 {
        ((ticks as u128 * 60_000 * sample_rate as u128) << 32) / (PPQ as u128 * self.0 as u128)
    }
}

impl Default for Tempo {
    fn default() -> Self {
        Self(120_000)
    }
}

/// Nearest whole sample to a Q32 position.
pub fn q32_round(q: u128) -> u64 {
    ((q + (1 << 31)) >> 32) as u64
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct TimeSig {
    pub num: u8,
    pub den: u8,
}

impl Default for TimeSig {
    fn default() -> Self {
        Self { num: 4, den: 4 }
    }
}

impl TimeSig {
    pub const CHOICES: [TimeSig; 7] = [
        TimeSig { num: 4, den: 4 },
        TimeSig { num: 3, den: 4 },
        TimeSig { num: 2, den: 4 },
        TimeSig { num: 5, den: 4 },
        TimeSig { num: 6, den: 8 },
        TimeSig { num: 7, den: 8 },
        TimeSig { num: 12, den: 8 },
    ];
    pub fn is_valid(self) -> bool {
        (1..=16).contains(&self.num) && matches!(self.den, 2 | 4 | 8 | 16)
    }
    pub fn bar_ticks(self) -> u32 {
        self.num as u32 * PPQ * 4 / self.den as u32
    }
    /// Felt beat: a dotted quarter in 6/8 and 12/8, otherwise the denominator.
    pub fn beat_ticks(self) -> u32 {
        if self.den == 8 && self.num.is_multiple_of(3) && self.num > 3 {
            PPQ * 3 / 2
        } else {
            PPQ * 4 / self.den as u32
        }
    }
    pub fn label(self) -> String {
        format!("{}/{}", self.num, self.den)
    }
}

/// Which grid the swing warp works on.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum SwingUnit {
    Eighth,
    #[default]
    Sixteenth,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Swing {
    /// Share of each pair taken by its first half, in tenths of a percent:
    /// 500 is straight, 667 is triplet feel, 750 is the maximum.
    pub permille: u16,
    pub unit: SwingUnit,
}

impl Default for Swing {
    fn default() -> Self {
        Self { permille: 500, unit: SwingUnit::Sixteenth }
    }
}

impl Swing {
    /// Warp a tick position. Pairs are counted from the bar start and an
    /// unpaired final unit is left straight, so bar lines never move.
    pub fn warp(self, tick: u64, bar: u32) -> u64 {
        if self.permille == 500 {
            return tick;
        }
        let u = match self.unit {
            SwingUnit::Eighth => PPQ / 2,
            SwingUnit::Sixteenth => STEP,
        } as u64;
        let bar = bar as u64;
        let in_bar = tick % bar;
        let pair = in_bar / (2 * u) * (2 * u);
        if pair + 2 * u > bar {
            return tick;
        }
        let x = in_bar - pair;
        let first = 2 * u * self.permille.clamp(500, 750) as u64 / 1000;
        let y = if x < u { x * first / u } else { first + (x - u) * (2 * u - first) / u };
        tick - in_bar + pair + y
    }

    /// The position whose warped place is nearest to `tick`.
    pub fn unwarp(self, tick: u64, bar: u32) -> u64 {
        // Warping never moves a tick across a bar line and never reverses order.
        let start = tick - tick % bar as u64;
        let (mut lo, mut hi) = (start, start + bar as u64);
        while lo < hi {
            let mid = (lo + hi) / 2;
            if self.warp(mid, bar) < tick { lo = mid + 1 } else { hi = mid }
        }
        lo
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exact_reference_durations() {
        let t = Tempo::from_bpm(120.0);
        assert_eq!(q32_round(t.ticks_to_q32(PPQ as u64, 48_000)), 24_000);
        assert_eq!(q32_round(t.ticks_to_q32(STEP as u64, 48_000)), 6_000);
        let t = Tempo::from_bpm(150.0);
        assert_eq!(q32_round(t.ticks_to_q32(4 * PPQ as u64, 48_000)), 76_800);
    }

    #[test]
    fn swing_keeps_bars_and_order() {
        for sig in TimeSig::CHOICES {
            for unit in [SwingUnit::Eighth, SwingUnit::Sixteenth] {
                for permille in [500, 560, 667, 750] {
                    let s = Swing { permille, unit };
                    let bar = sig.bar_ticks();
                    let mut last = 0;
                    for t in 0..=(bar as u64 * 2) {
                        let w = s.warp(t, bar);
                        assert!(w >= last, "{sig:?} {s:?} {t}");
                        assert!(s.unwarp(w, bar).abs_diff(t) <= 1, "{sig:?} {s:?} {t}");
                        last = w;
                        if t % bar as u64 == 0 {
                            assert_eq!(w, t);
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn compound_meter_beats() {
        assert_eq!(TimeSig { num: 6, den: 8 }.beat_ticks(), 1440);
        assert_eq!(TimeSig { num: 7, den: 8 }.beat_ticks(), 480);
        assert_eq!(TimeSig { num: 7, den: 8 }.bar_ticks(), 3360);
    }
}
