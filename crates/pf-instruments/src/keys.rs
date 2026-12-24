//! What the FM, wavetable and granular synths share: voice allocation, legato,
//! glide, envelopes, the filter and levels. A [`Source`] supplies the sound.
use crate::matrix::{NoteMod, NoteState, TrackMod, Values};
use crate::{Tail, Trigger, VoiceLocks, velocity_gain};
use pf_dsp::*;
use pf_model::voice::*;
use pf_model::{Instrument, InstrumentKind};

/// Samples between updates of pitch, filter and everything modulated.
pub(crate) const CONTROL: u8 = 8;
const MAX_HELD: usize = 16;

/// The sound generator inside one voice.
pub trait Source: Clone {
    const KIND: InstrumentKind;
    /// Size of the voice pool.
    const VOICES: usize;
    /// Audio data common to all voices.
    type Data;
    fn new(seed: u32) -> Self;
    /// Begin a note. `fresh` means the voice was silent.
    fn start(&mut self, p: &Values, d: &Self::Data, fresh: bool);
    fn release(&mut self) {}
    /// Take in parameters; the next [`CONTROL`] samples are played with them.
    fn control(&mut self, p: &Values, pitch: f32, vel: u8, d: &Self::Data, rate: f32);
    fn next(&mut self, d: &Self::Data) -> [f32; 2];
    /// True once a held note can make no more sound.
    fn done(&self) -> bool {
        false
    }
}

#[derive(Clone)]
struct KeyVoice<S> {
    src: S,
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
    fenv: f32,
    flt: [MultiFilter; 2],
    coef: MultiCoef,
    /// The filter has been needed since the note began.
    filtering: bool,
    locks: VoiceLocks,
    matrix: NoteMod,
    since_off: u32,
    ctl: u8,
    gain: f32,
    gain_to: f32,
    last: (f32, f32),
}

pub struct Keys<S: Source> {
    data: S::Data,
    params: Vec<Smooth>,
    cur: Vec<f32>,
    voices: Vec<KeyVoice<S>>,
    held: [(u32, u8); MAX_HELD],
    n_held: usize,
    last_pitch: Option<f32>,
    serial: u32,
    matrix: TrackMod,
    pub(crate) tail: Tail,
    pub(crate) bend: Smooth,
    rate: f32,
}

impl<S: Source> Keys<S> {
    pub(crate) fn with_data(i: &Instrument, data: S::Data, rate: f32) -> Self {
        let params: Vec<_> = i.params.iter().map(|v| Smooth::new(*v)).collect();
        Self {
            data,
            cur: params.iter().map(|p| p.value).collect(),
            params,
            voices: (0..S::VOICES).map(|k| KeyVoice::new(k as u32, rate)).collect(),
            held: [(0, 0); MAX_HELD],
            n_held: 0,
            last_pitch: None,
            serial: 0,
            matrix: TrackMod::new(S::KIND),
            tail: Tail::default(),
            bend: Smooth::new(0.0),
            rate,
        }
    }
    pub fn set_param(&mut self, id: u16, v: f32) {
        if let (Some(p), Some(s)) = (self.params.get_mut(id as usize), S::KIND.specs().get(id as usize)) {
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
    fn mono(&self) -> bool {
        self.cur[VOICES] < 0.5
    }

    pub fn note_on(&mut self, t: &Trigger) {
        self.serial = self.serial.wrapping_add(1);
        let mono = self.mono();
        let slot = if mono { 0 } else { self.choose() };
        // Kept in both modes, so switching while keys are down leaves none behind.
        if self.n_held == MAX_HELD {
            self.held.copy_within(1.., 0);
            self.n_held -= 1;
        }
        self.held[self.n_held] = (t.id, t.pitch);
        self.n_held += 1;
        if mono {
            for v in self.voices[1..].iter_mut().filter(|v| v.held) {
                v.release();
            }
        }
        let v = &mut self.voices[slot];
        // A tie: the previous note is still held, or ended on this very sample.
        let tied = mono && t.glide && v.on && (v.held || v.since_off == 0);
        if v.on && !tied {
            self.tail.add(v.last.0, v.last.1);
            v.reset();
        }
        let from = if t.glide { self.last_pitch } else { None };
        v.bend = self.bend.value;
        v.start(t, from, tied, self.serial, &self.cur, &self.data, &self.matrix, self.rate);
        self.last_pitch = Some(t.pitch as f32);
    }

    /// Idle first, then the quietest releasing voice, then the oldest.
    fn choose(&self) -> usize {
        let key = |v: &KeyVoice<S>| match (v.on, v.held) {
            (false, _) => (0, 0),
            (true, false) => (1, (v.amp.level() * 1e6) as u32),
            (true, true) => (2, u32::MAX - self.serial.wrapping_sub(v.age)),
        };
        (0..self.voices.len()).min_by_key(|i| key(&self.voices[*i])).unwrap_or(0)
    }

    pub fn note_off(&mut self, id: u32) {
        if let Some(i) = self.held[..self.n_held].iter().position(|h| h.0 == id) {
            self.held.copy_within(i + 1..self.n_held, i);
            self.n_held -= 1;
        }
        let mono = self.mono();
        let Some(v) = self.voices.iter_mut().find(|v| v.on && v.held && v.id == id) else { return };
        // Fall back to the most recent key still down.
        if let Some(&(id, pitch)) = self.held[..self.n_held].last().filter(|_| mono) {
            v.id = id;
            v.target = pitch as f32;
            v.glide_k = glide_coef(self.cur[GLIDE], self.rate);
            self.last_pitch = Some(pitch as f32);
        } else {
            v.release();
        }
    }
    pub fn release_all(&mut self) {
        self.n_held = 0;
        self.voices.iter_mut().filter(|v| v.held).for_each(KeyVoice::release);
    }
    pub fn kill(&mut self) {
        self.n_held = 0;
        for v in self.voices.iter_mut().filter(|v| v.on) {
            self.tail.add(v.last.0, v.last.1);
            v.reset();
        }
    }
    pub fn render(&mut self, l: &mut Block, r: &mut Block, from: usize, to: usize, c: &Ctx) {
        if from == 0 {
            self.matrix.tick(&self.cur, c);
        }
        for v in self.voices.iter_mut().filter(|v| v.on) {
            v.bend = self.bend.value;
            v.render(&mut l[from..to], &mut r[from..to], &self.cur, &self.data, &self.matrix, self.rate);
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

impl<S: Source> KeyVoice<S> {
    fn new(seed: u32, rate: f32) -> Self {
        Self {
            src: S::new(seed),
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
            fenv: 0.0,
            flt: Default::default(),
            coef: MultiCoef::new(1, 18_000.0, 0.0, 0.0, rate),
            filtering: false,
            locks: VoiceLocks::default(),
            matrix: NoteMod::new(seed),
            since_off: 0,
            ctl: 0,
            gain: 0.0,
            gain_to: 0.0,
            last: (0.0, 0.0),
        }
    }
    fn reset(&mut self) {
        self.on = false;
        self.held = false;
        self.amp.reset();
        self.filt.reset();
        self.matrix.reset();
        self.fenv = 0.0;
        self.flt = Default::default();
        self.last = (0.0, 0.0);
    }
    fn release(&mut self) {
        self.held = false;
        self.since_off = 0;
        self.amp.release();
        self.filt.release();
        self.matrix.release();
        self.src.release();
    }

    #[allow(clippy::too_many_arguments)]
    fn start(
        &mut self,
        t: &Trigger,
        from: Option<f32>,
        tied: bool,
        serial: u32,
        base: &[f32],
        d: &S::Data,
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
            self.pitch = from.unwrap_or(self.target);
            self.amp.trigger();
            self.filt.trigger();
            self.matrix.start();
            self.filtering = false;
        }
        self.route(base, track, rate);
        let p = self.matrix.values(base, self.locks);
        self.glide_k = glide_coef(p.get(GLIDE), rate);
        if !tied {
            self.src.start(&p, d, true);
        }
        self.on = true;
        self.held = true;
        self.ctl = 0;
        if !tied {
            self.control(base, d, rate);
            self.gain = self.gain_to;
            self.ctl = CONTROL;
        }
    }

    fn route(&mut self, base: &[f32], track: &TrackMod, rate: f32) {
        let note = NoteState {
            vel: self.vel,
            accent: self.accent,
            pitch: self.target,
            amp: self.amp.level(),
            filter: self.fenv,
            lfo: 0.0,
        };
        self.matrix.update(base, &self.locks, &note, track, CONTROL as f32, rate);
    }

    fn control(&mut self, base: &[f32], d: &S::Data, rate: f32) {
        let v = self.matrix.values(base, self.locks);
        let p = |i: usize| v.get(i);
        self.amp.set(p(A_ATTACK), p(A_DECAY), p(A_SUSTAIN), p(A_RELEASE), rate);
        self.filt.set(p(F_ATTACK), p(F_DECAY), p(F_SUSTAIN), p(F_RELEASE), rate);
        self.pitch += (self.target - self.pitch) * self.glide_k;
        if self.slide_left > 0.0 {
            let n = (CONTROL as f32).min(self.slide_left);
            self.slide += self.slide_step * n;
            self.slide_left -= n;
        }
        let pitch = self.pitch + self.slide + self.bend + p(TUNE);
        self.src.control(&v, pitch, self.vel, d, rate);
        let acc = if self.accent { p(ACCENT) } else { 0.0 };
        let va = p(VELOCITY);
        let oct = self.fenv * p(FILTER_ENV) * (7.0 * velocity_gain(self.vel, va * 0.7) + 2.0 * acc)
            + p(KEY_TRACK) * (pitch - 60.0) / 12.0;
        let (mode, cutoff, res, drive) = (p(FILTER_TYPE) as u8, p(CUTOFF), p(RESONANCE), p(FILTER_DRIVE));
        // A fully open low-pass is left out, but never dropped in mid-note.
        let open = mode <= 1 && cutoff >= 17_900.0 && res < 0.01 && drive < 0.01;
        self.filtering |= !(open && p(FILTER_ENV) >= 0.0 && p(KEY_TRACK) < 0.01);
        if self.filtering {
            let hz = cutoff * 2f32.powf(oct + acc * 0.7);
            self.coef = MultiCoef::new(mode, hz, (res + acc * 0.18).min(1.0), drive, rate);
        }
        self.gain_to = db(p(LEVEL)) * velocity_gain(self.vel, va) * (1.0 + 0.5 * acc) * 0.7;
    }

    fn render(&mut self, l: &mut [f32], r: &mut [f32], base: &[f32], d: &S::Data, track: &TrackMod, rate: f32) {
        for (l, r) in l.iter_mut().zip(r) {
            if self.ctl == 0 {
                self.route(base, track, rate);
                self.control(base, d, rate);
                self.ctl = CONTROL;
            }
            self.ctl -= 1;
            let mut x = self.src.next(d);
            self.fenv = self.filt.next();
            let e = self.amp.next();
            self.gain += (self.gain_to - self.gain) * 0.05;
            if self.filtering {
                x = [self.flt[0].tick(x[0], &self.coef), self.flt[1].tick(x[1], &self.coef)];
            }
            self.last = (x[0] * e * self.gain, x[1] * e * self.gain);
            *l += self.last.0;
            *r += self.last.1;
            if !self.held {
                self.since_off += 1;
            }
            if !self.amp.active() || self.src.done() {
                self.reset();
                break;
            }
        }
        self.flt.iter_mut().for_each(MultiFilter::settle);
    }
}
