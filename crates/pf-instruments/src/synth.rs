use crate::matrix::{NoteMod, NoteState, TrackMod, lfo_cycles};
use crate::{Tail, Trigger, VoiceLocks, velocity_gain};
use pf_dsp::*;
use pf_model::synth::*;
use pf_model::{Instrument, InstrumentKind, SYNTH, pitch_hz};

const POLY: usize = 12;
const MAX_UNISON: usize = 5;
/// Samples between filter and pitch updates inside a voice.
const CONTROL: u8 = 8;
const MAX_HELD: usize = 16;

#[derive(Clone, Copy)]
struct SynthVoice {
    id: u32,
    on: bool,
    held: bool,
    age: u32,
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
    amp: Adsr,
    filt: Adsr,
    osc: [[Osc; 2]; MAX_UNISON],
    sub: Osc,
    flt: [MultiFilter; 2],
    lfo: Lfo,
    noise: Noise,
    locks: VoiceLocks,
    since_off: u32,
    // Values refreshed at control rate.
    ctl: u8,
    coef: MultiCoef,
    dt: [[f32; 2]; MAX_UNISON],
    dt_sub: f32,
    pw: f32,
    gain: (f32, f32),
    gain_to: (f32, f32),
    pan: [[(f32, f32); 2]; MAX_UNISON],
    uni: usize,
    stereo: bool,
    waves: [Wave; 2],
    lev: [f32; 4],
    fenv: f32,
    lfo_now: f32,
    matrix: NoteMod,
    last: (f32, f32),
}

/// Subtractive synthesizer: one legato voice for bass, or a fixed voice pool.
pub struct Synth {
    params: [Smooth; COUNT],
    cur: [f32; COUNT],
    voices: Vec<SynthVoice>,
    mono: bool,
    held: [(u32, u8); MAX_HELD],
    n_held: usize,
    last_pitch: Option<f32>,
    serial: u32,
    global_lfo: Lfo,
    lfo_now: f32,
    matrix: TrackMod,
    pub(crate) tail: Tail,
    pub(crate) bend: Smooth,
    rate: f32,
}

impl Synth {
    pub fn new(i: &Instrument, mono: bool, rate: f32) -> Self {
        let params: [Smooth; COUNT] = std::array::from_fn(|k| Smooth::new(i.params[k]));
        let n = if mono { 1 } else { POLY };
        Self {
            cur: params.map(|p| p.value),
            params,
            voices: (0..n).map(|k| SynthVoice::new(k as u32, rate)).collect(),
            mono,
            held: [(0, 0); MAX_HELD],
            n_held: 0,
            last_pitch: None,
            serial: 0,
            global_lfo: Lfo::new(99),
            lfo_now: 0.0,
            matrix: TrackMod::new(if mono { InstrumentKind::Bass } else { InstrumentKind::Poly }),
            tail: Tail::default(),
            bend: Smooth::new(0.0),
            rate,
        }
    }
    pub fn set_param(&mut self, id: u16, v: f32) {
        if let (Some(p), Some(s)) = (self.params.get_mut(id as usize), SYNTH.get(id as usize)) {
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
        self.serial = self.serial.wrapping_add(1);
        let slot = if self.mono { 0 } else { self.choose() };
        if self.mono {
            if self.n_held == MAX_HELD {
                self.held.copy_within(1.., 0);
                self.n_held -= 1;
            }
            self.held[self.n_held] = (t.id, t.pitch);
            self.n_held += 1;
        }
        let v = &mut self.voices[slot];
        // A tie: the previous note is still held, or ended on this very sample.
        let tied = self.mono && t.glide && v.on && (v.held || v.since_off == 0);
        if v.on && !self.mono {
            self.tail.add(v.last.0, v.last.1);
            v.reset();
        }
        let from = if t.glide { self.last_pitch } else { None };
        v.bend = self.bend.value;
        v.start(t, from, tied, self.serial, &self.cur, &self.matrix, self.rate);
        self.last_pitch = Some(t.pitch as f32);
    }

    /// Idle first, then the quietest releasing voice, then the oldest.
    fn choose(&self) -> usize {
        let key = |v: &SynthVoice| match (v.on, v.held) {
            (false, _) => (0, 0),
            (true, false) => (1, (v.amp.level() * 1e6) as u32),
            (true, true) => (2, u32::MAX - self.serial.wrapping_sub(v.age)),
        };
        (0..self.voices.len()).min_by_key(|i| key(&self.voices[*i])).unwrap_or(0)
    }

    pub fn note_off(&mut self, id: u32) {
        if self.mono {
            let Some(i) = self.held[..self.n_held].iter().position(|h| h.0 == id) else { return };
            self.held.copy_within(i + 1..self.n_held, i);
            self.n_held -= 1;
            let v = &mut self.voices[0];
            if v.id != id {
                return;
            }
            // Fall back to the most recent key still down.
            if let Some(&(id, pitch)) = self.held[..self.n_held].last() {
                v.id = id;
                v.target = pitch as f32;
                v.glide_k = glide_coef(self.cur[GLIDE], self.rate);
                self.last_pitch = Some(pitch as f32);
            } else {
                v.release();
            }
        } else if let Some(v) = self.voices.iter_mut().find(|v| v.on && v.held && v.id == id) {
            v.release();
        }
    }
    pub fn release_all(&mut self) {
        self.n_held = 0;
        self.voices.iter_mut().filter(|v| v.held).for_each(SynthVoice::release);
    }
    pub fn kill(&mut self) {
        self.n_held = 0;
        for v in self.voices.iter_mut().filter(|v| v.on) {
            self.tail.add(v.last.0, v.last.1);
            v.reset();
        }
    }

    pub fn render(&mut self, l: &mut Block, r: &mut Block, from: usize, to: usize, c: &Ctx) {
        let p = &self.cur;
        let step = lfo_cycles(p[LFO_SYNC] >= 0.5, p[LFO_DIV], p[LFO_RATE], c);
        if from == 0 {
            self.matrix.tick(&self.cur, c);
            self.lfo_now = self.global_lfo.next(self.cur[LFO_WAVE] as u8, step * QUANTUM as f32);
        }
        for v in self.voices.iter_mut().filter(|v| v.on) {
            v.bend = self.bend.value;
            v.render(l, r, from, to, &self.cur, (self.lfo_now, step), &self.matrix, self.rate);
        }
        for i in from..to {
            let (a, b) = self.tail.next();
            l[i] += a;
            r[i] += b;
        }
    }
}

/// Per-control-step coefficient covering 99 % of the interval in `seconds`.
fn glide_coef(seconds: f32, rate: f32) -> f32 {
    1.0 - (-4.6 * CONTROL as f32 / (seconds * rate)).exp()
}

impl SynthVoice {
    fn new(seed: u32, rate: f32) -> Self {
        Self {
            id: 0,
            on: false,
            held: false,
            age: 0,
            pitch: 60.0,
            target: 60.0,
            glide_k: 1.0,
            slide: 0.0,
            slide_step: 0.0,
            slide_left: 0.0,
            bend: 0.0,
            vel: 100,
            accent: false,
            amp: Adsr::default(),
            filt: Adsr::default(),
            osc: Default::default(),
            sub: Osc::default(),
            flt: Default::default(),
            lfo: Lfo::new(seed + 11),
            noise: Noise::new(seed + 101),
            locks: VoiceLocks::default(),
            since_off: 0,
            ctl: 0,
            coef: MultiCoef::new(0, 1_000.0, 0.0, 0.0, rate),
            dt: Default::default(),
            dt_sub: 0.0,
            pw: 0.5,
            gain: (0.0, 0.0),
            gain_to: (0.0, 0.0),
            pan: Default::default(),
            uni: 1,
            stereo: false,
            waves: Default::default(),
            lev: [0.0; 4],
            fenv: 0.0,
            lfo_now: 0.0,
            matrix: NoteMod::new(seed),
            last: (0.0, 0.0),
        }
    }
    fn reset(&mut self) {
        self.on = false;
        self.held = false;
        self.amp.reset();
        self.filt.reset();
        self.matrix.reset();
        self.flt.iter_mut().for_each(MultiFilter::reset);
        self.last = (0.0, 0.0);
    }
    fn release(&mut self) {
        self.held = false;
        self.since_off = 0;
        self.amp.release();
        self.filt.release();
        self.matrix.release();
    }

    #[allow(clippy::too_many_arguments)]
    fn start(
        &mut self,
        t: &Trigger,
        from: Option<f32>,
        tied: bool,
        serial: u32,
        base: &[f32; COUNT],
        track: &TrackMod,
        rate: f32,
    ) {
        self.locks = VoiceLocks::new(t.locks);
        self.id = t.id;
        self.age = serial;
        self.vel = t.vel;
        self.accent = t.accent;
        self.target = t.pitch as f32;
        self.slide = 0.0;
        self.slide_left = if t.slide == 0 { 0.0 } else { t.len_samples.max(1.0) };
        self.slide_step = t.slide as f32 / t.len_samples.max(1.0);
        if tied {
            self.amp.resume();
            self.filt.resume();
            self.matrix.resume();
        } else {
            if let Some(f) = from {
                self.pitch = f;
            } else {
                self.pitch = self.target;
            }
            if !self.on {
                for (i, o) in self.osc.iter_mut().flatten().enumerate() {
                    // Unison copies need scattered phases; a lone pair starts clean.
                    o.phase = if i < 2 { 0.0 } else { (self.noise.next() + 1.0) * 0.499 };
                }
                self.sub.phase = 0.0;
                self.flt.iter_mut().for_each(MultiFilter::reset);
                self.gain = (0.0, 0.0);
            }
            self.amp.trigger();
            self.filt.trigger();
            self.matrix.start();
            if self.locks.get(LFO_RETRIG, base[LFO_RETRIG]) >= 0.5 {
                self.lfo.retrigger();
            }
        }
        self.route(base, track, rate);
        self.glide_k = glide_coef(self.matrix.values(base, self.locks).get(GLIDE), rate);
        self.on = true;
        self.held = true;
        self.ctl = 0;
    }

    fn route(&mut self, base: &[f32; COUNT], track: &TrackMod, rate: f32) {
        let note = NoteState {
            vel: self.vel,
            accent: self.accent,
            pitch: self.target,
            amp: self.amp.level(),
            filter: self.fenv,
            lfo: self.lfo_now,
        };
        self.matrix.update(base, &self.locks, &note, track, CONTROL as f32, rate);
    }

    /// Recompute everything that depends on parameters, envelopes and LFO.
    fn control(&mut self, base: &[f32; COUNT], global: f32, lfo_step: f32, rate: f32) {
        let v = self.matrix.values(base, self.locks);
        let p = |i: usize| v.get(i);
        self.amp.set(p(A_ATTACK), p(A_DECAY), p(A_SUSTAIN), p(A_RELEASE), rate);
        self.filt.set(p(F_ATTACK), p(F_DECAY), p(F_SUSTAIN), p(F_RELEASE), rate);
        let own = self.lfo.next(p(LFO_WAVE) as u8, lfo_step * CONTROL as f32);
        self.lfo_now = if p(LFO_RETRIG) >= 0.5 { own } else { global };
        let lfo = self.lfo_now * p(LFO_DEPTH);
        let dest = p(LFO_DEST) as u8;
        self.pitch += (self.target - self.pitch) * self.glide_k;
        if self.slide_left > 0.0 {
            let n = (CONTROL as f32).min(self.slide_left);
            self.slide += self.slide_step * n;
            self.slide_left -= n;
        }
        let vib = if dest == 1 { lfo * p(LFO_DEPTH) * 12.0 } else { 0.0 };
        let pitch = self.pitch + self.slide + self.bend + p(TUNE) + vib;
        self.uni = (p(UNISON) as usize).clamp(1, MAX_UNISON);
        let (spread, width) = (p(SPREAD), p(WIDTH));
        self.stereo = width > 0.001;
        let semi = p(OSC2_SEMI) + p(OSC2_FINE) * 0.01;
        for u in 0..self.uni {
            let x = if self.uni == 1 { 0.0 } else { 2.0 * u as f32 / (self.uni - 1) as f32 - 1.0 };
            let det = x * spread * 0.4;
            self.dt[u] = [pitch_hz(pitch + det) / rate, pitch_hz(pitch + det + semi) / rate];
            let side = |s: f32| pan_gains((s * width).clamp(-1.0, 1.0));
            self.pan[u] = if self.uni == 1 { [side(-0.5), side(0.5)] } else { [side(x), side(-x)] };
        }
        self.dt_sub = pitch_hz(pitch - 12.0) / rate;
        self.waves = [Wave::from_param(p(OSC1_WAVE)), Wave::from_param(p(OSC2_WAVE))];
        let pwm = p(PWM) * 0.4 * global + if dest == 3 { lfo * 0.45 } else { 0.0 };
        self.pw = (p(PULSE_WIDTH) + pwm).clamp(0.03, 0.97);
        let mix = p(OSC_MIX);
        let norm = 0.5 / (self.uni as f32).sqrt();
        self.lev = [(1.0 - mix) * norm, mix * norm, p(SUB) * 0.6, p(NOISE) * 0.35];
        let acc = if self.accent { p(ACCENT) } else { 0.0 };
        let va = p(VELOCITY);
        let oct = self.fenv * p(FILTER_ENV) * (7.0 * velocity_gain(self.vel, va * 0.7) + 2.0 * acc)
            + p(KEY_TRACK) * (pitch - 60.0) / 12.0
            + if dest == 0 { lfo * 4.0 } else { 0.0 }
            + acc * 0.7;
        let res = (p(RESONANCE) + acc * 0.18).min(1.0);
        self.coef = MultiCoef::new(p(FILTER_TYPE) as u8, p(CUTOFF) * 2f32.powf(oct), res, p(FILTER_DRIVE), rate);
        let trem = if dest == 2 { 1.0 - (0.5 - 0.5 * lfo) * p(LFO_DEPTH) } else { 1.0 };
        let g = db(p(LEVEL)) * velocity_gain(self.vel, va) * (1.0 + 0.5 * acc) * trem * 1.6;
        let (a, b) = if dest == 4 { pan_gains(lfo) } else { (1.0, 1.0) };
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
        (global, lfo_step): (f32, f32),
        track: &TrackMod,
        rate: f32,
    ) {
        for i in from..to {
            if self.ctl == 0 {
                self.route(base, track, rate);
                self.control(base, global, lfo_step, rate);
                self.ctl = CONTROL;
            }
            self.ctl -= 1;
            let (mut a, mut b) = (0.0, 0.0);
            for u in 0..self.uni {
                for o in 0..2 {
                    if self.lev[o] > 0.0 {
                        let y = self.osc[u][o].next(self.waves[o], self.dt[u][o], self.pw) * self.lev[o];
                        a += y * self.pan[u][o].0;
                        b += y * self.pan[u][o].1;
                    }
                }
            }
            let mut c = 0.0;
            if self.lev[2] > 0.0 {
                c += self.sub.next(Wave::Sine, self.dt_sub, 0.5) * self.lev[2];
            }
            if self.lev[3] > 0.0 {
                c += self.noise.next() * self.lev[3];
            }
            self.fenv = self.filt.next();
            let e = self.amp.next();
            self.gain.0 += (self.gain_to.0 - self.gain.0) * 0.05;
            self.gain.1 += (self.gain_to.1 - self.gain.1) * 0.05;
            let x = self.flt[0].tick(a + c, &self.coef);
            let y = if self.stereo { self.flt[1].tick(b + c, &self.coef) } else { x };
            self.last = (x * e * self.gain.0, y * e * self.gain.1);
            l[i] += self.last.0;
            r[i] += self.last.1;
            if !self.held {
                self.since_off += 1;
            }
            if !self.amp.active() {
                self.reset();
                break;
            }
        }
        self.flt.iter_mut().for_each(MultiFilter::settle);
    }
}
