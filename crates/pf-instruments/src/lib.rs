//! Real-time instruments. Construction allocates and belongs off the audio
//! thread; every other method is allocation-free and bounded.
mod drums;
mod sampler;
mod synth;

pub use drums::DrumMachine;
pub use sampler::Sampler;
pub use synth::Synth;

use pf_dsp::{Block, Ctx};
use pf_model::*;
use std::sync::Arc;

/// A trigger as the instruments see it.
#[derive(Clone, Copy, Debug)]
pub struct Trigger<'a> {
    pub id: u32,
    pub pitch: u8,
    pub vel: u8,
    pub accent: bool,
    pub glide: bool,
    /// Semitones reached over the note length.
    pub slide: i8,
    pub len_samples: f32,
    pub locks: &'a [Lock],
}

/// Instrument-parameter locks carried by one voice for as long as it sounds.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct VoiceLocks {
    n: u8,
    v: [(u16, f32); MAX_LOCKS],
}

impl VoiceLocks {
    fn new(locks: &[Lock]) -> Self {
        let mut s = Self::default();
        for l in locks {
            if let Target::Inst(i) = l.target {
                s.v[s.n as usize] = (i, l.value);
                s.n += 1;
            }
        }
        s
    }
    #[inline]
    fn get(&self, i: usize, base: f32) -> f32 {
        self.v[..self.n as usize].iter().find(|l| l.0 as usize == i).map_or(base, |l| l.1)
    }
}

/// Fades the last output of a cut voice instead of stopping it dead.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Tail {
    l: f32,
    r: f32,
}

impl Tail {
    fn add(&mut self, l: f32, r: f32) {
        self.l += l;
        self.r += r;
    }
    #[inline]
    fn next(&mut self) -> (f32, f32) {
        let o = (self.l, self.r);
        self.l *= 0.96;
        self.r *= 0.96;
        if self.l.abs() + self.r.abs() < 1e-6 {
            *self = Self::default();
        }
        o
    }
}

/// Loudness of a velocity; `amount` 0 ignores it.
pub(crate) fn velocity_gain(vel: u8, amount: f32) -> f32 {
    let v = vel as f32 / 127.0;
    1.0 - amount * (1.0 - v * v)
}

pub enum Voice {
    Drums(Box<DrumMachine>),
    Synth(Box<Synth>),
    Sampler(Box<Sampler>),
}

/// Looks up decoded audio while an instrument is being built.
pub type AssetLookup<'a> = &'a dyn Fn(AssetId) -> Option<Arc<SampleData>>;

impl Voice {
    pub fn new(i: &Instrument, assets: AssetLookup, rate: f32) -> Self {
        match i.kind {
            InstrumentKind::Drum => Voice::Drums(Box::new(DrumMachine::new(i, assets, rate))),
            InstrumentKind::Bass => Voice::Synth(Box::new(Synth::new(i, true, rate))),
            InstrumentKind::Poly => Voice::Synth(Box::new(Synth::new(i, false, rate))),
            InstrumentKind::Sampler => Voice::Sampler(Box::new(Sampler::new(i, i.sample.and_then(assets), rate))),
        }
    }
    pub fn note_on(&mut self, t: &Trigger) {
        match self {
            Voice::Drums(v) => v.note_on(t),
            Voice::Synth(v) => v.note_on(t),
            Voice::Sampler(v) => v.note_on(t),
        }
    }
    pub fn note_off(&mut self, id: u32) {
        match self {
            // Drum sounds are one-shots with their own decay.
            Voice::Drums(_) => {}
            Voice::Synth(v) => v.note_off(id),
            Voice::Sampler(v) => v.note_off(id),
        }
    }
    /// `v` must already be sanitised against the parameter table.
    pub fn set_param(&mut self, id: u16, v: f32) {
        match self {
            Voice::Drums(d) => d.set_param(id, v),
            Voice::Synth(s) => s.set_param(id, v),
            Voice::Sampler(s) => s.set_param(id, v),
        }
    }
    /// Release every note, letting envelopes finish.
    pub fn release_all(&mut self) {
        match self {
            Voice::Drums(_) => {}
            Voice::Synth(v) => v.release_all(),
            Voice::Sampler(v) => v.release_all(),
        }
    }
    /// Silence everything within a few milliseconds.
    pub fn kill(&mut self) {
        match self {
            Voice::Drums(v) => v.kill(),
            Voice::Synth(v) => v.kill(),
            Voice::Sampler(v) => v.kill(),
        }
    }
    /// Stop at once, without even the short anti-click fade. The caller is
    /// expected to smooth the final output itself.
    pub fn silence(&mut self) {
        self.kill();
        match self {
            Voice::Drums(v) => v.tail = Tail::default(),
            Voice::Synth(v) => v.tail = Tail::default(),
            Voice::Sampler(v) => v.tail = Tail::default(),
        }
    }
    pub fn active(&self) -> usize {
        match self {
            Voice::Drums(v) => v.active(),
            Voice::Synth(v) => v.active(),
            Voice::Sampler(v) => v.active(),
        }
    }
    /// Advance smoothed parameters; call once per block before rendering.
    pub fn begin(&mut self) {
        match self {
            Voice::Drums(_) => {}
            Voice::Synth(v) => v.begin(),
            Voice::Sampler(v) => v.begin(),
        }
    }
    /// Add frames `from..to` of the current block.
    pub fn render(&mut self, l: &mut Block, r: &mut Block, from: usize, to: usize, c: &Ctx) {
        match self {
            Voice::Drums(v) => v.render(l, r, from, to),
            Voice::Synth(v) => v.render(l, r, from, to, c),
            Voice::Sampler(v) => v.render(l, r, from, to),
        }
    }
}
