//! Modulated and lo-fi effects: phaser, flanger, bitcrusher and stereo width.
use crate::{Block, Noise, QUANTUM, Svf, SvfCoef, db, flush, space::Line};
use std::f32::consts::{PI, TAU};

fn advance(phase: &mut f32, cycles: f32) {
    *phase = (*phase + cycles).fract();
}

/// Input level that keeps a feedback loop at a sensible loudness.
fn loop_trim(feedback: f32) -> f32 {
    1.0 - 0.6 * feedback.abs()
}

const STAGES: usize = 8;

/// A chain of swept first-order all-pass filters with feedback.
#[derive(Clone, Debug, Default)]
pub struct Phaser {
    z: [[f32; STAGES]; 2],
    back: [f32; 2],
    coef: Option<[f32; 2]>,
    phase: f32,
}

impl Phaser {
    /// Parameters: rate, depth, center, feedback, stages, offset. Output is wet only.
    pub fn process(&mut self, l: &mut Block, r: &mut Block, p: &[f32], rate: f32) {
        let stages = (4 + 2 * p[4] as usize).min(STAGES);
        let fb = p[3].clamp(0.0, 0.95);
        let trim = loop_trim(fb);
        advance(&mut self.phase, p[0] * QUANTUM as f32 / rate);
        for (c, b) in [l, r].into_iter().enumerate() {
            let sweep = ((self.phase + c as f32 * p[5] * 0.5) * TAU).sin();
            let hz = (p[2] * 2f32.powf(sweep * p[1] * 2.0)).clamp(20.0, rate * 0.45);
            let t = (PI * hz / rate).tan();
            let to = (t - 1.0) / (t + 1.0);
            let from = self.coef.map_or(to, |k| k[c]);
            for (i, s) in b.iter_mut().enumerate() {
                let a = from + (to - from) * (i + 1) as f32 / QUANTUM as f32;
                let mut x = *s * trim + self.back[c] * fb;
                for z in &mut self.z[c][..stages] {
                    let y = a * x + *z;
                    *z = flush(x - a * y);
                    x = y;
                }
                self.back[c] = x;
                *s = x;
            }
            self.z[c][stages..].fill(0.0);
            self.coef.get_or_insert([to; 2])[c] = to;
        }
    }
}

/// A short swept delay with positive or negative feedback.
#[derive(Clone, Debug)]
pub struct Flanger {
    line: [Line; 2],
    time: Option<[f32; 2]>,
    phase: f32,
}

impl Flanger {
    pub fn new(rate: f32) -> Self {
        let n = (0.02 * rate) as usize + 8;
        Self { line: [Line::new(n), Line::new(n)], time: None, phase: 0.0 }
    }
    pub fn clear(&mut self) {
        self.line.iter_mut().for_each(Line::clear);
    }
    /// Parameters: rate, depth, delay, feedback, offset. Output is wet only.
    pub fn process(&mut self, l: &mut Block, r: &mut Block, p: &[f32], rate: f32) {
        let fb = p[3].clamp(-0.95, 0.95);
        let trim = loop_trim(fb);
        advance(&mut self.phase, p[0] * QUANTUM as f32 / rate);
        for (c, b) in [l, r].into_iter().enumerate() {
            let sweep = ((self.phase + c as f32 * p[4] * 0.5) * TAU).sin();
            let to = (p[2] * rate * (1.0 + 0.9 * p[1] * sweep)).max(1.0);
            let from = self.time.map_or(to, |t| t[c]);
            for (i, s) in b.iter_mut().enumerate() {
                let y = self.line[c].read(from + (to - from) * (i + 1) as f32 / QUANTUM as f32);
                self.line[c].push(*s * trim + y * fb);
                *s = y;
            }
            self.time.get_or_insert([to; 2])[c] = to;
        }
    }
}

/// Coarser amplitude steps and a slower sampling clock. Its aliasing is the effect.
#[derive(Clone, Debug)]
pub struct Crusher {
    held: [f32; 2],
    clock: f32,
    noise: Noise,
    tone: [Svf; 2],
}

impl Default for Crusher {
    fn default() -> Self {
        Self { held: [0.0; 2], clock: 1.0, noise: Noise::new(31), tone: Default::default() }
    }
}

impl Crusher {
    /// Parameters: bits, sample rate, clock jitter, tone.
    pub fn process(&mut self, l: &mut Block, r: &mut Block, p: &[f32], rate: f32) {
        let steps = 2f32.powf(p[0].clamp(1.0, 16.0) - 1.0);
        let inc = (p[1] / rate).min(1.0);
        let tone = SvfCoef::new(p[3], 1.414, rate);
        for i in 0..QUANTUM {
            if self.clock >= 1.0 {
                self.clock = (self.clock - 1.0).min(1.0) + self.noise.next() * p[2] * 0.5;
                // Rounding to the nearest step keeps silence silent.
                self.held = [l[i], r[i]].map(|x| (x * steps).round() / steps);
            }
            self.clock += inc;
            l[i] = self.tone[0].tick(self.held[0], &tone).low;
            r[i] = self.tone[1].tick(self.held[1], &tone).low;
        }
        self.tone.iter_mut().for_each(Svf::settle);
    }
}

/// Scales what differs between the channels and keeps the low end centred.
#[derive(Clone, Copy, Debug, Default)]
pub struct Width {
    side: Svf,
}

impl Width {
    /// Parameters: width, mono below, output.
    pub fn process(&mut self, l: &mut Block, r: &mut Block, p: &[f32], rate: f32) {
        let k = SvfCoef::new(p[1], 1.414, rate);
        let out = db(p[2]);
        for (a, b) in l.iter_mut().zip(r) {
            let mid = (*a + *b) * 0.5;
            let side = self.side.tick((*a - *b) * 0.5, &k).high * p[0];
            *a = (mid + side) * out;
            *b = (mid - side) * out;
        }
        self.side.settle();
    }
}
