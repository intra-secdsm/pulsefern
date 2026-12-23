use crate::{AssetLookup, Tail, Trigger};
use pf_dsp::*;
use pf_model::*;
use std::f32::consts::TAU;
use std::sync::Arc;

/// Inharmonic partials shared by hats and cymbals, in Hz before tuning.
const METAL: [f32; 6] = [263.0, 400.0, 421.0, 474.0, 587.0, 845.0];

#[derive(Clone, Copy, Debug, Default)]
struct Layer {
    pos: f64,
    step: f64,
    on: bool,
}

#[derive(Clone, Debug)]
struct DrumVoice {
    model: DrumModel,
    on: bool,
    amp: Decay,
    sweep: Decay,
    click: Decay,
    phase: [f32; 6],
    hz: f32,
    bend: f32,
    bend_step: f32,
    tone: f32,
    snap: f32,
    sweep_amt: f32,
    drive: f32,
    gain: (f32, f32),
    mix: f32,
    f1: Svf,
    f2: Svf,
    c1: SvfCoef,
    c2: SvfCoef,
    noise: Noise,
    t: f32,
    layer: Layer,
    /// Extra fade applied after a choke.
    cut: f32,
    last: (f32, f32),
}

/// One synthesized (and optionally sampled) voice per lane.
pub struct DrumMachine {
    lanes: Vec<LaneRt>,
    pub(crate) tail: Tail,
    rate: f32,
}

struct LaneRt {
    params: [f32; drum::COUNT],
    choke: u8,
    sample: Option<Arc<SampleData>>,
    v: DrumVoice,
}

impl DrumMachine {
    pub fn new(i: &Instrument, assets: AssetLookup, rate: f32) -> Self {
        let lanes = i
            .lanes
            .iter()
            .take(MAX_LANES)
            .enumerate()
            .map(|(n, l)| LaneRt {
                params: std::array::from_fn(|k| l.params[k]),
                choke: l.choke,
                sample: l.sample.and_then(assets),
                v: DrumVoice::new(l.model, n as u32 + 1, rate),
            })
            .collect();
        Self { lanes, tail: Tail::default(), rate }
    }
    pub fn set_param(&mut self, id: u16, v: f32) {
        if let Some(l) = self.lanes.get_mut((id / DRUM_STRIDE) as usize)
            && let Some(p) = l.params.get_mut((id % DRUM_STRIDE) as usize)
        {
            *p = v;
        }
    }
    pub fn note_on(&mut self, t: &Trigger) {
        let n = t.pitch as usize;
        let Some(group) = self.lanes.get(n).map(|l| l.choke) else { return };
        if group != 0 {
            for (i, l) in self.lanes.iter_mut().enumerate() {
                if i != n && l.choke == group && l.v.on {
                    // About 4 ms to silence.
                    l.v.cut = (-1.0 / (0.0008 * self.rate)).exp();
                }
            }
        }
        let lane = &mut self.lanes[n];
        let mut p = lane.params;
        for l in t.locks {
            if let Target::Inst(i) = l.target
                && (i / DRUM_STRIDE) as usize == n
                && let Some(x) = p.get_mut((i % DRUM_STRIDE) as usize)
            {
                *x = l.value;
            }
        }
        if lane.v.on {
            self.tail.add(lane.v.last.0, lane.v.last.1);
        }
        lane.v.start(&p, t, lane.sample.as_deref(), self.rate);
    }
    pub fn kill(&mut self) {
        for l in &mut self.lanes {
            if l.v.on {
                self.tail.add(l.v.last.0, l.v.last.1);
                l.v.on = false;
            }
        }
    }
    pub fn active(&self) -> usize {
        self.lanes.iter().filter(|l| l.v.on).count()
    }
    pub fn render(&mut self, l: &mut Block, r: &mut Block, from: usize, to: usize) {
        for lane in self.lanes.iter_mut().filter(|x| x.v.on) {
            let s = lane.sample.as_deref();
            for i in from..to {
                let (a, b) = lane.v.tick(s, self.rate);
                l[i] += a;
                r[i] += b;
            }
            lane.v.f1.settle();
            lane.v.f2.settle();
        }
        for i in from..to {
            let (a, b) = self.tail.next();
            l[i] += a;
            r[i] += b;
        }
    }
}

impl DrumVoice {
    fn new(model: DrumModel, seed: u32, rate: f32) -> Self {
        let c = SvfCoef::new(1_000.0, 1.0, rate);
        Self {
            model,
            on: false,
            amp: Decay::default(),
            sweep: Decay::default(),
            click: Decay::default(),
            phase: [0.0; 6],
            hz: 0.0,
            bend: 1.0,
            bend_step: 1.0,
            tone: 0.0,
            snap: 0.0,
            sweep_amt: 0.0,
            drive: 0.0,
            gain: (0.0, 0.0),
            mix: 0.0,
            f1: Svf::default(),
            f2: Svf::default(),
            c1: c,
            c2: c,
            noise: Noise::new(seed),
            t: 0.0,
            layer: Layer::default(),
            cut: 1.0,
            last: (0.0, 0.0),
        }
    }

    fn start(&mut self, p: &[f32; drum::COUNT], t: &Trigger, sample: Option<&SampleData>, rate: f32) {
        use DrumModel::*;
        let ratio = 2f32.powf(p[drum::TUNE] / 12.0);
        let tone = p[drum::TONE];
        let base = match self.model {
            Kick => 47.0,
            Snare => 182.0,
            Tom => 110.0,
            Rim => 480.0,
            Cowbell => 540.0,
            Zap => 160.0,
            _ => 1.0,
        };
        self.hz = base * ratio;
        self.amp = Decay::start(p[drum::DECAY], rate);
        self.sweep = Decay::start(p[drum::SWEEP_TIME] * 3.0, rate);
        self.click = Decay::start(if self.model == Snare { p[drum::DECAY] * 1.15 } else { 0.012 }, rate);
        self.sweep_amt = p[drum::SWEEP];
        self.tone = tone;
        self.snap = p[drum::SNAP];
        self.drive = p[drum::DRIVE];
        self.mix = if sample.is_some() { p[drum::SAMPLE_MIX] } else { 0.0 };
        self.bend = 1.0;
        self.bend_step = 2f32.powf(t.slide as f32 / 12.0 / t.len_samples.max(1.0));
        // Bright partials keep free-running phases; tonal drums start at zero.
        if !matches!(self.model, ClosedHat | OpenHat | Cymbal) {
            self.phase = [0.0; 6];
        }
        let svf = |hz: f32, k: f32| SvfCoef::new((hz * ratio).clamp(30.0, rate * 0.45), k, rate);
        (self.c1, self.c2) = match self.model {
            Snare => (svf(900.0 + 3_500.0 * tone, 1.1), svf(6_000.0 + 7_000.0 * tone, 1.2)),
            Clap => (svf(800.0 + 1_100.0 * tone, 0.55), svf(500.0, 1.4)),
            ClosedHat | OpenHat => (svf(5_000.0 + 5_000.0 * tone, 0.9), svf(8_000.0 + 3_000.0 * tone, 1.0)),
            Cymbal => (svf(3_200.0 + 4_000.0 * tone, 0.8), svf(7_500.0 + 4_000.0 * tone, 0.9)),
            Rim => (svf(1_200.0 + 2_500.0 * tone, 0.6), svf(400.0, 1.4)),
            Cowbell => (svf(1_100.0 + 1_600.0 * tone, 0.5), svf(400.0, 1.4)),
            Shaker => (svf(4_000.0 + 5_000.0 * tone, 0.7), svf(3_000.0, 1.2)),
            Kick | Tom | Zap => (svf(1_500.0 + 6_000.0 * tone, 1.2), svf(300.0, 1.4)),
        };
        self.f1.reset();
        self.f2.reset();
        self.t = 0.0;
        self.cut = 1.0;
        let g = db(p[drum::LEVEL]) * velocity(t.vel) * if t.accent { 1.4 } else { 1.0 };
        let (a, b) = pan_gains(p[drum::PAN]);
        self.gain = (g * a, g * b);
        self.layer = match sample {
            Some(s) if self.mix > 0.0 && !s.frames.is_empty() => {
                Layer { pos: 0.0, step: s.rate as f64 / rate as f64 * ratio as f64, on: true }
            }
            _ => Layer::default(),
        };
        self.on = true;
    }

    #[inline]
    fn sine(&mut self, i: usize, hz: f32, rate: f32) -> f32 {
        let y = (self.phase[i] * TAU).sin();
        self.phase[i] += (hz * self.bend / rate).min(0.45);
        self.phase[i] -= self.phase[i].floor();
        y
    }

    /// Six ringing pulse partials, the classic source of electronic cymbals.
    #[inline]
    fn metal(&mut self, rate: f32) -> f32 {
        let mut y = 0.0;
        for (p, hz) in self.phase.iter_mut().zip(METAL) {
            y += if *p < 0.5 { 1.0 } else { -1.0 };
            *p += hz * self.hz * self.bend * 1.4 / rate;
            *p -= p.floor();
        }
        y * (1.0 / 6.0)
    }

    #[inline]
    fn tick(&mut self, sample: Option<&SampleData>, rate: f32) -> (f32, f32) {
        use DrumModel::*;
        let amp = self.amp.next();
        let sweep = self.sweep.next();
        let click = self.click.next();
        let n = self.noise.next();
        self.bend *= self.bend_step;
        let mut y = match self.model {
            Kick => {
                let hz = self.hz * (1.0 + self.sweep_amt * 7.0 * sweep * sweep);
                let body = self.sine(0, hz, rate);
                // Folding the sine a little adds the harmonics small speakers need.
                let body = body + self.tone * 0.35 * (body * 2.6).sin();
                let c = self.f1.tick(n, &self.c1).low;
                body * amp * 0.95 + c * click * self.snap * 0.9
            }
            Tom => {
                let hz = self.hz * (1.0 + self.sweep_amt * 1.6 * sweep);
                let body = self.sine(0, hz, rate) + 0.25 * self.tone * self.sine(1, hz * 1.52, rate);
                body * amp * 0.9 + self.f1.tick(n, &self.c1).low * click * self.snap * 0.5
            }
            Snare => {
                let hz = self.hz * (1.0 + self.sweep_amt * 1.2 * sweep);
                let body = self.sine(0, hz, rate) * 0.7 + self.sine(1, hz * 1.78, rate) * 0.45;
                let hiss = self.f1.tick(n, &self.c1);
                let hiss = self.f2.tick(hiss.high + hiss.band * 0.6, &self.c2).low;
                body * amp * amp * (1.0 - 0.7 * self.snap) + hiss * click * (0.25 + 0.95 * self.snap)
            }
            Clap => {
                let burst = if self.t < 0.033 {
                    let k = (self.t / 0.011).fract();
                    (-k * 5.5).exp()
                } else {
                    amp * 0.85
                };
                let b = self.f1.tick(n, &self.c1).band;
                self.f2.tick(b, &self.c2).high * burst * (1.6 + self.snap)
            }
            ClosedHat | OpenHat | Cymbal => {
                let m = self.metal(rate) * (1.0 - 0.6 * self.snap) + n * (0.2 + 0.6 * self.snap);
                let a = self.f1.tick(m, &self.c1).high;
                let b = self.f2.tick(a, &self.c2);
                let y = if self.model == Cymbal { a * 0.5 + b.band * 0.9 } else { b.high * 1.1 + b.band * 0.5 };
                y * amp * 1.5
            }
            Rim => {
                let body = self.sine(0, self.hz, rate) * 0.6 + self.sine(1, self.hz * 3.55, rate) * 0.7;
                let c = self.f1.tick(n + body, &self.c1).band;
                (body * 0.7 + c * self.snap) * amp + c * click * 0.5
            }
            Cowbell => {
                let mut m = 0.0;
                for (i, k) in [1.0, 1.481].into_iter().enumerate() {
                    m += if self.phase[i] < 0.5 { 0.5 } else { -0.5 };
                    self.phase[i] += self.hz * k * self.bend / rate;
                    self.phase[i] -= self.phase[i].floor();
                }
                let b = self.f1.tick(m, &self.c1).band;
                self.f2.tick(b, &self.c2).high * (amp * 0.6 + amp * click * 0.8) * 1.6
            }
            Shaker => {
                let attack = (self.t / (0.002 + 0.02 * (1.0 - self.snap))).min(1.0);
                let b = self.f1.tick(n, &self.c1).band;
                self.f2.tick(b, &self.c2).high * attack * amp * 1.6
            }
            Zap => {
                let hz = self.hz * (1.0 + self.sweep_amt * 30.0 * sweep);
                let y = self.sine(0, hz, rate);
                (y + self.tone * 0.5 * (y * 4.0).sin()) * amp * 0.8 + n * click * self.snap * 0.3
            }
        };
        if self.drive > 0.0 {
            let g = 1.0 + self.drive * self.drive * 14.0;
            y = tanh(y * g) / g.powf(0.35);
        }
        let mut done = amp < 1e-4 && click < 1e-4;
        if self.mix > 0.0 {
            y *= 1.0 - self.mix;
            if self.layer.on {
                match sample.and_then(|s| frame(s, self.layer.pos)) {
                    Some(f) => {
                        self.layer.pos += self.layer.step * self.bend as f64;
                        y += (f[0] + f[1]) * 0.5 * self.mix;
                        done = false;
                    }
                    None => self.layer.on = false,
                }
            }
        }
        if self.cut < 1.0 {
            self.gain.0 *= self.cut;
            self.gain.1 *= self.cut;
            done |= self.gain.0.abs() + self.gain.1.abs() < 1e-5;
        }
        self.t += 1.0 / rate;
        if done {
            self.on = false;
        }
        self.last = (y * self.gain.0, y * self.gain.1);
        self.last
    }
}

fn velocity(v: u8) -> f32 {
    crate::velocity_gain(v, 0.92)
}

/// Linear-interpolated stereo frame, `None` past the end.
fn frame(s: &SampleData, pos: f64) -> Option<[f32; 2]> {
    let i = pos as usize;
    let a = *s.frames.get(i)?;
    let b = s.frames.get(i + 1).copied().unwrap_or([0.0; 2]);
    let f = (pos - i as f64) as f32;
    Some([a[0] + (b[0] - a[0]) * f, a[1] + (b[1] - a[1]) * f])
}
