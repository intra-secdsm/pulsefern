use crate::*;
use pf_model::{EffectKind, MAX_FX_PARAMS};

/// Waveshaper running at twice the sample rate to keep aliasing down.
#[derive(Clone, Debug, Default)]
pub struct Distortion {
    up: [[Svf; 2]; 2],
    down: [[Svf; 2]; 2],
    tone: [Svf; 2],
    dc: [DcBlock; 2],
}

impl Distortion {
    /// Parameters: drive, shape, tone, output.
    fn process(&mut self, l: &mut Block, r: &mut Block, p: &[f32], rate: f32) {
        let gain = db(p[0]);
        let out = db(p[3]);
        let half = [SvfCoef::new(rate * 0.42, 1.85, rate * 2.0), SvfCoef::new(rate * 0.42, 0.765, rate * 2.0)];
        let tone = SvfCoef::new(p[2], 1.414, rate);
        let shape = p[1] as u8;
        for (c, b) in [l, r].into_iter().enumerate() {
            for s in b.iter_mut() {
                let mut y = 0.0;
                for x in [*s * 2.0, 0.0] {
                    let mut v = x * gain;
                    for (f, k) in self.up[c].iter_mut().zip(&half) {
                        v = f.tick(v, k).low;
                    }
                    v = match shape {
                        // A little asymmetry adds even harmonics.
                        0 => tanh(v + 0.15) - 0.148_887,
                        1 => v.clamp(-1.0, 1.0),
                        _ => (v * 1.2).sin(),
                    };
                    for (f, k) in self.down[c].iter_mut().zip(&half) {
                        v = f.tick(v, k).low;
                    }
                    y = v;
                }
                *s = self.tone[c].tick(self.dc[c].tick(y, rate), &tone).low * out;
            }
            self.tone[c].settle();
            self.up[c].iter_mut().chain(&mut self.down[c]).for_each(Svf::settle);
        }
    }
}

#[derive(Clone, Debug)]
enum Unit {
    Eq(Eq3),
    Filter { f: [MultiFilter; 2], lfo: Lfo },
    Distortion(Box<Distortion>),
    Chorus(Chorus),
    Delay(Delay),
    Reverb(Box<Reverb>),
    Compressor(Compressor),
    Limiter(Box<Limiter>),
    Phaser(Phaser),
    Flanger(Flanger),
    Crusher(Crusher),
    Width(Width),
    Sidechain(Sidechain),
    Repeat(Repeater),
}

/// An insert effect with smoothed parameters, wet/dry mix and click-free bypass.
#[derive(Clone, Debug)]
pub struct FxUnit {
    pub kind: EffectKind,
    /// Index of the track a sidechain listens to.
    pub key: Option<u16>,
    unit: Unit,
    params: [Smooth; MAX_FX_PARAMS],
    wet: Smooth,
    rate: f32,
}

impl FxUnit {
    /// Allocates delay memory; call off the audio thread.
    pub fn new(kind: EffectKind, params: &[f32], bypass: bool, rate: f32) -> Self {
        let unit = match kind {
            EffectKind::Eq => Unit::Eq(Eq3::default()),
            EffectKind::Filter => Unit::Filter { f: Default::default(), lfo: Lfo::new(7) },
            EffectKind::Distortion => Unit::Distortion(Box::default()),
            EffectKind::Chorus => Unit::Chorus(Chorus::new(rate)),
            EffectKind::Delay => Unit::Delay(Delay::new(rate)),
            EffectKind::Reverb => Unit::Reverb(Box::new(Reverb::new(rate))),
            EffectKind::Compressor => Unit::Compressor(Compressor::default()),
            EffectKind::Limiter => Unit::Limiter(Box::default()),
            EffectKind::Phaser => Unit::Phaser(Phaser::default()),
            EffectKind::Flanger => Unit::Flanger(Flanger::new(rate)),
            EffectKind::Crusher => Unit::Crusher(Crusher::default()),
            EffectKind::Width => Unit::Width(Width::default()),
            EffectKind::Sidechain => Unit::Sidechain(Sidechain::default()),
            EffectKind::Repeat => Unit::Repeat(Repeater::new(rate)),
        };
        let mut s = [Smooth::default(); MAX_FX_PARAMS];
        for (s, v) in s.iter_mut().zip(params) {
            s.snap(*v);
        }
        Self { kind, key: None, unit, params: s, wet: Smooth::new(if bypass { 0.0 } else { 1.0 }), rate }
    }

    pub fn set_param(&mut self, i: usize, v: f32) {
        if let (Some(spec), Some(p)) = (self.kind.specs().get(i), self.params.get_mut(i)) {
            let v = spec.sanitize(v);
            if spec.smoothed() { p.target = v } else { p.snap(v) }
        }
    }
    pub fn set_bypass(&mut self, b: bool) {
        self.wet.target = if b { 0.0 } else { 1.0 };
    }
    /// Gain reduction for display, in dB.
    pub fn reduction_db(&self) -> f32 {
        match &self.unit {
            Unit::Compressor(c) => c.reduction_db(),
            Unit::Limiter(l) => l.reduction_db(),
            Unit::Sidechain(s) => s.reduction_db(),
            _ => 0.0,
        }
    }
    /// Return to the initial silent state without allocating.
    pub fn rescue(&mut self) {
        match &mut self.unit {
            Unit::Eq(e) => *e = Eq3::default(),
            Unit::Filter { f, .. } => *f = Default::default(),
            Unit::Distortion(d) => **d = Distortion::default(),
            Unit::Chorus(c) => c.clear(),
            Unit::Delay(d) => d.clear(),
            Unit::Reverb(r) => r.clear(),
            Unit::Compressor(c) => *c = Compressor::default(),
            Unit::Limiter(l) => **l = Limiter::default(),
            Unit::Phaser(u) => *u = Phaser::default(),
            Unit::Flanger(u) => u.clear(),
            Unit::Crusher(u) => *u = Crusher::default(),
            Unit::Width(u) => *u = Width::default(),
            Unit::Sidechain(u) => *u = Sidechain::default(),
            Unit::Repeat(u) => u.clear(),
        }
    }

    /// The unit keeps running while bypassed so that re-enabling it neither
    /// clicks nor replays stale audio; its output is then exactly the input.
    /// The limiter's look-ahead latency therefore disappears while it is bypassed.
    pub fn process(&mut self, l: &mut Block, r: &mut Block, c: &Ctx) {
        self.process_keyed(l, r, None, c);
    }
    /// The same with the signal a sidechain listens to.
    pub fn process_keyed(&mut self, l: &mut Block, r: &mut Block, key: Option<&Block>, c: &Ctx) {
        let (dl, dr) = (*l, *r);
        let mut p = [0.0; MAX_FX_PARAMS];
        let n = self.kind.specs().len();
        let mut mix = (1.0, 0.0);
        let has_mix = self.kind.specs()[n - 1].key == "mix";
        for i in 0..n {
            if has_mix && i == n - 1 {
                mix = self.params[i].ramp();
            } else {
                p[i] = self.params[i].step();
            }
        }
        match &mut self.unit {
            Unit::Eq(e) => {
                let b = [
                    EqCoef::new(Band::LowShelf, p[1], p[0], self.rate),
                    EqCoef::new(Band::Bell, p[3], p[2], self.rate),
                    EqCoef::new(Band::HighShelf, p[5], p[4], self.rate),
                ];
                e.process(l, r, &b);
            }
            Unit::Filter { f, lfo } => {
                let ticks = pf_model::DIVISIONS[(p[4] as usize).min(pf_model::DIVISIONS.len() - 1)].1;
                let m = lfo.next(0, QUANTUM as f32 / (ticks as f32 * c.tick_len));
                let hz = p[1] * 2f32.powf(m * p[3] * 3.0);
                let k = MultiCoef::new(p[0] as u8, hz, p[2], 0.0, self.rate);
                for (f, b) in f.iter_mut().zip([&mut *l, &mut *r]) {
                    b.iter_mut().for_each(|x| *x = f.tick(*x, &k));
                    f.settle();
                }
            }
            Unit::Distortion(d) => d.process(l, r, &p, self.rate),
            Unit::Chorus(u) => u.process(l, r, &p, self.rate),
            Unit::Delay(d) => d.process(l, r, &p, c),
            Unit::Reverb(v) => v.process(l, r, &p, self.rate),
            Unit::Compressor(u) => u.process(l, r, &p, self.rate),
            Unit::Limiter(u) => u.process(l, r, &p, self.rate),
            Unit::Phaser(u) => u.process(l, r, &p, self.rate),
            Unit::Flanger(u) => u.process(l, r, &p, self.rate),
            Unit::Crusher(u) => u.process(l, r, &p, self.rate),
            Unit::Width(u) => u.process(l, r, &p, self.rate),
            Unit::Sidechain(u) => u.process(l, r, key, &p, self.rate),
            Unit::Repeat(u) => {
                let ticks = pf_model::DIVISIONS[(p[1] as usize).min(pf_model::DIVISIONS.len() - 1)].1;
                u.process(l, r, &Repeat { on: p[0] >= 0.5, ticks, gate: p[2], fade: p[3] }, c);
            }
        }
        if has_mix && (mix.0 != 1.0 || mix.1 != 0.0) {
            blend(&dl, l, mix);
            blend(&dr, r, mix);
        }
        let wet = self.wet.ramp();
        if wet.0 == 0.0 && wet.1 == 0.0 {
            *l = dl;
            *r = dr;
        } else if wet.0 != 1.0 || wet.1 != 0.0 {
            blend(&dl, l, wet);
            blend(&dr, r, wet);
        }
    }
}
