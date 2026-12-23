use crate::{flush, tanh};
use std::f32::consts::PI;

/// Trapezoidal state-variable filter (Simper form); stable for every cutoff
/// below Nyquist and under fast modulation.
#[derive(Clone, Copy, Debug, Default)]
pub struct Svf {
    s1: f32,
    s2: f32,
}

#[derive(Clone, Copy, Debug)]
pub struct SvfCoef {
    a1: f32,
    a2: f32,
    a3: f32,
    k: f32,
}

impl SvfCoef {
    /// `k` is the damping, 1/Q.
    pub fn new(hz: f32, k: f32, rate: f32) -> Self {
        let g = (PI * (hz / rate).clamp(1e-5, 0.49)).tan();
        let a1 = 1.0 / (1.0 + g * (g + k));
        Self { a1, a2: g * a1, a3: g * g * a1, k }
    }
}

pub struct Taps {
    pub low: f32,
    pub band: f32,
    pub high: f32,
}

impl Svf {
    #[inline]
    pub fn tick(&mut self, x: f32, c: &SvfCoef) -> Taps {
        let v3 = x - self.s2;
        let v1 = c.a1 * self.s1 + c.a2 * v3;
        let v2 = self.s2 + c.a2 * self.s1 + c.a3 * v3;
        self.s1 = 2.0 * v1 - self.s1;
        self.s2 = 2.0 * v2 - self.s2;
        Taps { low: v2, band: v1, high: x - c.k * v1 - v2 }
    }
    /// Same filter with a saturating integrator, which tames self-resonance.
    #[inline]
    pub fn tick_sat(&mut self, x: f32, c: &SvfCoef) -> Taps {
        let t = self.tick(x, c);
        self.s1 = 3.0 * tanh(self.s1 * (1.0 / 3.0));
        t
    }
    pub fn settle(&mut self) {
        self.s1 = flush(self.s1);
        self.s2 = flush(self.s2);
    }
    pub fn reset(&mut self) {
        *self = Self::default();
    }
}

/// The five-mode filter used by instruments and the filter effect.
#[derive(Clone, Copy, Debug, Default)]
pub struct MultiFilter {
    a: Svf,
    b: Svf,
}

#[derive(Clone, Copy, Debug)]
pub struct MultiCoef {
    mode: u8,
    a: SvfCoef,
    b: SvfCoef,
    drive: f32,
    comp: f32,
}

impl MultiCoef {
    /// `mode` follows `pf_model::FILTERS`; `res` and `drive` are 0..1.
    pub fn new(mode: u8, hz: f32, res: f32, drive: f32, rate: f32) -> Self {
        let res = res.clamp(0.0, 1.0);
        let hz = hz.clamp(16.0, rate * 0.45);
        // Two-pole Butterworth damping at zero resonance down to a high Q.
        let k = 1.414 * (1.0 - res).powf(1.6) + 0.045;
        let g = 1.0 + 7.0 * drive * drive;
        Self {
            mode,
            a: SvfCoef::new(hz, k, rate),
            b: SvfCoef::new(hz, 1.414 - 0.5 * res, rate),
            drive: g,
            comp: 1.0 / (g.sqrt() * (1.0 + 0.6 * res)),
        }
    }
}

impl MultiFilter {
    #[inline]
    pub fn tick(&mut self, x: f32, c: &MultiCoef) -> f32 {
        let x = if c.drive > 1.0 { 1.5 * tanh(x * c.drive * (1.0 / 1.5)) } else { x };
        let t = self.a.tick_sat(x, &c.a);
        c.comp
            * match c.mode {
                0 => self.b.tick(t.low, &c.b).low,
                1 => t.low,
                2 => t.high,
                3 => t.band,
                _ => t.low + t.high,
            }
    }
    pub fn settle(&mut self) {
        self.a.settle();
        self.b.settle();
    }
    pub fn reset(&mut self) {
        *self = Self::default();
    }
}

/// One band of an equaliser.
#[derive(Clone, Copy, Debug)]
pub enum Band {
    LowShelf,
    Bell,
    HighShelf,
}

#[derive(Clone, Copy, Debug)]
pub struct EqCoef {
    c: SvfCoef,
    m0: f32,
    m1: f32,
    m2: f32,
    pub flat: bool,
}

impl EqCoef {
    pub fn new(band: Band, hz: f32, gain_db: f32, rate: f32) -> Self {
        let a = 10f32.powf(gain_db / 40.0);
        let k = 1.0 / 0.8;
        let g = (PI * (hz / rate).clamp(1e-5, 0.49)).tan();
        let mk = |g: f32, k: f32| {
            let a1 = 1.0 / (1.0 + g * (g + k));
            SvfCoef { a1, a2: g * a1, a3: g * g * a1, k }
        };
        let (c, m0, m1, m2) = match band {
            Band::LowShelf => (mk(g / a.sqrt(), k), 1.0, k * (a - 1.0), a * a - 1.0),
            Band::Bell => (mk(g, k / a), 1.0, k / a * (a * a - 1.0), 0.0),
            Band::HighShelf => (mk(g * a.sqrt(), k), a * a, k * (1.0 - a) * a, 1.0 - a * a),
        };
        Self { c, m0, m1, m2, flat: gain_db.abs() < 0.01 }
    }
    #[inline]
    pub fn tick(&self, f: &mut Svf, x: f32) -> f32 {
        let t = f.tick(x, &self.c);
        self.m0 * x + self.m1 * t.band + self.m2 * t.low
    }
}

/// Stereo three-band equaliser.
#[derive(Clone, Copy, Debug, Default)]
pub struct Eq3 {
    f: [[Svf; 2]; 3],
}

impl Eq3 {
    pub fn process(&mut self, l: &mut [f32], r: &mut [f32], bands: &[EqCoef; 3]) {
        for (f, c) in self.f.iter_mut().zip(bands) {
            if c.flat {
                // A flat band is the identity; keep it cheap and bit-exact.
                *f = Default::default();
                continue;
            }
            for x in l.iter_mut() {
                *x = c.tick(&mut f[0], *x);
            }
            for x in r.iter_mut() {
                *x = c.tick(&mut f[1], *x);
            }
            f[0].settle();
            f[1].settle();
        }
    }
}

/// Removes DC left by asymmetric waveshaping (about 5 Hz corner).
#[derive(Clone, Copy, Debug, Default)]
pub struct DcBlock {
    x: f32,
    y: f32,
}

impl DcBlock {
    #[inline]
    pub fn tick(&mut self, x: f32, rate: f32) -> f32 {
        let y = x - self.x + (1.0 - 31.4 / rate) * self.y;
        self.x = x;
        self.y = flush(y);
        y
    }
}
