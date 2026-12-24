//! The modulation matrix. Routes resolve to replacement values for the
//! parameters they reach, separately for every sounding note.
use crate::VoiceLocks;
use pf_dsp::{Adsr, Ctx, Lfo, Noise, QUANTUM};
use pf_model::modulation::{self as m, source};
use pf_model::{DIVISIONS, InstrumentKind};

/// LFO cycles per sample, from either the free rate or a musical division.
pub(crate) fn lfo_cycles(synced: bool, division: f32, hz: f32, c: &Ctx) -> f32 {
    if synced {
        let t = DIVISIONS[(division as usize).min(DIVISIONS.len() - 1)].1;
        1.0 / (t as f32 * c.tick_len)
    } else {
        hz / c.rate
    }
}

/// Results of the routes: parameter number and the value it takes.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Routed {
    n: u8,
    v: [(u16, f32); m::SLOTS],
}

/// A note's view of its parameters: route, then lock, then the track's value.
#[derive(Clone, Copy)]
pub struct Values<'a> {
    base: &'a [f32],
    locks: VoiceLocks,
    routed: Routed,
}

impl Values<'_> {
    #[inline]
    pub fn get(&self, i: usize) -> f32 {
        match self.routed.v[..self.routed.n as usize].iter().find(|r| r.0 as usize == i) {
            Some(r) => r.1,
            None => self.locks.get(i, self.base[i]),
        }
    }
}

/// The part of the matrix all notes of a track have in common.
#[derive(Clone, Copy, Debug)]
pub(crate) struct TrackMod {
    kind: InstrumentKind,
    at: usize,
    lfo: Lfo,
    now: f32,
    cycles: f32,
}

impl TrackMod {
    /// `kind` must have a modulation block.
    pub fn new(kind: InstrumentKind) -> Self {
        Self { kind, at: kind.mod_base().unwrap_or(0), lfo: Lfo::new(77), now: 0.0, cycles: 0.0 }
    }
    /// Advance by one block.
    pub fn tick(&mut self, p: &[f32], c: &Ctx) {
        let p = &p[self.at..];
        self.cycles = lfo_cycles(p[m::LFO_SYNC] >= 0.5, p[m::LFO_DIV], p[m::LFO_RATE], c);
        self.now = self.lfo.next(p[m::LFO_WAVE] as u8, self.cycles * QUANTUM as f32);
    }
}

/// What a note tells the matrix about itself, as of the previous control step.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct NoteState {
    pub vel: u8,
    pub accent: bool,
    pub pitch: f32,
    pub amp: f32,
    pub filter: f32,
    pub lfo: f32,
}

/// The matrix's own modulators for one note.
#[derive(Clone, Copy, Debug)]
pub(crate) struct NoteMod {
    lfo: Lfo,
    env: Adsr,
    noise: Noise,
    random: f32,
    routed: Routed,
}

impl NoteMod {
    pub fn new(seed: u32) -> Self {
        Self {
            lfo: Lfo::new(seed + 211),
            env: Adsr::default(),
            noise: Noise::new(seed + 307),
            random: 0.0,
            routed: Routed::default(),
        }
    }
    pub fn start(&mut self) {
        self.random = self.noise.next();
        self.lfo.retrigger();
        self.env.trigger();
    }
    pub fn release(&mut self) {
        self.env.release();
    }
    pub fn resume(&mut self) {
        self.env.resume();
    }
    pub fn reset(&mut self) {
        self.env.reset();
    }
    pub fn values<'a>(&self, base: &'a [f32], locks: VoiceLocks) -> Values<'a> {
        Values { base, locks, routed: self.routed }
    }

    /// Advance by `step` samples and work out every route. Sources were all
    /// taken one step earlier and results are held to the parameter's range,
    /// so a route that affects its own source stays bounded.
    pub fn update(&mut self, base: &[f32], locks: &VoiceLocks, note: &NoteState, t: &TrackMod, step: f32, rate: f32) {
        self.routed.n = 0;
        let p = |i: usize| locks.get(t.at + i, base[t.at + i]);
        let route = |s: usize, i: usize| m::ROUTES + s * m::STRIDE + i;
        if (0..m::SLOTS).all(|s| p(route(s, m::SOURCE)) == 0.0) {
            return;
        }
        self.env.set(p(m::ENV_ATTACK), p(m::ENV_DECAY), p(m::ENV_SUSTAIN), p(m::ENV_RELEASE), rate / step);
        let env = self.env.next();
        let own = self.lfo.next(p(m::LFO_WAVE) as u8, t.cycles * step);
        let lfo = if p(m::LFO_SCOPE) >= 0.5 { own } else { t.now };
        let specs = t.kind.specs();
        // Sums are kept on the 0..1 scale of the control.
        let mut sum = [(0usize, 0.0f32); m::SLOTS];
        let mut n = 0;
        for s in 0..m::SLOTS {
            let (src, amount) = (p(route(s, m::SOURCE)) as usize, p(route(s, m::AMOUNT)));
            let target = p(route(s, m::TARGET)) as usize;
            if src == source::OFF || amount == 0.0 || !t.kind.can_modulate(target) {
                continue;
            }
            // Value, and whether it naturally swings both ways.
            let (v, swings) = match src {
                source::LFO => (lfo, true),
                source::ENV => (env, false),
                source::VELOCITY => (note.vel as f32 / 127.0, false),
                source::KEY => (((note.pitch - 60.0) / 60.0).clamp(-1.0, 1.0), true),
                source::RANDOM => (self.random, true),
                source::ACCENT => (f32::from(note.accent), false),
                source::AMP_ENV => (note.amp, false),
                source::FILTER_ENV => (note.filter, false),
                source::SYNTH_LFO => (note.lfo, true),
                _ => (p(m::MACRO1 + (src - source::MACRO1).min(3)), false),
            };
            let v = match (swings, p(route(s, m::RANGE)) >= 0.5) {
                (true, false) => (v + 1.0) * 0.5,
                (false, true) => v * 2.0 - 1.0,
                _ => v,
            };
            match sum[..n].iter_mut().find(|x| x.0 == target) {
                Some(x) => x.1 += v * amount,
                None => {
                    sum[n] = (target, v * amount);
                    n += 1;
                }
            }
        }
        for (i, d) in &sum[..n] {
            let v = specs[*i].from_norm(specs[*i].to_norm(locks.get(*i, base[*i])) + d);
            self.routed.v[self.routed.n as usize] = (*i as u16, v);
            self.routed.n += 1;
        }
    }
}
