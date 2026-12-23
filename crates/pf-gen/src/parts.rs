//! Turns a profile into notes. Each part is written in full as if nothing were
//! protected; the caller then fits it around whatever is.
use crate::{
    grid::{Dice, Grid, Mark, SLOTS, Slot, euclid, scale},
    harmony::{Chord, Harmony, Voicing},
    profile::{Lane, Phrase, Profile},
};
use pf_model::{DrumLane, DrumModel, MAX_MICRO, Note, STEP, Swing, SwingUnit};

/// Kick positions the bass reacts to, repeating every `len` ticks.
pub(crate) struct Kick {
    pub ticks: Vec<u32>,
    pub len: u32,
}

impl Kick {
    fn on(&self, tick: u32) -> bool {
        self.ticks.iter().any(|k| k.abs_diff(tick % self.len.max(1)) < STEP / 4)
    }
}

pub(crate) struct Composer<'a> {
    pub profile: &'static Profile,
    pub grid: Grid,
    pub dice: Dice,
    pub harmony: Harmony,
    pub swing: Swing,
    /// Real bar length, which project swing is counted from.
    pub bar: u32,
    /// Semitones added to the register, so that doubled parts stay apart.
    pub lift: u8,
    pub kick: &'a Kick,
}

// Purpose tags; streams that share a base differ in the low byte.
const PRESENCE: u64 = 0x100;
const TAKE: u64 = 0x200;
const HIT: u64 = 0x300;
const FILL: u64 = 0x400;
const VELOCITY: u64 = 0x500;
const TIMING: u64 = 0x600;
const CHANCE: u64 = 0x700;
const RATCHET: u64 = 0x800;
const PITCH: u64 = 0x900;
const SHAPE: u64 = 0xa00;
const ACCENT: u64 = 0xb00;
const GLIDE: u64 = 0xc00;

/// Loudness of each template position relative to the strongest.
const METRE: [f32; 16] = [1.0, 0.7, 0.84, 0.74, 0.94, 0.7, 0.84, 0.76, 0.97, 0.7, 0.84, 0.74, 0.94, 0.72, 0.86, 0.78];

/// How far a tied note reaches into the next one, so that timing offsets
/// cannot open a gap between them.
const TIE: u32 = 40;
/// Widest gap a tie may bridge.
const MAX_TIE: u32 = 4 * STEP;

/// Kit lanes that play `model`, or the closest stand-in the kit has.
fn lanes_for(kit: &[DrumLane], model: DrumModel) -> Vec<u8> {
    use DrumModel::*;
    let stand_ins: &[DrumModel] = match model {
        Snare => &[Clap, Rim],
        Clap => &[Snare, Rim],
        ClosedHat => &[Shaker],
        Shaker => &[ClosedHat],
        _ => &[],
    };
    let find = |m: DrumModel| -> Vec<u8> { (0u8..).zip(kit).filter(|(_, l)| l.model == m).map(|(i, _)| i).collect() };
    [model].iter().chain(stand_ins).map(|m| find(*m)).find(|v| !v.is_empty()).unwrap_or_default()
}

/// Where one of the profile's drum parts sounds; `i` is its place in the list.
fn drum_hits(dice: &Dice, grid: &Grid, i: usize, lane: &Lane) -> Vec<(Slot, Mark)> {
    let tag = i as u64;
    if lane.presence < 1.0 && dice.once(PRESENCE + tag) >= scale(lane.presence, dice.density) {
        return vec![];
    }
    if lane.euclid.is_empty() {
        // Timekeepers settle into a figure of one or two beats.
        let steady = matches!(lane.model, DrumModel::ClosedHat | DrumModel::Shaker | DrumModel::Cymbal);
        let cycle = match dice.once(SHAPE + tag) {
            _ if !steady => SLOTS,
            x if x < 0.6 => 4,
            _ => 8,
        };
        return dice.hits(grid, dice.pick(TAKE + tag, lane.takes), HIT + tag, cycle, |_, w| w);
    }
    let (pulses, steps) = *dice.pick(TAKE + tag, lane.euclid);
    let ring = euclid(pulses, steps, (dice.once(SHAPE + tag) * steps as f32) as i32);
    let on = |s: &&Slot| ring[s.index as usize % ring.len()] && dice.roll(HIT + tag, s) < 0.4 + dice.density;
    grid.slots.iter().filter(on).map(|s| (*s, Mark::Weight(0.6))).collect()
}

/// Kicks the genre plays with the given drum dice, for a bass on its own.
pub(crate) fn genre_kick(profile: &Profile, grid: &Grid, dice: &Dice) -> Kick {
    let lanes = profile.drums.iter().enumerate().filter(|(_, l)| l.model == DrumModel::Kick);
    let ticks = lanes.flat_map(|(i, l)| drum_hits(dice, grid, i, l)).map(|(s, _)| s.tick).collect();
    Kick { ticks, len: grid.len }
}

impl Composer<'_> {
    /// Velocity, feel and live chance shared by every kind of note.
    fn note(&self, tag: u64, s: &Slot, mark: Mark, len: u32, pitch: u8, vel: u8) -> Note {
        let mut n = Note::new(s.tick, len.clamp(1, self.grid.len - s.tick), pitch);
        let level = if mark == Mark::Ghost { 0.42 } else { METRE[s.pos()] };
        // Swung sixteenths are played lighter the further they are pushed.
        let swung = self.swing.permille.max(self.profile.groove);
        let light = if s.odd() { 1.0 - (swung - 500) as f32 / 1000.0 } else { 1.0 };
        let spread = (self.dice.roll(VELOCITY + tag, s) - 0.5) * (6.0 + 14.0 * self.dice.complexity);
        n.vel = (vel as f32 * level * light + spread).round().clamp(1.0, 127.0) as u8;
        n.accent = mark == Mark::Anchor { accent: true };
        n.micro = self.feel(tag, s);
        let optional = !matches!(mark, Mark::Anchor { .. });
        if optional && self.dice.roll(CHANCE + tag, s) < self.profile.chance * self.dice.complexity {
            n.prob = 50 + 5 * (self.dice.roll(CHANCE + 0x80 + tag, s) * 9.0) as u8;
        }
        n
    }

    /// Genre groove not already supplied by the project swing, plus looseness.
    fn feel(&self, tag: u64, s: &Slot) -> i16 {
        let at = |swing: Swing| swing.warp(s.tick as u64, self.bar) as f32 - s.tick as f32;
        let own = Swing { permille: self.profile.groove, unit: SwingUnit::Sixteenth };
        let groove = (at(own) - at(self.swing)).max(0.0);
        let loose = (self.dice.roll(TIMING + tag, s) * 2.0 - 1.0) * self.profile.loose;
        ((groove + loose) as i16).clamp(-MAX_MICRO, MAX_MICRO)
    }

    pub fn drums(&self, kit: &[DrumLane], skip: &[DrumModel]) -> Vec<Note> {
        let len = self.grid.step.min(STEP);
        let mut out: Vec<Note> = vec![];
        let mut add = |tag: u64, lane: &Lane, hits: Vec<(Slot, Mark)>| {
            let targets = lanes_for(kit, lane.model);
            if targets.is_empty() || skip.contains(&lane.model) {
                return;
            }
            for (s, mark) in hits {
                // Kits with several toms alternate between them by position.
                let which = if lane.model == DrumModel::Tom { s.pos() / 2 } else { 0 };
                let mut n = self.note(tag, &s, mark, len, targets[which % targets.len()], lane.vel);
                let hat = matches!(lane.model, DrumModel::ClosedHat | DrumModel::Shaker);
                if hat && self.dice.roll(RATCHET + tag, &s) < self.profile.ratchet * self.dice.complexity * 0.5 {
                    n.ratchet = if s.odd() { 2 } else { 3 };
                }
                match out.iter_mut().find(|o| o.start == n.start && o.pitch == n.pitch) {
                    Some(o) if o.vel < n.vel => *o = n,
                    Some(_) => {}
                    None => out.push(n),
                }
            }
        };
        for (i, lane) in self.profile.drums.iter().enumerate() {
            add(i as u64, lane, drum_hits(&self.dice, &self.grid, i, lane));
        }
        if !self.profile.fills.is_empty() {
            let bars = self.grid.bars();
            // A one-bar loop would repeat its fill constantly, so it needs asking for.
            let asked = self.dice.complexity * if bars > 1 { 2.0 } else { 0.6 };
            if self.dice.once(FILL) < self.profile.fill * asked * (0.4 + self.dice.density) {
                let (model, take) = *self.dice.pick(FILL + 1, self.profile.fills);
                let mut hits = self.dice.hits(&self.grid, take, FILL + 2, SLOTS, |_, w| w);
                hits.retain(|(s, _)| s.bar + 1 == bars);
                add(0x40, &Lane { model, vel: 98, presence: 1.0, takes: &[], euclid: &[] }, hits);
            }
        }
        // Open hats replace closed ones instead of being choked by them.
        let is = |n: &Note, m: DrumModel| kit[n.pitch as usize].model == m;
        let open: Vec<u32> = out.iter().filter(|n| is(n, DrumModel::OpenHat)).map(|n| n.start).collect();
        out.retain(|n| !(is(n, DrumModel::ClosedHat) && open.contains(&n.start)));
        out
    }

    /// Onsets of a melodic part; never empty.
    fn onsets(&self, line: &Phrase, adjust: impl Fn(&Slot, f32) -> f32) -> Vec<(Slot, Mark)> {
        let mut hits = self.dice.hits(&self.grid, self.dice.pick(TAKE, line.takes), HIT, SLOTS, adjust);
        if hits.is_empty() {
            hits.extend(self.grid.slots.first().map(|s| (*s, Mark::Anchor { accent: false })));
        }
        hits
    }

    /// Sounding length of hit `i`, stopping at the next hit or chord change.
    fn length(&self, line: &Phrase, hits: &[(Slot, Mark)], i: usize) -> u32 {
        let t = hits[i].0.tick;
        let next = hits.get(i + 1).map_or(self.grid.len, |h| h.0.tick);
        let room = next.min(self.harmony.until(t, self.grid.len)) - t;
        ((room as f32 * line.gate) as u32).min(line.hold * STEP).max(room.min(STEP / 4))
    }

    /// Mono line from pitches chosen per hit: articulation, accents and ties.
    fn line(&self, line: &Phrase, vel: u8, hits: &[(Slot, Mark)], pitches: &[u8]) -> Vec<Note> {
        let mut out: Vec<Note> = vec![];
        for (i, ((s, mark), pitch)) in hits.iter().zip(pitches).enumerate() {
            let mut n = self.note(0, s, *mark, self.length(line, hits, i), *pitch, vel);
            let habit = 0.5 + self.dice.complexity;
            n.accent |= self.dice.roll(ACCENT, s) < line.accent * habit;
            if n.accent {
                n.vel = n.vel.saturating_add(14).min(127);
            }
            if let Some(prev) = out.last_mut()
                && n.start - prev.start <= MAX_TIE
                && prev.pitch != n.pitch
                && self.dice.roll(GLIDE, s) < line.glide * habit
            {
                n.glide = true;
                prev.len = (n.start + TIE).min(self.grid.len) - prev.start;
            }
            out.push(n);
        }
        out
    }

    pub fn bass(&self) -> Vec<Note> {
        let style = &self.profile.bass;
        let hits = self.onsets(&style.line, |s, w| match (self.kick.on(s.tick), style.dodge > 0.0) {
            (true, true) => w * (1.0 - style.dodge),
            (true, false) => w - style.dodge * 0.5,
            _ => w,
        });
        let (lo, hi) = style.line.range;
        let ladder = &self.harmony.ladder;
        let root_of = |c: &Chord| (lo..).find(|p| p % 12 == c.root()).unwrap_or(lo);
        let pitches: Vec<u8> = (0..hits.len())
            .map(|i| {
                let s = &hits[i].0;
                let chord = self.harmony.at(s.tick);
                let root = root_of(&chord);
                let above = |k: usize| root + (chord.0[k] + 12 - root % 12) % 12;
                let neighbour = |p: u8, up: bool| {
                    let at = ladder.partition_point(|q| *q < p);
                    ladder[if up { at + 1 } else { at.max(1) - 1 }]
                };
                let shape = self.dice.roll(SHAPE, s);
                let change = self.harmony.until(s.tick, self.grid.len);
                let leading = hits.get(i + 1).is_some_and(|n| n.0.tick >= change);
                let pitch = if i == 0 || s.pos() == 0 || self.harmony.until(hits[i - 1].0.tick, s.tick + 1) <= s.tick {
                    root
                } else if leading && shape < self.dice.complexity {
                    // Step into the next chord from the side that is closer.
                    let next = root_of(&self.harmony.at(change));
                    neighbour(next, next <= root)
                } else {
                    let mut w = style.tones;
                    w[0] *= 1.6 - self.dice.complexity;
                    let mut x = self.dice.roll(PITCH, s) * w.iter().sum::<f32>();
                    let pick = w.iter().position(|w| {
                        x -= w;
                        x < 0.0
                    });
                    match pick.unwrap_or(0) {
                        k @ 1..=3 => above(k),
                        4 => root + 12,
                        5 => neighbour(root, shape < 0.6),
                        _ => root,
                    }
                };
                match pitch {
                    p if p > hi => p - 12,
                    p if p < lo => p + 12,
                    p => p,
                }
            })
            .collect();
        self.line(&style.line, 104, &hits, &pitches)
    }

    pub fn chords(&self) -> Vec<Note> {
        let style = &self.profile.chords;
        let line = &style.line;
        let mut hits = self.onsets(line, |_, w| w);
        if line.gate >= 0.85 {
            // Sustained parts restate the harmony whenever it moves.
            let anchor = Mark::Anchor { accent: false };
            let moved = |s: &&Slot| s.tick > 0 && self.harmony.at(s.tick) != self.harmony.at(s.tick - 1);
            for s in self.grid.slots.iter().filter(moved) {
                if let Err(i) = hits.binary_search_by_key(&s.tick, |h| h.0.tick) {
                    hits.insert(i, (*s, anchor));
                }
            }
        }
        let extra = match self.dice.complexity {
            c if style.size > 2 && c > 0.75 => 1,
            c if style.size > 3 && c < 0.25 => -1,
            _ => 0,
        };
        let (lo, hi) = line.range;
        let voicing = Voicing {
            size: (style.size as i8 + extra) as u8,
            range: (lo + self.lift, hi + self.lift),
            open: style.open,
        };
        let mut current: Option<(Chord, Vec<u8>)> = None;
        let mut out = vec![];
        for (i, (s, mark)) in hits.iter().enumerate() {
            let chord = self.harmony.at(s.tick);
            let pitches = match current.take() {
                Some((c, v)) if c == chord => v,
                prev => voicing.lead(&chord, prev.as_ref().map(|p| p.1.as_slice()), self.dice.once(SHAPE)),
            };
            let len = self.length(line, &hits, i);
            let accent = self.dice.roll(ACCENT, s) < line.accent;
            for (k, p) in pitches.iter().enumerate() {
                let mut n = self.note(0, s, *mark, len, *p, if k + 1 == pitches.len() { 92 } else { 84 });
                n.accent = accent;
                n.micro = (n.micro + style.strum * k as i16).min(MAX_MICRO);
                out.push(n);
            }
            current = Some((chord, pitches));
        }
        out
    }

    pub fn melody(&self) -> Vec<Note> {
        let style = &self.profile.melody;
        let line = &style.line;
        let hits = self.onsets(line, |_, w| w);
        let (lo, hi) = (line.range.0 + self.lift, line.range.1 + self.lift);
        let ladder = &self.harmony.ladder;
        let reach = (hi - lo) as f32 * (0.18 + 0.2 * self.dice.complexity);
        let centre = (lo as f32 + hi as f32) / 2.0 + (self.dice.once(PITCH) - 0.5) * 6.0;
        let shape = (self.dice.once(SHAPE) * 5.0) as u8;
        // Contour of one bar, -1..1.
        let contour = |x: f32| match shape {
            0 => (x * std::f32::consts::PI).sin() * 2.0 - 1.0,
            1 => 1.0 - 2.0 * x,
            2 => 2.0 * x - 1.0,
            3 => 1.0 - (x * std::f32::consts::PI).sin() * 2.0,
            _ => (x * std::f32::consts::TAU).sin(),
        };
        let fits = |p: u8| (lo..=hi).contains(&p);
        let mut pitches: Vec<u8> = vec![];
        for (i, (s, _)) in hits.iter().enumerate() {
            let chord = self.harmony.at(s.tick);
            let wish = centre + reach * contour(s.pos() as f32 / 16.0);
            let target = pitches.last().map_or(wish, |p| wish.clamp(*p as f32 - 9.0, *p as f32 + 9.0));
            let roll = self.dice.roll(PITCH, s);
            let opens = i == 0 || hits[i - 1].0.bar != s.bar;
            let closes = hits.get(i + 1).is_none_or(|n| n.0.bar != s.bar);
            let long = self.length(line, &hits, i) >= 4 * STEP;
            let near = |to: f32, ok: &dyn Fn(u8) -> bool| {
                self.harmony.nearest(to.round() as i32, |p| fits(p) && ok(p)).map_or(lo, |i| ladder[i])
            };
            let pitch = match pitches.last() {
                Some(prev) if !(opens || closes || long || s.on_beat()) => {
                    let up = if roll < 0.2 { target < *prev as f32 } else { target >= *prev as f32 };
                    let along = self.dice.roll(SHAPE, s) < style.arp;
                    let ahead = |p: &&u8| fits(**p) && (!along || chord.has(**p));
                    let next = |up: bool| {
                        if up {
                            ladder.iter().filter(ahead).find(|p| *p > prev)
                        } else {
                            ladder.iter().rev().filter(ahead).find(|p| *p < prev)
                        }
                    };
                    // Turn round at the edge of the range.
                    if (0.2..0.3).contains(&roll) { *prev } else { *next(up).or(next(!up)).unwrap_or(prev) }
                }
                // Each bar starts afresh so that motifs repeat; after that,
                // chord tones are sought between the last note and the contour.
                Some(prev) if !opens => near((target + *prev as f32) / 2.0 + (roll - 0.5) * 6.0, &|p| chord.has(p)),
                _ => near(target + (roll - 0.5) * 7.0, &|p| chord.has(p)),
            };
            pitches.push(pitch);
        }
        self.line(line, 96, &hits, &pitches)
    }
}
