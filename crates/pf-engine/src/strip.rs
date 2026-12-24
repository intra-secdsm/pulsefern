use pf_dsp::*;
use pf_instruments::{AssetLookup, Trigger, Voice};
use pf_model::*;
use pf_sequencer::{Event, EventKind, PlayPattern};

const MAX_HELD_LOCKS: usize = 64;

/// What each track played in the previous block, for sidechains. Reading one
/// block (32 frames) late makes the result independent of the track order.
pub type Keys = [Block; MAX_TRACKS];

/// Position of the track an effect listens to.
pub fn key_index(p: &Project, e: &Effect) -> Option<u16> {
    e.key.and_then(|k| p.tracks.iter().position(|t| t.id == k)).map(|i| i as u16)
}

/// Meter ballistics: instant attack, about 20 dB per second fall.
#[derive(Clone, Copy, Debug, Default)]
pub struct Peak {
    pub l: f32,
    pub r: f32,
}

impl Peak {
    fn feed(&mut self, l: &Block, r: &Block, rate: f32) {
        let k = (-2.3 * QUANTUM as f32 / rate).exp();
        let top = |b: &Block| b.iter().fold(0.0f32, |a, x| a.max(x.abs()));
        self.l = top(l).max(self.l * k);
        self.r = top(r).max(self.r * k);
    }
}

/// Inserts, EQ, fader and pan; shared by tracks, returns and the master.
pub struct Channel {
    pub fx: Vec<FxUnit>,
    strip: [Smooth; strip::COUNT],
    gate: Smooth,
    eq: Eq3,
    pub peak: Peak,
    rate: f32,
    /// The master runs its fader before its effects so a final limiter stays last.
    fader_first: bool,
}

impl Channel {
    pub fn new(strip: &[f32], fx: &[Effect], rate: f32, fader_first: bool) -> Self {
        Self {
            fx: fx.iter().map(|e| FxUnit::new(e.kind, &e.params, e.bypass, rate)).collect(),
            strip: std::array::from_fn(|i| Smooth::new(strip[i])),
            gate: Smooth::new(1.0),
            eq: Eq3::default(),
            peak: Peak::default(),
            rate,
            fader_first,
        }
    }
    /// Point the sidechains of `fx` at their tracks.
    pub fn set_keys(&mut self, p: &Project, fx: &[Effect]) {
        for (u, e) in self.fx.iter_mut().zip(fx) {
            u.key = key_index(p, e);
        }
    }
    pub fn set_gate(&mut self, open: bool) {
        self.gate.target = if open { 1.0 } else { 0.0 };
    }
    /// The same without a fade, for a channel that has not sounded yet.
    pub fn snap_gate(&mut self, open: bool) {
        self.gate.snap(if open { 1.0 } else { 0.0 });
    }
    pub fn set(&mut self, t: Target, v: f32) {
        match t {
            Target::Strip(i) => {
                if let Some(s) = self.strip.get_mut(i as usize) {
                    s.target = v;
                }
            }
            Target::Fx { slot, param } => {
                if let Some(f) = self.fx.get_mut(slot as usize) {
                    f.set_param(param as usize, v);
                }
            }
            Target::Inst(_) => {}
        }
    }
    fn effects(&mut self, l: &mut Block, r: &mut Block, keys: &Keys, c: &Ctx) {
        for f in &mut self.fx {
            let key = f.key.and_then(|k| keys.get(k as usize));
            f.process_keyed(l, r, key, c);
        }
    }
    fn fader(&mut self, l: &mut Block, r: &mut Block) {
        let s = &mut self.strip;
        let eq = [strip::EQ_LOW, strip::EQ_MID, strip::EQ_HIGH].map(|i| s[i].step());
        let mid = s[strip::EQ_MID_FREQ].step();
        if eq.iter().any(|g| g.abs() >= 0.01) {
            let bands = [
                EqCoef::new(Band::LowShelf, 120.0, eq[0], self.rate),
                EqCoef::new(Band::Bell, mid, eq[1], self.rate),
                EqCoef::new(Band::HighShelf, 6_000.0, eq[2], self.rate),
            ];
            self.eq.process(l, r, &bands);
        }
        // Ramp the final gains between block ends, so fader moves are stepless.
        let gains = |v: f32, p: f32, g: f32| {
            let (a, b) = pan_gains(p);
            (db(v) * a * g, db(v) * b * g)
        };
        let from = gains(s[strip::VOLUME].value, s[strip::PAN].value, self.gate.value);
        let to = gains(s[strip::VOLUME].step(), s[strip::PAN].step(), self.gate.step());
        for i in 0..QUANTUM {
            let t = (i + 1) as f32 * (1.0 / QUANTUM as f32);
            l[i] *= from.0 + (to.0 - from.0) * t;
            r[i] *= from.1 + (to.1 - from.1) * t;
        }
    }
    /// Clear every filter, echo and reverb tail.
    pub fn silence(&mut self) {
        self.eq = Eq3::default();
        self.fx.iter_mut().for_each(FxUnit::rescue);
    }
    /// Returns false if the channel produced a non-finite value and was reset.
    /// `key` receives the signal before the fader, which is what sidechains hear:
    /// a track can be muted and still duck others.
    pub fn process(&mut self, l: &mut Block, r: &mut Block, keys: &Keys, key: Option<&mut Block>, c: &Ctx) -> bool {
        if self.fader_first {
            self.fader(l, r);
            self.effects(l, r, keys, c);
        } else {
            self.effects(l, r, keys, c);
            if let Some(k) = key {
                for (k, (l, r)) in k.iter_mut().zip(l.iter().zip(r.iter())) {
                    let x = (l + r) * 0.5;
                    *k = if x.is_finite() { x } else { 0.0 };
                }
            }
            self.fader(l, r);
        }
        let sum: f32 = l.iter().chain(r.iter()).map(|x| x.abs()).sum();
        let ok = sum.is_finite();
        if !ok {
            l.fill(0.0);
            r.fill(0.0);
            self.silence();
        }
        self.peak.feed(l, r, self.rate);
        ok
    }
    /// Post-fader send level ramps for this block.
    pub fn sends(&mut self) -> [(f32, f32); NUM_RETURNS] {
        [self.strip[strip::SEND_A].ramp(), self.strip[strip::SEND_B].ramp()]
    }
}

/// Unmodulated parameter values, to fall back on when a lock or lane ends.
struct Base {
    inst: Vec<f32>,
    strip: [f32; strip::COUNT],
    fx: [[f32; MAX_FX_PARAMS]; MAX_INSERTS],
}

pub struct TrackRt {
    pub id: TrackId,
    pub voice: Voice,
    pub ch: Channel,
    /// Whether mute and solo let notes out to the track's MIDI output.
    pub sends: bool,
    base: Base,
    /// Channel and effect locks held by sounding notes, newest last.
    held: Vec<(Target, f32, u32)>,
    /// Values currently imposed by automation.
    auto: Vec<(Target, f32)>,
}

impl TrackRt {
    /// Allocates; call off the audio thread.
    pub fn new(t: &Track, assets: AssetLookup, rate: f32) -> Self {
        let n = if t.instrument.is_drum() { MAX_LANES * DRUM_STRIDE as usize } else { t.instrument.params.len() };
        let mut fx = [[0.0; MAX_FX_PARAMS]; MAX_INSERTS];
        for (d, e) in fx.iter_mut().zip(&t.effects) {
            for (d, v) in d.iter_mut().zip(&e.params) {
                *d = *v;
            }
        }
        Self {
            id: t.id,
            voice: Voice::new(&t.instrument, assets, rate),
            ch: Channel::new(&t.strip, &t.effects, rate, false),
            sends: true,
            base: Base {
                inst: (0..n).map(|i| t.instrument.param(i as u16).unwrap_or(0.0)).collect(),
                strip: std::array::from_fn(|i| t.strip[i]),
                fx,
            },
            held: Vec::with_capacity(MAX_HELD_LOCKS),
            auto: Vec::with_capacity(MAX_AUTO_LANES),
        }
    }

    fn base_value(&self, t: Target) -> Option<f32> {
        match t {
            Target::Inst(i) => self.base.inst.get(i as usize).copied(),
            Target::Strip(i) => self.base.strip.get(i as usize).copied(),
            Target::Fx { slot, param } => self.base.fx.get(slot as usize)?.get(param as usize).copied(),
        }
    }
    /// Precedence: step lock, then automation, then the stored value.
    fn refresh(&mut self, t: Target) {
        let lock = self.held.iter().rev().find(|h| h.0 == t).map(|h| h.1);
        let auto = self.auto.iter().find(|a| a.0 == t).map(|a| a.1);
        let Some(v) = lock.or(auto).or_else(|| self.base_value(t)) else { return };
        match t {
            Target::Inst(i) => self.voice.set_param(i, v),
            _ => self.ch.set(t, v),
        }
    }
    pub fn set_base(&mut self, t: Target, v: f32) {
        let slot = match t {
            Target::Inst(i) => self.base.inst.get_mut(i as usize),
            Target::Strip(i) => self.base.strip.get_mut(i as usize),
            Target::Fx { slot, param } => self.base.fx.get_mut(slot as usize).and_then(|f| f.get_mut(param as usize)),
        };
        if let Some(s) = slot {
            *s = v;
            self.refresh(t);
        }
    }

    /// Apply the automation of the playing pattern, dropping lanes that ended.
    pub fn automate(&mut self, now: Option<(&PlayPattern, u32)>) {
        let lanes = now.map_or(&[][..], |p| &p.0.automation);
        let mut i = 0;
        while i < self.auto.len() {
            let t = self.auto[i].0;
            if lanes.iter().any(|l| l.target == t) {
                i += 1;
            } else {
                self.auto.swap_remove(i);
                self.refresh(t);
            }
        }
        let Some((_, tick)) = now else { return };
        for l in lanes {
            let Some(v) = l.value_at(tick) else { continue };
            match self.auto.iter().position(|a| a.0 == l.target) {
                Some(i) if self.auto[i].1 == v => continue,
                Some(i) => self.auto[i].1 = v,
                None if self.auto.len() < self.auto.capacity() => self.auto.push((l.target, v)),
                None => continue,
            }
            self.refresh(l.target);
        }
    }

    pub fn trigger(&mut self, t: &Trigger) {
        for l in t.locks {
            if !matches!(l.target, Target::Inst(_)) && self.held.len() < self.held.capacity() {
                self.held.push((l.target, l.value, t.id));
                self.refresh(l.target);
            }
        }
        self.voice.note_on(t);
    }
    pub fn release(&mut self, id: u32) {
        self.voice.note_off(id);
        self.unlock(|h| h.2 == id);
    }
    fn unlock(&mut self, gone: impl Fn(&(Target, f32, u32)) -> bool) {
        while let Some(i) = self.held.iter().position(&gone) {
            let t = self.held.remove(i).0;
            self.refresh(t);
        }
    }
    pub fn release_all(&mut self) {
        self.voice.release_all();
        self.unlock(|_| true);
    }
    pub fn silence(&mut self) {
        self.voice.silence();
        self.unlock(|_| true);
        self.ch.silence();
    }

    pub fn bend(&mut self, semitones: f32) {
        self.voice.bend(semitones);
    }

    /// Render one block, splitting it at each of this track's events.
    #[allow(clippy::too_many_arguments)]
    pub fn render(
        &mut self,
        l: &mut Block,
        r: &mut Block,
        index: u16,
        events: &[Event],
        keys: &Keys,
        key: Option<&mut Block>,
        c: &Ctx,
    ) -> bool {
        l.fill(0.0);
        r.fill(0.0);
        self.voice.begin();
        let mut at = 0;
        for e in events.iter().filter(|e| e.track == index && matches!(e.kind, EventKind::On(_) | EventKind::Off)) {
            let to = (e.offset as usize).min(QUANTUM);
            if to > at {
                self.voice.render(l, r, at, to, c);
                at = to;
            }
            match &e.kind {
                EventKind::Off => self.release(e.id),
                EventKind::On(h) => self.trigger(&Trigger {
                    id: e.id,
                    pitch: h.pitch,
                    vel: h.vel,
                    accent: h.accent,
                    glide: h.glide,
                    slide: h.slide,
                    len_samples: h.len as f32 * c.tick_len,
                    locks: h.locks(),
                }),
                EventKind::Click(_) | EventKind::Pulse(_) => {}
            }
        }
        if at < QUANTUM {
            self.voice.render(l, r, at, QUANTUM, c);
        }
        let ok = self.ch.process(l, r, keys, key, c);
        if !ok {
            self.voice.kill();
        }
        ok
    }
}
