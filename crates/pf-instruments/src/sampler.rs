use crate::matrix::{NoteMod, NoteState, TrackMod};
use crate::{Tail, Trigger, VoiceLocks, velocity_gain};
use pf_dsp::*;
use pf_model::sampler::*;
use pf_model::{Instrument, InstrumentKind, SAMPLER, SampleData};
use std::sync::Arc;

const VOICES: usize = 12;
const CONTROL: u8 = 8;
/// Output frames over which a sample fades before its end point.
const END_FADE: f64 = 48.0;

#[derive(Clone, Copy)]
struct SampleVoice {
    id: u32,
    on: bool,
    held: bool,
    age: u32,
    pos: f64,
    step: f64,
    looping: bool,
    pitch: f32,
    target: f32,
    glide_k: f32,
    slide: f32,
    slide_step: f32,
    slide_left: f32,
    /// Pitch bend of the whole track, in semitones.
    bend: f32,
    vel: u8,
    accent: bool,
    gated: bool,
    amp: Adsr,
    flt: [MultiFilter; 2],
    coef: MultiCoef,
    open: bool,
    ctl: u8,
    gain: (f32, f32),
    gain_to: (f32, f32),
    region: (f64, f64, f64, f64),
    reverse: bool,
    locks: VoiceLocks,
    matrix: NoteMod,
    last: (f32, f32),
}

/// Pitched sample player with a fixed voice pool.
pub struct Sampler {
    sample: Option<Arc<SampleData>>,
    params: [Smooth; COUNT],
    cur: [f32; COUNT],
    voices: Vec<SampleVoice>,
    last_pitch: f32,
    serial: u32,
    matrix: TrackMod,
    pub(crate) tail: Tail,
    pub(crate) bend: Smooth,
    rate: f32,
}

impl Sampler {
    pub fn new(i: &Instrument, sample: Option<Arc<SampleData>>, rate: f32) -> Self {
        let params: [Smooth; COUNT] = std::array::from_fn(|k| Smooth::new(i.params[k]));
        Self {
            sample: sample.filter(|s| s.frames.len() >= 4),
            cur: params.map(|p| p.value),
            params,
            voices: (0..VOICES).map(|k| SampleVoice::new(k as u32, rate)).collect(),
            last_pitch: 60.0,
            serial: 0,
            matrix: TrackMod::new(InstrumentKind::Sampler),
            tail: Tail::default(),
            bend: Smooth::new(0.0),
            rate,
        }
    }
    pub fn set_param(&mut self, id: u16, v: f32) {
        if let (Some(p), Some(s)) = (self.params.get_mut(id as usize), SAMPLER.get(id as usize)) {
            if s.smoothed() { p.target = v } else { p.snap(v) }
        }
    }
    pub fn begin(&mut self) {
        for (c, p) in self.cur.iter_mut().zip(&mut self.params) {
            *c = p.step();
        }
        self.bend.step();
    }
    pub fn active(&self) -> usize {
        self.voices.iter().filter(|v| v.on).count()
    }
    pub fn note_on(&mut self, t: &Trigger) {
        if self.sample.is_none() {
            return;
        }
        self.serial = self.serial.wrapping_add(1);
        let locks = VoiceLocks::new(t.locks);
        if locks.get(POLY, self.cur[POLY]) < 0.5 {
            self.kill();
        }
        let Some(s) = &self.sample else { return };
        let serial = self.serial;
        let key = |v: &SampleVoice| match (v.on, v.held) {
            (false, _) => (0, 0),
            (true, false) => (1, u32::MAX - serial.wrapping_sub(v.age)),
            (true, true) => (2, u32::MAX - serial.wrapping_sub(v.age)),
        };
        let slot = (0..VOICES).min_by_key(|i| key(&self.voices[*i])).unwrap_or(0);
        let v = &mut self.voices[slot];
        if v.on {
            self.tail.add(v.last.0, v.last.1);
        }
        let from = if t.glide { self.last_pitch } else { t.pitch as f32 };
        v.bend = self.bend.value;
        v.start(t, locks, from, serial, &self.cur, s, &self.matrix, self.rate);
        self.last_pitch = t.pitch as f32;
    }
    pub fn note_off(&mut self, id: u32) {
        for v in self.voices.iter_mut().filter(|v| v.on && v.held && v.id == id) {
            v.held = false;
            v.matrix.release();
            // Looped voices must stop on release even in one-shot mode.
            if v.gated || v.looping {
                v.amp.release();
            }
        }
    }
    pub fn release_all(&mut self) {
        for v in self.voices.iter_mut().filter(|v| v.on) {
            v.held = false;
            v.matrix.release();
            v.amp.release();
        }
    }
    pub fn kill(&mut self) {
        for v in self.voices.iter_mut().filter(|v| v.on) {
            self.tail.add(v.last.0, v.last.1);
            v.on = false;
        }
    }
    pub fn render(&mut self, l: &mut Block, r: &mut Block, from: usize, to: usize, c: &Ctx) {
        if from == 0 {
            self.matrix.tick(&self.cur, c);
        }
        if let Some(s) = &self.sample {
            for v in self.voices.iter_mut().filter(|v| v.on) {
                v.bend = self.bend.value;
                v.render(l, r, from, to, &self.cur, s, &self.matrix, self.rate);
            }
        }
        for i in from..to {
            let (a, b) = self.tail.next();
            l[i] += a;
            r[i] += b;
        }
    }
}

/// Four-point Hermite interpolation, silent outside the sample.
#[inline]
pub(crate) fn read(f: &[[f32; 2]], pos: f64) -> [f32; 2] {
    let whole = pos as isize;
    let i = if whole as f64 > pos { whole - 1 } else { whole };
    let t = (pos - i as f64) as f32;
    let g = |k: isize| usize::try_from(i + k).ok().and_then(|k| f.get(k)).copied().unwrap_or([0.0; 2]);
    let inside = usize::try_from(i - 1).ok().and_then(|k| f.get(k..k + 4)?.first_chunk::<4>());
    let [a, b, c, d] = inside.copied().unwrap_or_else(|| [g(-1), g(0), g(1), g(2)]);
    std::array::from_fn(|k| {
        let m = 0.5 * (c[k] - a[k]);
        let n = 0.5 * (d[k] - b[k]);
        let w = b[k] - c[k];
        let c3 = 2.0 * w + m + n;
        let c2 = -3.0 * w - 2.0 * m - n;
        ((c3 * t + c2) * t + m) * t + b[k]
    })
}

impl SampleVoice {
    fn new(seed: u32, rate: f32) -> Self {
        Self {
            id: 0,
            on: false,
            held: false,
            age: 0,
            pos: 0.0,
            step: 1.0,
            looping: false,
            pitch: 60.0,
            target: 60.0,
            glide_k: 1.0,
            slide: 0.0,
            slide_step: 0.0,
            slide_left: 0.0,
            bend: 0.0,
            vel: 100,
            accent: false,
            gated: false,
            amp: Adsr::default(),
            flt: Default::default(),
            coef: MultiCoef::new(1, 18_000.0, 0.0, 0.0, rate),
            open: true,
            ctl: 0,
            gain: (0.0, 0.0),
            gain_to: (0.0, 0.0),
            region: (0.0, 0.0, 0.0, 0.0),
            reverse: false,
            locks: VoiceLocks::default(),
            matrix: NoteMod::new(seed),
            last: (0.0, 0.0),
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn start(
        &mut self,
        t: &Trigger,
        locks: VoiceLocks,
        from: f32,
        serial: u32,
        base: &[f32; COUNT],
        s: &SampleData,
        track: &TrackMod,
        rate: f32,
    ) {
        self.id = t.id;
        self.age = serial;
        self.vel = t.vel;
        self.accent = t.accent;
        self.pitch = from;
        self.target = t.pitch as f32;
        self.locks = locks;
        self.amp.reset();
        self.matrix.reset();
        self.matrix.start();
        self.route(base, track, rate);
        let v = self.matrix.values(base, locks);
        let p = |i: usize| v.get(i);
        let n = s.frames.len() as f64;
        let start = (p(START) as f64 * n).min(n - 2.0);
        let end = (p(END) as f64 * n).max(start + 2.0).min(n);
        // Loop points live inside the region; the fade never exceeds half the loop.
        let ls = (p(LOOP_START) as f64 * n).clamp(start, end - 2.0);
        let fade = (p(LOOP_FADE) as f64 * s.rate as f64).min((end - ls) * 0.5).min(ls - start).max(0.0);
        self.region = (start, end, ls, fade);
        self.reverse = p(REVERSE) >= 0.5;
        self.looping = p(LOOP) >= 0.5;
        let off = p(OFFSET) as f64 * (end - start - 2.0);
        self.pos = if self.reverse { end - 1.0 - off } else { start + off };
        self.gated = p(MODE) >= 0.5;
        self.glide_k = 1.0 - (-4.6 * CONTROL as f32 / (0.08 * rate)).exp();
        self.slide = 0.0;
        self.slide_left = if t.slide == 0 { 0.0 } else { t.len_samples.max(1.0) };
        self.slide_step = t.slide as f32 / t.len_samples.max(1.0);
        self.amp.trigger();
        self.flt = Default::default();
        self.ctl = 0;
        self.on = true;
        self.held = true;
        self.control(base, s, rate);
        self.gain = self.gain_to;
    }

    fn route(&mut self, base: &[f32; COUNT], track: &TrackMod, rate: f32) {
        let note = NoteState {
            vel: self.vel,
            accent: self.accent,
            pitch: self.target,
            amp: self.amp.level(),
            ..Default::default()
        };
        self.matrix.update(base, &self.locks, &note, track, CONTROL as f32, rate);
    }

    fn control(&mut self, base: &[f32; COUNT], s: &SampleData, rate: f32) {
        let v = self.matrix.values(base, self.locks);
        let p = |i: usize| v.get(i);
        self.pitch += (self.target - self.pitch) * self.glide_k;
        if self.slide_left > 0.0 {
            let n = (CONTROL as f32).min(self.slide_left);
            self.slide += self.slide_step * n;
            self.slide_left -= n;
        }
        let semis = self.pitch + self.slide + self.bend + p(TUNE) - p(ROOT);
        self.step = s.rate as f64 / rate as f64 * 2f64.powf(semis as f64 / 12.0);
        self.amp.set(p(ATTACK), p(DECAY), p(SUSTAIN), p(RELEASE), rate);
        let mode = p(FILTER_TYPE) as u8;
        // Fully open low-pass is skipped so untouched samples stay untouched.
        self.open = mode <= 1 && p(CUTOFF) >= 17_900.0 && p(RESONANCE) < 0.01;
        self.coef = MultiCoef::new(mode, p(CUTOFF), p(RESONANCE), 0.0, rate);
        let g = db(p(GAIN)) * velocity_gain(self.vel, p(VELOCITY)) * if self.accent { 1.4 } else { 1.0 };
        let (a, b) = pan_gains(p(PAN));
        self.gain_to = (g * a, g * b);
    }

    #[allow(clippy::too_many_arguments)]
    fn render(
        &mut self,
        l: &mut Block,
        r: &mut Block,
        from: usize,
        to: usize,
        base: &[f32; COUNT],
        s: &SampleData,
        track: &TrackMod,
        rate: f32,
    ) {
        let (start, end, ls, fade) = self.region;
        for i in from..to {
            if self.ctl == 0 {
                self.route(base, track, rate);
                self.control(base, s, rate);
                self.ctl = CONTROL;
            }
            self.ctl -= 1;
            let mut x = read(&s.frames, self.pos);
            let mut edge = 1.0f32;
            if self.reverse {
                self.pos -= self.step;
                if self.looping && self.pos < ls {
                    self.pos += (end - ls) * ((ls - self.pos) / (end - ls)).ceil();
                } else if !self.looping {
                    edge = ((self.pos - start) / (END_FADE * self.step)).clamp(0.0, 1.0) as f32;
                }
            } else {
                if self.looping && fade > 0.0 && self.pos > end - fade {
                    // Blend towards the audio leading into the loop start.
                    let m = ((self.pos - (end - fade)) / fade) as f32;
                    let y = read(&s.frames, self.pos - (end - ls));
                    x = [x[0] + (y[0] - x[0]) * m, x[1] + (y[1] - x[1]) * m];
                }
                self.pos += self.step;
                if self.looping && self.pos >= end {
                    self.pos = ls + (self.pos - end) % (end - ls);
                } else if !self.looping {
                    edge = ((end - self.pos) / (END_FADE * self.step)).clamp(0.0, 1.0) as f32;
                }
            }
            if !self.open {
                x = [self.flt[0].tick(x[0], &self.coef), self.flt[1].tick(x[1], &self.coef)];
            }
            let e = self.amp.next() * edge;
            self.gain.0 += (self.gain_to.0 - self.gain.0) * 0.05;
            self.gain.1 += (self.gain_to.1 - self.gain.1) * 0.05;
            self.last = (x[0] * e * self.gain.0, x[1] * e * self.gain.1);
            l[i] += self.last.0;
            r[i] += self.last.1;
            if !self.amp.active() || (!self.looping && edge <= 0.0) {
                self.on = false;
                self.last = (0.0, 0.0);
                break;
            }
        }
        self.flt.iter_mut().for_each(MultiFilter::settle);
    }
}
