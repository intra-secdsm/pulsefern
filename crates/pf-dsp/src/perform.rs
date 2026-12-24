//! Beat repeat and the one-knob filter, for playing over a finished sound.
use crate::*;

/// Length of the crossfade where a repeat starts over.
const SEAM: f32 = 0.002;
/// Longest slice in seconds. Longer divisions are halved until they fit.
const LONGEST: f32 = 5.4;

/// Settings of a [`Repeater`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Repeat {
    pub on: bool,
    /// Length of the slice in ticks.
    pub ticks: u32,
    /// Share of each repeat that sounds.
    pub gate: f32,
    /// How much quieter every repeat gets: 0 not at all, 1 by half.
    pub fade: f32,
}

#[derive(Clone, Copy, Debug)]
struct Run {
    /// Frame at which the slice begins; always slightly before a division.
    start: i64,
    /// Which repeat is playing; 0 is the original passing through.
    n: i64,
    /// Next frame to read, and the one of the reading being faded out.
    head: i64,
    old: i64,
    fade: u32,
    gain: f32,
    wet: f32,
}

/// Repeats the current slice of its input in time with the song. Slices start
/// on the division in progress when it is switched on, so pressing late never
/// puts the repeats off the beat: the input passes until the slice is complete.
#[derive(Clone, Debug)]
pub struct Repeater {
    buf: Vec<[f32; 2]>,
    /// Frames since creation, and how many of the latest are all in `buf`.
    now: i64,
    valid: i64,
    run: Option<Run>,
    seam: u32,
    longest: i64,
}

impl Repeater {
    /// Allocates; call off the audio thread.
    pub fn new(rate: f32) -> Self {
        let longest = (LONGEST * rate) as i64;
        let seam = (SEAM * rate).max(8.0) as u32;
        let n = (longest as usize + 2 * seam as usize + 2 * QUANTUM).next_power_of_two();
        Self { buf: vec![[0.0; 2]; n], now: 0, valid: 0, run: None, seam, longest }
    }
    /// Forget everything heard. The buffer is not wiped: `valid` protects it.
    pub fn clear(&mut self) {
        self.valid = 0;
        self.run = None;
    }
    pub fn is_running(&self) -> bool {
        self.run.is_some()
    }

    fn slice(&self, ticks: u32, c: &Ctx) -> (f64, f64) {
        let mut t = ticks.max(1) as f64;
        while t * c.tick_len as f64 > self.longest as f64 {
            t *= 0.5;
        }
        (t, (t * c.tick_len as f64).max(4.0 * self.seam as f64))
    }

    pub fn process(&mut self, l: &mut Block, r: &mut Block, p: &Repeat, c: &Ctx) {
        let mask = self.buf.len() as i64 - 1;
        let (ticks, len) = self.slice(p.ticks, c);
        let seam = self.seam as i64;
        if p.on && self.run.is_none() {
            let since = c.tick.map_or(0.0, |t| t.rem_euclid(ticks) * c.tick_len as f64);
            let mut start = self.now - since.round() as i64 - seam;
            let missing = self.now - start - self.valid;
            if missing > seam {
                // The slice in progress was not heard from its beginning.
                start += len.round() as i64;
            } else {
                // Only the moment before it is unknown, as when playback has
                // just started: take that as silence.
                for k in 0..missing.max(0) {
                    self.buf[((start + k) & mask) as usize] = [0.0; 2];
                }
            }
            self.run = Some(Run { start, n: 0, head: self.now, old: 0, fade: 0, gain: 1.0, wet: 1.0 });
        }
        let step = 1.0 / self.seam as f32;
        for i in 0..QUANTUM {
            let x = [l[i], r[i]];
            // Once every possible slice is captured the buffer is left alone.
            if self.run.is_none_or(|r| self.now < r.start + self.longest + 2 * seam) {
                self.buf[(self.now & mask) as usize] = x.map(flush);
                self.valid = (self.valid + 1).min(mask);
            } else {
                self.valid = 0;
            }
            if let Some(run) = &mut self.run {
                let age = self.now - run.start;
                let n = if age < 0 { 0 } else { (age as f64 / len) as i64 };
                let phase = age - (n as f64 * len).round() as i64;
                if n != run.n {
                    run.old = run.head;
                    run.head = if n == 0 { self.now } else { run.start + phase };
                    run.n = n;
                    run.fade = self.seam;
                }
                let at = |k: i64| self.buf[(k & mask) as usize];
                let mut y = if run.head == self.now { x } else { at(run.head) };
                if run.fade > 0 {
                    let a = run.fade as f32 * step;
                    let o = if run.old == self.now { x } else { at(run.old) };
                    y = [y[0] + (o[0] - y[0]) * a, y[1] + (o[1] - y[1]) * a];
                    run.old += 1;
                    run.fade -= 1;
                }
                run.head += 1;
                let open = n == 0 || (phase as f64) < len * p.gate.clamp(0.05, 1.0) as f64;
                let level = if open { (1.0 - 0.5 * p.fade.clamp(0.0, 1.0)).powi(n.min(1_000) as i32) } else { 0.0 };
                run.gain += (level - run.gain).clamp(-step, step);
                run.wet = (run.wet + if p.on { step } else { -step }).clamp(0.0, 1.0);
                l[i] = x[0] + (y[0] * run.gain - x[0]) * run.wet;
                r[i] = x[1] + (y[1] * run.gain - x[1]) * run.wet;
                if run.wet == 0.0 {
                    self.run = None;
                }
            }
            self.now += 1;
        }
    }
}

/// Filter on one knob: turned left it closes a low-pass, turned right a
/// high-pass. In the middle the signal passes untouched, bit for bit.
#[derive(Clone, Debug, Default)]
pub struct SweepFilter {
    pub amount: Smooth,
    pub resonance: Smooth,
    low: [[Svf; 2]; 2],
    high: [[Svf; 2]; 2],
}

impl SweepFilter {
    pub fn clear(&mut self) {
        self.low = Default::default();
        self.high = Default::default();
    }
    pub fn process(&mut self, l: &mut Block, r: &mut Block, rate: f32) {
        let from = self.amount.value;
        let to = self.amount.step();
        let q = self.resonance.step();
        if from == 0.0 && to == 0.0 {
            self.clear();
            return;
        }
        // 24 dB per octave; the resonance is all in the second stage.
        let peak = 0.765 * (1.0 - q.clamp(0.0, 1.0)) + 0.12;
        let coef = |hz: f32| [SvfCoef::new(hz, 1.85, rate), SvfCoef::new(hz, peak, rate)];
        let mix = |v: f32| (v.max(0.0) * 25.0).min(1.0);
        for (sign, f, hz) in [
            (-1.0, &mut self.low, 18_000.0 * (70.0f32 / 18_000.0).powf((-to).max(0.0))),
            (1.0, &mut self.high, 20.0 * (9_000.0f32 / 20.0).powf(to.max(0.0))),
        ] {
            let (a, b) = (mix(from * sign), mix(to * sign));
            if a == 0.0 && b == 0.0 {
                *f = Default::default();
                continue;
            }
            let k = coef(hz);
            for (stages, x) in f.iter_mut().zip([&mut *l, &mut *r]) {
                let dry = *x;
                for (s, k) in stages.iter_mut().zip(&k) {
                    for v in x.iter_mut() {
                        let t = s.tick(*v, k);
                        *v = if sign < 0.0 { t.low } else { t.high };
                    }
                    s.settle();
                }
                blend(&dry, x, (a, (b - a) / QUANTUM as f32));
            }
        }
    }
}
