use crate::{Block, QUANTUM};

/// One-pole smoothing at control rate with linear interpolation inside each
/// block, so gain changes contain no steps.
#[derive(Clone, Copy, Debug, Default)]
pub struct Smooth {
    pub value: f32,
    pub target: f32,
}

impl Smooth {
    pub fn new(v: f32) -> Self {
        Self { value: v, target: v }
    }
    pub fn snap(&mut self, v: f32) {
        *self = Self::new(v);
    }
    /// Advance one block (time constant about 5 ms at 48 kHz) and return the
    /// start value and per-sample increment.
    #[inline]
    pub fn ramp(&mut self) -> (f32, f32) {
        let from = self.value;
        let d = self.target - from;
        self.value = if d.abs() < 1e-5 * (1.0 + self.target.abs()) { self.target } else { from + d * 0.13 };
        (from, (self.value - from) / QUANTUM as f32)
    }
    /// Advance one block and return the new value.
    pub fn step(&mut self) -> f32 {
        self.ramp();
        self.value
    }
    pub fn apply(&mut self, b: &mut Block) {
        let (mut g, d) = self.ramp();
        for x in b {
            g += d;
            *x *= g;
        }
    }
}

/// Blend a processed block over the dry one with a moving mix.
pub fn blend(dry: &Block, wet: &mut Block, (from, inc): (f32, f32)) {
    let mut m = from;
    for (w, d) in wet.iter_mut().zip(dry) {
        m += inc;
        *w = d + (*w - d) * m;
    }
}
