//! Four-operator phase modulation.
use crate::keys::{CONTROL, Keys, Source};
use crate::matrix::Values;
use crate::velocity_gain;
use pf_dsp::*;
use pf_model::fm::*;
use pf_model::{Instrument, InstrumentKind, RATIOS, pitch_hz, voice};

const N: usize = 4;
/// For each algorithm: the operators that modulate operators 1 to 4, as bits,
/// and which operators are heard. In the order of `pf_model::ALGORITHMS`.
const ALGORITHMS: [([u8; N], u8); 8] = [
    ([0b0010, 0b0100, 0b1000, 0], 0b0001),
    ([0b0010, 0b1100, 0, 0], 0b0001),
    ([0b0110, 0, 0b1000, 0], 0b0001),
    ([0b0010, 0, 0b1000, 0], 0b0101),
    ([0b0100, 0b0100, 0b1000, 0], 0b0011),
    ([0b1000, 0b1000, 0b1000, 0], 0b0111),
    ([0, 0, 0b1000, 0], 0b0111),
    ([0, 0, 0, 0], 0b1111),
];
/// Phase swing of a modulator at full level, in cycles (10 radians).
const DEPTH: f32 = 10.0 / std::f32::consts::TAU;
/// Self-modulation at full feedback, in cycles. Just past the point where the
/// sine has turned into a saw; beyond it only noise would be added.
const FEEDBACK_DEPTH: f32 = 1.25 / std::f32::consts::TAU;

/// Reduce modulation depths so that no operator's sidebands pass `top` Hz,
/// from where folding would become audible. Sidebands reach about (depth + 1)
/// times the bandwidth of the modulator, which is itself wide when modulated.
fn limit_depth(depth: &mut [f32; N], hz: &[f32; N], mods: [u8; N], feedback: f32, top: f32) {
    let mut reach = *hz;
    reach[N - 1] *= 1.0 + 3.0 * feedback;
    for i in (0..N - 1).rev() {
        let by = |k: &usize| mods[i] & (1 << k) != 0;
        let widest = (0..N).filter(by).map(|k| reach[k]).fold(0.0, f32::max);
        let swing: f32 = (0..N).filter(by).map(|k| depth[k] * std::f32::consts::TAU * reach[k]).sum();
        let room = (top - hz[i] - widest).max(0.0);
        if swing > room {
            (0..N).filter(by).for_each(|k| depth[k] *= room / swing);
        }
        if swing > 0.0 {
            reach[i] = hz[i] + widest + swing.min(room);
        }
    }
}

/// Sine of a phase in cycles, accurate to about 4e-6.
#[inline]
fn sine(x: f32) -> f32 {
    // Nearest whole number for any phase that occurs here; depths stay below 100.
    let x = x - ((x + 1_024.5) as i32 - 1_024) as f32;
    // Fold the outer quarters back. Phases are too irregular for branches.
    let x = x.min(0.5 - x).max(-0.5 - x);
    let t = x * std::f32::consts::TAU;
    let s = t * t;
    t * (1.0 + s * (-1.0 / 6.0 + s * (1.0 / 120.0 + s * (-1.0 / 5_040.0 + s * (1.0 / 362_880.0)))))
}

/// Halves the sample rate with two all-pass branches; about 70 dB down from
/// 0.6 of the output rate, flat to 0.4.
#[derive(Clone, Copy, Debug, Default)]
struct Halver {
    z: [[f32; 2]; 4],
}

impl Halver {
    #[inline]
    fn tick(&mut self, first: f32, second: f32) -> f32 {
        const A: [f32; 2] = [0.079_866_43, 0.545_353_65];
        const B: [f32; 2] = [0.283_829_34, 0.834_411_9];
        let mut pass = |x: f32, at: usize, k: [f32; 2]| {
            let mut x = x;
            for (i, k) in k.iter().enumerate() {
                let z = &mut self.z[at + i];
                let y = k * (x - z[1]) + z[0];
                *z = [x, flush(y)];
                x = y;
            }
            x
        };
        0.5 * (pass(second, 0, A) + pass(first, 2, B))
    }
}

#[derive(Clone)]
pub struct FmVoice {
    phase: [f32; N],
    dt: [f32; N],
    env: [Adsr; N],
    /// Output level or modulation depth of each operator, moving to its goal.
    level: [f32; N],
    step: [f32; N],
    algorithm: usize,
    feedback: f32,
    back: [f32; 2],
    /// How much the modulation differs between the sides.
    skew: f32,
    pan: [(f32, f32); N],
    out: [Halver; 2],
    fresh: bool,
}

pub type FmSynth = Keys<FmVoice>;

impl FmSynth {
    pub fn new(i: &Instrument, rate: f32) -> Self {
        Self::with_data(i, (), rate)
    }
}

impl Source for FmVoice {
    const KIND: InstrumentKind = InstrumentKind::Fm;
    const VOICES: usize = 12;
    type Data = ();

    fn new(seed: u32) -> Self {
        Self {
            phase: [0.0; N],
            dt: [0.0; N],
            env: Default::default(),
            level: [0.0; N],
            step: [0.0; N],
            algorithm: 0,
            feedback: 0.0,
            back: [0.0; 2],
            // Neighbouring voices lean to opposite sides.
            skew: if seed.is_multiple_of(2) { 1.0 } else { -1.0 },
            pan: [(1.0, 1.0); N],
            out: Default::default(),
            fresh: true,
        }
    }
    fn start(&mut self, _: &Values, (): &(), fresh: bool) {
        if fresh {
            self.phase = [0.0; N];
            self.back = [0.0; 2];
            self.out = Default::default();
            self.env.iter_mut().for_each(Adsr::reset);
            self.fresh = true;
        }
        self.env.iter_mut().for_each(Adsr::trigger);
    }
    fn release(&mut self) {
        self.env.iter_mut().for_each(Adsr::release);
    }
    fn control(&mut self, p: &Values, pitch: f32, vel: u8, (): &(), rate: f32) {
        self.algorithm = (p.get(ALGORITHM) as usize).min(ALGORITHMS.len() - 1);
        let (mods, heard) = ALGORITHMS[self.algorithm];
        let hz = pitch_hz(pitch);
        let op = |i: usize, k: usize| p.get(OPS + i * STRIDE + k);
        let f: [f32; N] = std::array::from_fn(|i| {
            let r = RATIOS[(op(i, RATIO) as usize).min(RATIOS.len() - 1)].1;
            let fine = op(i, FINE);
            if fine == 0.0 { hz * r } else { hz * r * 2f32.powf(fine / 1_200.0) }
        });
        let carriers = heard.count_ones() as f32;
        let width = p.get(voice::WIDTH);
        let feedback = p.get(FEEDBACK);
        let mut goal: [f32; N] = std::array::from_fn(|i| {
            // Operators near or above half the sample rate fade away.
            let fits = ((0.5 - f[i] / rate) * 10.0).clamp(0.0, 1.0);
            let level = op(i, LEVEL) * velocity_gain(vel, op(i, VELOCITY)) * fits;
            if heard & (1 << i) != 0 { level / carriers.sqrt() } else { level * level * DEPTH * p.get(INDEX) }
        });
        limit_depth(&mut goal, &f, mods, feedback, 1.4 * rate);
        let mut n = 0;
        for (i, goal) in goal.into_iter().enumerate() {
            self.env[i].set(op(i, ATTACK), op(i, DECAY), op(i, SUSTAIN), op(i, RELEASE), rate);
            // The oscillators run at twice the sample rate.
            self.dt[i] = (f[i] / (2.0 * rate)).min(0.5);
            if heard & (1 << i) != 0 {
                let side = if carriers < 2.0 { 0.0 } else { (n as f32 / (carriers - 1.0) * 2.0 - 1.0) * width };
                self.pan[i] = pan_gains(side * self.skew.signum());
                n += 1;
            }
            if self.fresh {
                self.level[i] = goal;
            }
            self.step[i] = (goal - self.level[i]) / CONTROL as f32;
        }
        self.fresh = false;
        self.skew = self.skew.signum() * (0.25 * width).max(1e-6);
        self.feedback = feedback * FEEDBACK_DEPTH * (4.0 - 20.0 * f[3] / rate).clamp(0.0, 1.0);
    }
    #[inline]
    fn next(&mut self, (): &()) -> [f32; 2] {
        let (mods, heard) = ALGORITHMS[self.algorithm];
        let mut amp = [0.0; N];
        for i in 0..N {
            self.level[i] += self.step[i];
            amp[i] = self.level[i] * self.env[i].next();
        }
        let mut two = [[0.0f32; 2]; 2];
        for out in &mut two {
            let mut y = [0.0f32; N];
            for i in (0..N).rev() {
                let mut m = 0.0;
                for (k, y) in y.iter().enumerate().skip(i + 1) {
                    if mods[i] & (1 << k) != 0 {
                        m += y;
                    }
                }
                let ph = self.phase[i];
                if heard & (1 << i) != 0 {
                    let (a, b) = if m == 0.0 && i != N - 1 {
                        let s = sine(ph);
                        (s, s)
                    } else {
                        let back = if i == N - 1 { self.feed() } else { 0.0 };
                        let a = sine(ph + back + m * (1.0 + self.skew));
                        let b = if m == 0.0 { a } else { sine(ph + m * (1.0 - self.skew)) };
                        (a, b)
                    };
                    if i == N - 1 {
                        self.back = [a, self.back[0]];
                    }
                    out[0] += a * amp[i] * self.pan[i].0;
                    out[1] += b * amp[i] * self.pan[i].1;
                } else {
                    let back = if i == N - 1 { self.feed() } else { 0.0 };
                    let s = sine(ph + back + m);
                    if i == N - 1 {
                        self.back = [s, self.back[0]];
                    }
                    y[i] = s * amp[i];
                }
                let next = ph + self.dt[i];
                self.phase[i] = if next >= 1.0 { next - 1.0 } else { next };
            }
        }
        std::array::from_fn(|c| self.out[c].tick(two[0][c], two[1][c]))
    }
    fn done(&self) -> bool {
        let heard = ALGORITHMS[self.algorithm].1;
        self.env.iter().enumerate().all(|(i, e)| heard & (1 << i) == 0 || !e.active())
    }
}

impl FmVoice {
    /// Operator 4 modulating itself. Averaging two outputs stops the loop from
    /// oscillating at the sample rate; a sine is bounded whatever it is fed.
    #[inline]
    fn feed(&self) -> f32 {
        (self.back[0] + self.back[1]) * 0.5 * self.feedback
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sine_is_accurate() {
        for i in -4_000..4_000 {
            let x = i as f32 / 1_000.0;
            assert!((sine(x) - (x as f64 * std::f64::consts::TAU).sin() as f32).abs() < 8e-6, "{x}");
        }
    }
    #[test]
    fn halver_passes_lows_and_stops_aliases() {
        // Frequencies relative to the output rate.
        let gain = |f: f64| {
            let mut h = Halver::default();
            let x = |i: usize| (std::f64::consts::TAU * f * i as f64 / 2.0).sin() as f32;
            let y: Vec<f32> = (0..8_000).map(|i| h.tick(x(2 * i), x(2 * i + 1))).collect();
            (y[1_000..].iter().map(|v| v * v).sum::<f32>() / 7_000.0 * 2.0).sqrt()
        };
        for f in [0.01, 0.1, 0.3, 0.39] {
            assert!((gain(f) - 1.0).abs() < 0.01, "{f}: {}", gain(f));
        }
        for f in [0.62, 0.7, 0.8, 0.95] {
            assert!(gain(f) < 0.001, "{f}: {}", gain(f));
        }
    }
}
