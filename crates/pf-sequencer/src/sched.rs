use crate::{Hit, PlaySong};
use pf_model::*;

/// Most events delivered in one call to [`Sequencer::advance`].
pub const MAX_EVENTS: usize = 1024;
/// Most notes the scheduler tracks at once.
pub const MAX_ACTIVE: usize = 512;
/// Ticks from one MIDI clock pulse to the next.
pub const PULSE: u64 = PPQ as u64 / 24;
/// Largest distance between a note's nominal and actual tick: full swing on
/// eighths plus full microtiming, rounded up.
const REACH: u64 = 480;

#[derive(Clone, Copy, Debug)]
pub enum EventKind {
    Off,
    /// Metronome; `true` on the first beat of a bar.
    Click(bool),
    /// MIDI clock, 24 to a quarter note, at this song tick.
    Pulse(u64),
    On(Hit),
}

#[derive(Clone, Copy, Debug)]
pub struct Event {
    /// Frame offset from the start of the processed block.
    pub offset: u32,
    pub track: u16,
    /// Pairs an `On` with its `Off`.
    pub id: u32,
    pub kind: EventKind,
}

impl Event {
    fn order(&self) -> (u32, u8) {
        // Releases always precede triggers that land on the same sample.
        let k = match self.kind {
            EventKind::Off => 0,
            EventKind::Click(_) | EventKind::Pulse(_) => 1,
            EventKind::On(_) => 2,
        };
        (self.offset, k)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Mode {
    /// Loop the current scene; each pattern repeats at its own length.
    #[default]
    Scene,
    Song,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Quant {
    Now,
    Beat,
    Bar,
    PatternEnd,
}

#[derive(Clone, Copy, Debug)]
struct Active {
    track: u16,
    id: u32,
    /// Release time on the monotonic tick line, which never jumps back.
    off: u64,
}

/// Sample-accurate transport and event generator.
pub struct Sequencer {
    rate: u32,
    now: u64,
    playing: bool,
    pub mode: Mode,
    scene: usize,
    pending: Option<(usize, u64)>,
    /// Song tick at which the current scene started (scene mode).
    origin: u64,
    pub loop_range: Option<(u64, u64)>,
    pub metronome: bool,
    /// Report MIDI clock pulses.
    pub pulses: bool,
    /// Tempo dictated from outside, in place of the project's.
    external: Option<Tempo>,
    pos: u64,
    /// Where Stop returns to.
    start: u64,
    /// `monotonic tick = pos + mono_delta`, wrapping.
    mono_delta: u64,
    anchor_tick: u64,
    anchor_q: u128,
    tempo: Tempo,
    /// Boundaries at this tick have already been acted on.
    done_at: Option<u64>,
    /// The next window follows a jump rather than continuous playback.
    entering: bool,
    /// Tick of the last jump; notes written before it are not played late.
    entry: u64,
    /// Loop passes, so chance differs between them.
    pass: u64,
    /// Remaining count-in: (ticks done, total ticks).
    count_in: Option<(u64, u64)>,
    serial: u32,
    active: Vec<Active>,
    /// Triggers discarded because a buffer was full. Releases are never dropped.
    pub dropped: u64,
}

impl Sequencer {
    pub fn new(rate: u32) -> Self {
        Self {
            rate,
            now: 0,
            playing: false,
            mode: Mode::Scene,
            scene: 0,
            pending: None,
            origin: 0,
            loop_range: None,
            metronome: false,
            pulses: false,
            external: None,
            pos: 0,
            start: 0,
            mono_delta: 0,
            anchor_tick: 0,
            anchor_q: 0,
            tempo: Tempo::default(),
            done_at: None,
            entering: false,
            entry: 0,
            pass: 0,
            count_in: None,
            serial: 0,
            active: Vec::with_capacity(MAX_ACTIVE),
            dropped: 0,
        }
    }

    pub fn is_playing(&self) -> bool {
        self.playing
    }
    pub fn now(&self) -> u64 {
        self.now
    }
    pub fn position(&self) -> u64 {
        self.pos
    }
    /// Song tick at the next sample to be produced, with its fraction, while
    /// playback is running.
    pub fn exact_position(&self) -> Option<f64> {
        if !self.playing || self.count_in.is_some() {
            return None;
        }
        let ahead = self.sample_q(self.pos.max(self.anchor_tick)) as f64 / (1u64 << 32) as f64 - self.now as f64;
        let per_tick = self.rate as f64 * 60_000.0 / (PPQ as f64 * self.tempo.0 as f64);
        Some(self.pos as f64 - ahead / per_tick)
    }
    pub fn scene(&self) -> usize {
        self.scene
    }
    pub fn pending_scene(&self) -> Option<usize> {
        self.pending.map(|p| p.0)
    }
    /// Ticks left of the count-in.
    pub fn count_in_left(&self) -> Option<u64> {
        self.count_in.map(|(done, total)| total.saturating_sub(done))
    }
    pub fn counting_in(&self) -> bool {
        self.count_in.is_some()
    }
    pub fn active_notes(&self) -> usize {
        self.active.len()
    }
    pub fn tempo(&self) -> Tempo {
        self.tempo
    }

    /// Like [`Self::exact_position`], on a line that loops and seeks never
    /// interrupt, relative to `from` on that same line.
    pub fn elapsed_since(&self, from: u64) -> Option<f64> {
        let whole = self.pos.wrapping_add(self.mono_delta).wrapping_sub(from) as i64;
        Some(whole as f64 + (self.exact_position()? - self.pos as f64))
    }
    pub fn monotonic(&self) -> u64 {
        self.pos.wrapping_add(self.mono_delta)
    }

    fn sample_q(&self, tick: u64) -> u128 {
        self.anchor_q + self.tempo.ticks_to_q32(tick - self.anchor_tick, self.rate)
    }
    fn sample_at(&self, tick: u64) -> u64 {
        q32_round(self.sample_q(tick))
    }

    /// Start or resume at `tick`. A count-in plays clicks before moving.
    pub fn play(&mut self, song: &PlaySong, tick: u64, count_in_bars: u32) {
        self.start = tick;
        self.jump(song, tick);
        self.playing = true;
        self.pass = 0;
        let bars = count_in_bars as u64 * song.sig.bar_ticks() as u64;
        self.count_in = (bars > 0).then_some((0, bars));
        if self.count_in.is_some() {
            self.anchor_tick = 0;
        }
    }

    /// Hold position; sounding notes are released by the caller via [`Self::release_all`].
    pub fn pause(&mut self) {
        self.playing = false;
        self.count_in = None;
    }

    /// Stop and return to where playback was started.
    pub fn stop(&mut self) {
        self.pause();
        self.pos = self.start;
        self.pending = None;
    }

    pub fn seek(&mut self, song: &PlaySong, tick: u64) {
        self.start = tick;
        self.count_in = None;
        self.jump(song, tick);
    }

    /// Move by some ticks to make up for a difference to another clock. Unlike
    /// a seek this keeps the start of the scene, and stays inside a loop.
    pub fn shift(&mut self, song: &PlaySong, by: i64) {
        let to = self.pos.saturating_add_signed(by);
        let to = if self.loop_range.is_some_and(|r| self.pos < r.1) { self.looped(song, to) } else { to };
        // Back beyond the start of the scene: whole bars earlier.
        let bar = song.sig.bar_ticks() as u64;
        let origin = self.origin.saturating_sub(self.origin.saturating_sub(to).div_ceil(bar) * bar);
        self.jump(song, to);
        self.origin = origin;
    }

    /// Where a position beyond the end of the loop comes to lie.
    pub fn looped(&self, song: &PlaySong, tick: u64) -> u64 {
        match self.loop_range {
            Some((a, b)) if self.mode == Mode::Song && a < b && a < song.song_len() && tick >= b => {
                a + (tick - a) % (b - a)
            }
            _ => tick,
        }
    }

    fn jump(&mut self, song: &PlaySong, tick: u64) {
        let mono = self.pos.wrapping_add(self.mono_delta);
        self.pos = tick;
        self.mono_delta = mono.wrapping_sub(tick);
        if self.mode == Mode::Scene {
            self.origin = 0;
        }
        self.tempo = self.current_tempo(song);
        self.anchor_tick = tick;
        self.anchor_q = (self.now as u128) << 32;
        self.entering = true;
        self.entry = tick;
        self.done_at = Some(tick);
    }

    fn current_tempo(&self, song: &PlaySong) -> Tempo {
        if let Some(t) = self.external {
            return t;
        }
        match self.mode {
            Mode::Scene => song.tempo,
            Mode::Song => song.tempo_at(self.pos),
        }
    }

    /// Call after the snapshot was replaced.
    pub fn song_changed(&mut self, song: &PlaySong) {
        self.scene = self.scene.min(song.scenes.len().saturating_sub(1));
        self.pending = self.pending.filter(|p| p.0 < song.scenes.len());
        self.retime(song);
    }

    /// Take the tempo from outside, or from the project again with `None`.
    pub fn set_external(&mut self, song: &PlaySong, t: Option<Tempo>) {
        if t != self.external {
            self.external = t;
            self.retime(song);
        }
    }

    /// A new tempo takes effect from the next unplayed tick; everything
    /// already scheduled keeps its time.
    fn retime(&mut self, song: &PlaySong) {
        let t = self.current_tempo(song);
        if t != self.tempo && self.count_in.is_none() {
            self.anchor_q = self.sample_q(self.pos.max(self.anchor_tick));
            self.anchor_tick = self.pos.max(self.anchor_tick);
        }
        if self.count_in.is_none() {
            self.tempo = t;
        }
    }

    /// Queue a scene change on a musical boundary, or switch at once.
    pub fn launch(&mut self, song: &PlaySong, scene: usize, quant: Quant) {
        if scene >= song.scenes.len() {
            return;
        }
        if !self.playing || self.mode == Mode::Song || self.count_in.is_some() {
            self.scene = scene;
            return;
        }
        let rel = self.pos - self.origin;
        let next = |unit: u64, from: u64| from.div_ceil(unit.max(1)) * unit.max(1);
        let at = match quant {
            Quant::Now => self.pos,
            Quant::Beat => next(song.sig.beat_ticks() as u64, self.pos),
            Quant::Bar => next(song.sig.bar_ticks() as u64, self.pos),
            Quant::PatternEnd => self.origin + next(song.scenes[self.scene].len, rel.max(1)),
        };
        if at == self.pos {
            self.done_at = None;
        }
        self.pending = Some((scene, at));
    }

    /// Release every note the scheduler started, at `offset`.
    pub fn release_all(&mut self, offset: u32, out: &mut Vec<Event>) {
        while let Some(a) = self.active.last().copied() {
            if out.len() >= out.capacity() {
                return; // kept, and released on the next call
            }
            self.active.pop();
            // Overdue entries survive a full buffer because they stay listed.
            out.push(Event { offset, track: a.track, id: a.id, kind: EventKind::Off });
        }
    }

    /// Follow a change of track order. `map[old]` is the new index, or `None`
    /// when the track's voices no longer exist.
    pub fn remap_tracks(&mut self, map: &[Option<u16>]) {
        self.active.retain_mut(|a| match map.get(a.track as usize).copied().flatten() {
            Some(n) => {
                a.track = n;
                true
            }
            None => false,
        });
    }

    /// Next unhandled structural boundary at or after `pos`, and whether
    /// playback leaves the current material there.
    fn boundary(&self, song: &PlaySong) -> (u64, bool) {
        let min = if self.done_at == Some(self.pos) { self.pos + 1 } else { self.pos };
        let mut best = (u64::MAX, false);
        let mut consider = |t: u64, leave: bool| {
            if t >= min && (t < best.0 || (t == best.0 && leave)) {
                best = (t, leave);
            }
        };
        match self.mode {
            Mode::Scene => {
                if let Some((_, t)) = self.pending {
                    consider(t.max(min), true);
                }
            }
            Mode::Song => {
                consider(song.song_len().max(min), true);
                let i = song.sections.partition_point(|s| s.end < min);
                if let Some(s) = song.sections.get(i) {
                    consider(s.end, false);
                }
                let i = song.tempos.partition_point(|t| t.0 < min);
                if let Some(t) = song.tempos.get(i) {
                    consider(t.0, false);
                }
                if let Some((_, end)) = self.loop_range {
                    consider(end, true);
                }
            }
        }
        best
    }

    /// Produce every event for the next `frames` samples, ordered by offset.
    pub fn advance(&mut self, song: &PlaySong, frames: u32, out: &mut Vec<Event>) {
        let first = out.len();
        let end = self.now + frames as u64;
        if self.playing && self.count_in.is_some() {
            self.run_count_in(song, end, out);
        }
        // At most a handful of boundaries fit in a block; the bound guards
        // against degenerate loops.
        let mut budget = 64;
        while self.playing && self.count_in.is_none() && budget > 0 {
            budget -= 1;
            let (bt, leave) = self.boundary(song);
            let limit = self.first_tick_at(end);
            let b = bt.min(limit).max(self.pos);
            self.window(song, b, b == bt && leave, if leave { bt } else { u64::MAX }, out);
            let continuing = self.pos != b;
            self.pos = b;
            if continuing {
                self.entering = false;
            }
            if b != bt || self.sample_at(bt) >= end {
                break;
            }
            self.cross(song, out);
        }
        self.now = end;
        sort_events(&mut out[first..]);
    }

    /// First tick whose sample time is at or past `sample`.
    fn first_tick_at(&self, sample: u64) -> u64 {
        let base = q32_round(self.anchor_q);
        let ahead = sample.saturating_sub(base) as u128;
        let est = ahead * PPQ as u128 * self.tempo.0 as u128 / (60_000 * self.rate as u128);
        let mut t = (self.anchor_tick + est as u64).saturating_sub(1).max(self.anchor_tick);
        while self.sample_at(t) < sample {
            t += 1;
        }
        t
    }

    fn offset(&self, tick: u64) -> u32 {
        self.sample_at(tick).saturating_sub(self.now) as u32
    }

    fn run_count_in(&mut self, song: &PlaySong, end: u64, out: &mut Vec<Event>) {
        let Some((mut t, total)) = self.count_in else {
            return;
        };
        let (beat, bar) = (song.sig.beat_ticks() as u64, song.sig.bar_ticks() as u64);
        while t < total && self.sample_at(t) < end {
            if t.is_multiple_of(beat) || t.is_multiple_of(bar) {
                self.push(
                    out,
                    Event { offset: self.offset(t), track: 0, id: 0, kind: EventKind::Click(t.is_multiple_of(bar)) },
                );
            }
            t += 1;
        }
        self.count_in = Some((t, total));
        if t == total && self.sample_at(total) < end {
            self.anchor_q = self.sample_q(total);
            self.anchor_tick = self.pos;
            self.count_in = None;
        }
    }

    fn push(&mut self, out: &mut Vec<Event>, e: Event) -> bool {
        if out.len() < out.capacity() {
            out.push(e);
            true
        } else {
            self.dropped += 1;
            false
        }
    }

    /// Act on the boundary at `pos`.
    fn cross(&mut self, song: &PlaySong, out: &mut Vec<Event>) {
        let at = self.pos;
        let offset = self.offset(at);
        self.anchor_q = self.sample_q(at);
        self.anchor_tick = at;
        self.done_at = Some(at);
        match self.mode {
            Mode::Scene => {
                if let Some((scene, t)) = self.pending
                    && t <= at
                {
                    self.release_all(offset, out);
                    self.scene = scene;
                    self.origin = at;
                    self.pending = None;
                    self.entering = true;
                }
            }
            Mode::Song => {
                let looped = self.loop_range.filter(|r| r.1 == at && r.0 < r.1 && r.0 < song.song_len());
                if let Some((ls, _)) = looped {
                    self.release_all(offset, out);
                    self.mono_delta = self.mono_delta.wrapping_add(at - ls);
                    self.pos = ls;
                    self.anchor_tick = ls;
                    self.done_at = Some(ls);
                    self.entry = ls;
                    self.entering = true;
                    self.pass += 1;
                } else if at >= song.song_len() {
                    self.release_all(offset, out);
                    self.playing = false;
                    self.pos = self.start;
                    return;
                }
                self.tempo = self.current_tempo(song);
            }
        }
    }

    /// Emit everything in `[pos, b)`. `leave` marks `b` as a point where
    /// playback departs, so late notes are pulled in; notes nominally at or
    /// after `limit` belong to material that will not be reached.
    fn window(&mut self, song: &PlaySong, b: u64, leave: bool, limit: u64, out: &mut Vec<Event>) {
        let a = self.pos;
        if b <= a {
            return;
        }
        let bar = song.sig.bar_ticks();
        if self.metronome {
            let beat = song.sig.beat_ticks() as u64;
            let mut t = a.div_ceil(beat) * beat;
            while t < b {
                let down = t.is_multiple_of(bar as u64);
                self.push(out, Event { offset: self.offset(t), track: 0, id: 0, kind: EventKind::Click(down) });
                t += beat;
            }
        }
        if self.pulses {
            let mut t = a.div_ceil(PULSE) * PULSE;
            while t < b {
                self.push(out, Event { offset: self.offset(t), track: 0, id: 0, kind: EventKind::Pulse(t) });
                t += PULSE;
            }
        }
        let (scene, origin, clip_end) = match self.mode {
            Mode::Scene => (self.scene, self.origin, u64::MAX),
            Mode::Song => {
                let i = song.sections.partition_point(|s| s.end <= a);
                match song.sections.get(i) {
                    Some(s) => (s.scene as usize, s.start, s.end),
                    None => (usize::MAX, 0, 0),
                }
            }
        };
        if let Some(scene) = song.scenes.get(scene) {
            for (ti, slot) in scene.slots.iter().enumerate() {
                let Some(pat) = slot.and_then(|s| song.tracks[ti].patterns.get(s as usize)) else {
                    continue;
                };
                if pat.hits.is_empty() {
                    continue;
                }
                let len = pat.len as u64;
                let lo = a.saturating_sub(REACH).max(origin).max(self.entry.min(a));
                let hi = (b + REACH).min(clip_end).min(limit);
                let mut k = (lo - origin) / len;
                while origin + k * len < hi {
                    let base = origin + k * len;
                    let from = lo.saturating_sub(base).min(len) as u32;
                    let i0 = pat.hits.partition_point(|h| h.start < from);
                    for h in &pat.hits[i0..] {
                        let nominal = base + h.start as u64;
                        if nominal >= hi {
                            break;
                        }
                        let raw = song.swing.warp(nominal, bar) as i64 + h.micro as i64;
                        let eff = (raw.max(origin as i64) as u64).min(clip_end - 1);
                        let at = if (a..b).contains(&eff) {
                            eff
                        } else if self.entering && nominal >= a && eff < a {
                            a
                        } else if leave && nominal < b && eff >= b {
                            b - 1
                        } else {
                            continue;
                        };
                        if h.prob < 100 {
                            let cycle = if song.vary_chance { hash64(&[nominal, self.pass]) } else { h.start as u64 };
                            if hash64(&[song.seed, song.tracks[ti].id.0, h.group, cycle]) % 100 >= h.prob as u64 {
                                continue;
                            }
                        }
                        let raw_off = song.swing.warp(nominal + h.len as u64, bar) as i64 + h.micro as i64;
                        let off = (raw_off.max(0) as u64).max(at + 1).min(clip_end.max(at + 1));
                        self.start_note(ti as u16, at, off, *h, out);
                    }
                    k += 1;
                }
            }
        }
        // Releases due in this window, including those of notes just started.
        let end_mono = b.wrapping_add(self.mono_delta);
        let mut i = 0;
        while i < self.active.len() {
            let n = self.active[i];
            if n.off < end_mono && out.len() < out.capacity() {
                let t = n.off.wrapping_sub(self.mono_delta).max(a);
                out.push(Event { offset: self.offset(t), track: n.track, id: n.id, kind: EventKind::Off });
                self.active.swap_remove(i);
            } else {
                i += 1;
            }
        }
    }

    fn start_note(&mut self, track: u16, at: u64, off: u64, h: Hit, out: &mut Vec<Event>) {
        // Keep room so that a trigger can never crowd out a release.
        if self.active.len() >= MAX_ACTIVE || out.len() + MAX_ACTIVE >= out.capacity() {
            self.dropped += 1;
            return;
        }
        self.serial = self.serial.wrapping_add(1) & 0x7fff_ffff;
        let id = self.serial;
        out.push(Event { offset: self.offset(at), track, id, kind: EventKind::On(h) });
        self.active.push(Active { track, id, off: off.wrapping_add(self.mono_delta) });
    }

    /// Pattern index and local tick a track is playing, for automation.
    pub fn track_position(&self, song: &PlaySong, track: usize) -> Option<(usize, u32)> {
        let (scene, origin) = match self.mode {
            Mode::Scene => (self.scene, self.origin),
            Mode::Song => {
                let i = song.sections.partition_point(|s| s.end <= self.pos);
                let s = song.sections.get(i)?;
                (s.scene as usize, s.start)
            }
        };
        let slot = (*song.scenes.get(scene)?.slots.get(track)?)? as usize;
        let len = song.tracks.get(track)?.patterns.get(slot)?.len as u64;
        Some((slot, (self.pos.saturating_sub(origin) % len) as u32))
    }
}

/// Stable insertion sort: input is short and nearly ordered, and unlike the
/// standard stable sort it never allocates.
fn sort_events(e: &mut [Event]) {
    for i in 1..e.len() {
        let mut j = i;
        while j > 0 && e[j - 1].order() > e[j].order() {
            e.swap(j - 1, j);
            j -= 1;
        }
    }
}
