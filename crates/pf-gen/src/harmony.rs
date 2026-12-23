//! Chord progressions, voicings and the pitches lines may walk on.
use crate::{grid::Dice, profile::Progressions};
use pf_model::{Key, PPQ, Scale};

const TAG: u64 = 0x4a;

/// Pitch classes of the root, third, fifth, seventh and ninth. In scales with
/// gaps two of them can coincide.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Chord(pub [u8; 5]);

/// The chord progression shared by all melodic parts.
#[derive(Clone, Debug)]
pub(crate) struct Harmony {
    chords: Vec<Chord>,
    /// Ticks per chord.
    span: u32,
    /// The progression restarts after this many ticks.
    period: u32,
    /// Every pitch lines may use, ascending.
    pub ladder: Vec<u8>,
}

/// Seven-note scale that decides chord quality for scales without one.
fn heptatonic(scale: Scale) -> Scale {
    match scale {
        Scale::Chromatic | Scale::PentatonicMinor | Scale::Blues => Scale::Minor,
        Scale::PentatonicMajor | Scale::WholeTone => Scale::Major,
        s => s,
    }
}

impl Chord {
    fn new(key: Key, degree: u8) -> Self {
        let iv = heptatonic(key.scale).intervals();
        let at = |d: usize| iv[d % 7];
        // Diminished and augmented triads move up a third, which keeps two of
        // their notes and lets one progression serve every mode.
        let fifth = |d: usize| (at(d + 4) + 12 - at(d)) % 12;
        let degree = (0..7).map(|i| degree as usize + 2 * i).find(|d| fifth(*d) == 7).unwrap_or(0);
        Self([0, 2, 4, 6, 8].map(|k| key.snap(60 + key.root + at(degree + k)) % 12))
    }
    pub fn root(&self) -> u8 {
        self.0[0]
    }
    pub fn has(&self, pitch: u8) -> bool {
        self.0[..3].contains(&(pitch % 12))
    }
    /// Pitch classes for `size` voices: 2 is root and fifth, 3 a triad, 4 adds
    /// the seventh and 5 trades the fifth for a ninth.
    fn voices(&self, size: u8) -> Vec<u8> {
        let [root, third, fifth, seventh, ninth] = self.0;
        let mut v = match size {
            0..=2 => vec![root, fifth],
            3 => vec![root, third, fifth],
            4 => vec![root, third, fifth, seventh],
            // A flat ninth would grind against the root.
            _ if (ninth + 12 - root) % 12 == 1 => vec![root, third, fifth, seventh],
            _ => vec![root, third, seventh, ninth],
        };
        v.sort_unstable();
        v.dedup();
        v
    }
}

impl Harmony {
    /// `period` is the loop length every part sharing the progression fits into.
    pub fn new(key: Key, prog: &Progressions, dice: &Dice, period: u32, bar: u32) -> Self {
        let period = period.max(1);
        let degrees = *dice.pick(TAG, prog.degrees);
        let bars = period / bar;
        let span = if bars == 1 && prog.quick && dice.complexity > 0.4 {
            (bar / 2).next_multiple_of(PPQ)
        } else {
            bar * prog.bars
        };
        let count = if bars == 0 { 1 } else { period.div_ceil(span).min(degrees.len() as u32) };
        let chords = if count == 1 {
            vec![Chord::new(key, 0)]
        } else {
            degrees[..count as usize].iter().map(|d| Chord::new(key, *d)).collect()
        };
        // A chromatic key allows everything, but lines still need a scale.
        let lines = Key { scale: if key.scale == Scale::Chromatic { Scale::Minor } else { key.scale }, ..key };
        Self { chords, span, period, ladder: (0..128).filter(|p| lines.contains(*p)).collect() }
    }
    fn index(&self, tick: u32) -> usize {
        ((tick % self.period) / self.span) as usize % self.chords.len()
    }
    pub fn at(&self, tick: u32) -> Chord {
        self.chords[self.index(tick)]
    }
    /// Tick at which the chord sounding at `tick` gives way to a different one.
    pub fn until(&self, tick: u32, len: u32) -> u32 {
        let mut t = tick;
        while t < len && self.at(t) == self.at(tick) {
            let phase = t % self.period;
            t += (self.span - phase % self.span).min(self.period - phase);
        }
        t.min(len)
    }
    /// Index of the ladder pitch nearest to `pitch` that satisfies `ok`.
    pub fn nearest(&self, pitch: i32, ok: impl Fn(u8) -> bool) -> Option<usize> {
        let hits = self.ladder.iter().enumerate().filter(|(_, p)| ok(**p));
        hits.min_by_key(|(_, p)| (**p as i32 - pitch).abs()).map(|(i, _)| i)
    }
}

/// How chords are laid out on the keyboard.
#[derive(Clone, Copy)]
pub(crate) struct Voicing {
    pub size: u8,
    pub range: (u8, u8),
    /// Spread the upper voices over more than an octave.
    pub open: bool,
}

impl Voicing {
    fn options(&self, chord: &Chord) -> Vec<Vec<u8>> {
        let (lo, hi) = self.range;
        let pcs = chord.voices(self.size);
        let mut out = vec![];
        for start in (lo..=hi).filter(|p| pcs.contains(&(p % 12))) {
            let close: Vec<u8> = (start..start + 12).filter(|p| pcs.contains(&(p % 12))).collect();
            let mut spread = close.clone();
            if spread.len() > 2 {
                spread[1] += 12;
                spread.sort_unstable();
            }
            for v in [&close, &spread] {
                if v.last().is_some_and(|p| *p <= hi) && !(self.open && v == &close && close.len() > 2) {
                    out.push(v.clone());
                }
            }
        }
        out
    }
    /// The voicing that moves least from `prev` without drifting away from
    /// the middle of the range. `choice` in 0..1 varies the opening chord.
    pub fn lead(&self, chord: &Chord, prev: Option<&[u8]>, choice: f32) -> Vec<u8> {
        let centre = (self.range.0 as f32 + self.range.1 as f32) / 2.0;
        let cost = |v: &Vec<u8>| {
            let mean = v.iter().map(|p| *p as f32).sum::<f32>() / v.len() as f32;
            let gap = |p: u8, to: &[u8]| to.iter().map(|q| q.abs_diff(p)).min().unwrap_or(0) as f32;
            let travel = prev.map_or(0.0, |prev| {
                v.iter().map(|p| gap(*p, prev)).sum::<f32>() + prev.iter().map(|p| gap(*p, v)).sum::<f32>()
            });
            let clusters: f32 = v
                .windows(2)
                .map(|w| match w[1] - w[0] {
                    1 => 12.0,
                    2 => 1.5,
                    _ => 0.0,
                })
                .sum();
            travel + clusters + (mean - centre).abs() * if prev.is_some() { 0.25 } else { 1.0 }
        };
        let mut options = self.options(chord);
        if options.is_empty() {
            options = Voicing { open: false, ..*self }.options(chord);
        }
        options.sort_by(|a, b| cost(a).total_cmp(&cost(b)));
        let choices = if prev.is_some() { 1 } else { options.len().min(5) };
        options.swap_remove((choice * choices as f32) as usize)
    }
}
