use crate::{Block, Ctx, QUANTUM, Smooth, flush};
use std::f32::consts::TAU;

/// Power-of-two ring buffer with fractional reads.
#[derive(Clone, Debug)]
pub(crate) struct Line {
    buf: Vec<f32>,
    mask: usize,
    pos: usize,
}

impl Line {
    pub(crate) fn new(max: usize) -> Self {
        let n = (max + 4).next_power_of_two();
        Self { buf: vec![0.0; n], mask: n - 1, pos: 0 }
    }
    #[inline]
    pub(crate) fn push(&mut self, x: f32) {
        self.buf[self.pos] = flush(x);
        self.pos = (self.pos + 1) & self.mask;
    }
    pub(crate) fn clear(&mut self) {
        self.buf.fill(0.0);
    }
    /// Value `d` samples before the next write; `d >= 1`.
    #[inline]
    pub(crate) fn read(&self, d: f32) -> f32 {
        let i = d as usize;
        let f = d - i as f32;
        let a = self.buf[self.pos.wrapping_sub(i) & self.mask];
        let b = self.buf[self.pos.wrapping_sub(i + 1) & self.mask];
        a + (b - a) * f
    }
}

/// Longest echo time in seconds (a whole note at 40 BPM).
const MAX_DELAY: f32 = 6.0;

/// Tempo-synced stereo echo.
#[derive(Clone, Debug)]
pub struct Delay {
    l: Line,
    r: Line,
    time: Smooth,
    fresh: bool,
    lp: [f32; 2],
}

impl Delay {
    pub fn new(rate: f32) -> Self {
        let n = (MAX_DELAY * rate) as usize + 1;
        Self { l: Line::new(n), r: Line::new(n), time: Smooth::default(), fresh: true, lp: [0.0; 2] }
    }
    pub fn clear(&mut self) {
        self.l.clear();
        self.r.clear();
        self.lp = [0.0; 2];
    }
    /// Parameters: division index, feedback, tone, ping-pong. Output is wet only.
    pub fn process(&mut self, l: &mut Block, r: &mut Block, p: &[f32], c: &Ctx) {
        let ticks = pf_model::DIVISIONS[(p[0] as usize).min(pf_model::DIVISIONS.len() - 1)].1;
        let t = (ticks as f32 * c.tick_len).clamp(32.0, MAX_DELAY * c.rate);
        self.time.target = t;
        if std::mem::take(&mut self.fresh) {
            self.time.snap(t);
        }
        let (mut d, inc) = self.time.ramp();
        let fb = p[1].min(0.95);
        let k = 1.0 - (-TAU * p[2] / c.rate).exp();
        let ping = p[3] >= 0.5;
        for i in 0..QUANTUM {
            d += inc;
            let (a, b) = (self.l.read(d), self.r.read(d));
            self.lp[0] += (a - self.lp[0]) * k;
            self.lp[1] += (b - self.lp[1]) * k;
            if ping {
                self.l.push((l[i] + r[i]) * 0.5 + self.lp[1] * fb);
                self.r.push(self.lp[0] * fb.max(0.3));
            } else {
                self.l.push(l[i] + self.lp[0] * fb);
                self.r.push(r[i] + self.lp[1] * fb);
            }
            l[i] = self.lp[0];
            r[i] = self.lp[1];
        }
        self.lp = self.lp.map(flush);
    }
}

#[derive(Clone, Debug)]
pub struct Chorus {
    l: Line,
    r: Line,
    phase: f32,
}

impl Chorus {
    pub fn new(rate: f32) -> Self {
        let n = (0.07 * rate) as usize;
        Self { l: Line::new(n), r: Line::new(n), phase: 0.0 }
    }
    pub fn clear(&mut self) {
        self.l.clear();
        self.r.clear();
    }
    /// Parameters: rate, depth, delay. Output is wet only.
    pub fn process(&mut self, l: &mut Block, r: &mut Block, p: &[f32], rate: f32) {
        let base = p[2] * rate;
        let depth = base * 0.8 * p[1];
        for i in 0..QUANTUM {
            self.l.push(l[i]);
            self.r.push(r[i]);
            let tap = |line: &Line, off: f32| line.read((base + depth * ((self.phase + off) * TAU).sin()).max(1.0));
            // Three phases per side, with the sides offset for width.
            l[i] = (tap(&self.l, 0.0) + tap(&self.l, 1.0 / 3.0) + tap(&self.l, 2.0 / 3.0)) * 0.577;
            r[i] = (tap(&self.r, 0.25) + tap(&self.r, 0.583) + tap(&self.r, 0.917)) * 0.577;
            self.phase += p[0] / rate;
            if self.phase >= 1.0 {
                self.phase -= 1.0;
            }
        }
    }
}

const LINES: usize = 8;
/// Mutually prime-ish line lengths in seconds at full size.
const LENGTHS: [f32; LINES] = [0.0297, 0.0371, 0.0411, 0.0437, 0.0533, 0.0617, 0.0683, 0.0797];

/// Eight-line feedback delay network with damping and slow modulation.
#[derive(Clone, Debug)]
pub struct Reverb {
    lines: [Line; LINES],
    damp: [f32; LINES],
    pre: Line,
    diff: [Line; 4],
    low: [f32; 2],
    size: Smooth,
    fresh: bool,
    phase: f32,
}

impl Reverb {
    pub fn new(rate: f32) -> Self {
        Self {
            lines: LENGTHS.map(|t| Line::new((t * rate * 1.3) as usize + 64)),
            damp: [0.0; LINES],
            pre: Line::new((0.21 * rate) as usize),
            diff: [0.0047, 0.0036, 0.0127, 0.0093].map(|t| Line::new((t * rate) as usize + 8)),
            low: [0.0; 2],
            size: Smooth::default(),
            fresh: true,
            phase: 0.0,
        }
    }
    pub fn clear(&mut self) {
        self.lines.iter_mut().chain(&mut self.diff).for_each(Line::clear);
        self.pre.clear();
        self.damp = [0.0; LINES];
        self.low = [0.0; 2];
    }
    /// Parameters: size, decay, damping, pre-delay, low cut. Output is wet only.
    pub fn process(&mut self, l: &mut Block, r: &mut Block, p: &[f32], rate: f32) {
        self.size.target = 0.35 + 0.9 * p[0];
        if std::mem::take(&mut self.fresh) {
            self.size.snap(self.size.target);
        }
        let size = self.size.step();
        let len = LENGTHS.map(|t| t * rate * size);
        // Per-line gain so that energy falls 60 dB in the decay time.
        let gain = len.map(|n| 10f32.powf(-3.0 * n / (p[1] * rate)));
        let k = 1.0 - (-TAU * p[2] / rate).exp();
        let hp = 1.0 - (-TAU * p[4] / rate).exp();
        let pre = (p[3] * rate).max(1.0);
        let ap = [0.0047, 0.0036, 0.0127, 0.0093].map(|t: f32| (t * rate).max(1.0));
        let phase = self.phase * TAU;
        let wob: [f32; LINES] = std::array::from_fn(|i| 6.0 * (phase + i as f32 * 0.785).sin());
        self.phase = (self.phase + 0.4 * QUANTUM as f32 / rate).fract();
        let next_phase = self.phase * TAU;
        let wob_inc: [f32; LINES] =
            std::array::from_fn(|i| (6.0 * (next_phase + i as f32 * 0.785).sin() - wob[i]) * (1.0 / QUANTUM as f32));
        for i in 0..QUANTUM {
            self.pre.push((l[i] + r[i]) * 0.5);
            let mut x = self.pre.read(pre);
            for (d, t) in self.diff.iter_mut().zip(ap) {
                let z = d.read(t);
                let v = x - 0.6 * z;
                d.push(v);
                x = z + 0.6 * v;
            }
            let mut v: [f32; LINES] = std::array::from_fn(|j| {
                let y = self.lines[j].read((len[j] + wob[j] + wob_inc[j] * i as f32).max(1.0));
                self.damp[j] += (y - self.damp[j]) * k;
                self.damp[j] * gain[j]
            });
            let left = v[0] - v[2] + v[4] - v[6];
            let right = v[1] - v[3] + v[5] - v[7];
            hadamard(&mut v);
            for j in 0..LINES {
                self.lines[j].push(v[j] + if j % 2 == 0 { x } else { -x } * 0.35);
            }
            self.low[0] += (left - self.low[0]) * hp;
            self.low[1] += (right - self.low[1]) * hp;
            l[i] = left - self.low[0];
            r[i] = right - self.low[1];
        }
        self.damp = self.damp.map(flush);
        self.low = self.low.map(flush);
    }
}

/// Orthonormal mixing, which keeps the network lossless before damping.
#[inline]
fn hadamard(v: &mut [f32; LINES]) {
    for h in [1, 2, 4] {
        for i in 0..LINES {
            if i & h == 0 {
                let (a, b) = (v[i], v[i + h]);
                v[i] = a + b;
                v[i + h] = a - b;
            }
        }
    }
    for x in v {
        *x *= 0.353_553_4;
    }
}
