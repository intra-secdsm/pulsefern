//! The text notation and the builder that turns it into a [`Project`].
//! Mistakes never panic; they are collected in [`Score::errors`].
use crate::{BreakRhythm, Preset, add_sample, break_rhythm, presets};
use pf_model::*;
use std::collections::BTreeMap;

/// Drum lanes in the order every kit keeps.
pub mod lanes {
    pub const K: usize = 0;
    pub const S: usize = 1;
    pub const C: usize = 2;
    pub const H: usize = 3;
    pub const O: usize = 4;
    pub const R: usize = 5;
    pub const L: usize = 6;
    pub const T: usize = 7;
    pub const Y: usize = 8;
    pub const B: usize = 9;
    pub const A: usize = 10;
    pub const Z: usize = 11;
}
const LANE_LETTERS: &str = "KSCHORLTYBAZ";

/// Every factory break is two bars long, cut into sixteenths.
const SLICES: f32 = 32.0;
/// Microtiming of the `<` and `>` step prefixes, in ticks.
const NUDGE: i16 = 28;

pub fn inst(i: usize) -> Target {
    Target::Inst(i as u16)
}
pub fn lane(l: usize, i: usize) -> Target {
    Target::Inst(l as u16 * DRUM_STRIDE + i as u16)
}
pub fn strip(i: usize) -> Target {
    Target::Strip(i as u8)
}

/// One bar of `shape` per word of `bars`, with `*` standing for the word. A word
/// such as `B1/B2` fills `*` with its first half and `+` with its second.
pub fn spread(bars: &str, shape: &str) -> String {
    let bar = |w: &str| {
        let (a, b) = w.split_once('/').unwrap_or((w, w));
        shape.replace('*', a).replace('+', b)
    };
    bars.split_whitespace().map(bar).collect::<Vec<_>>().join(" | ")
}

/// A pitch, and whether it is marked as deliberately outside the key.
type Tone = (u8, bool);
type Chords = BTreeMap<char, Vec<Tone>>;

/// Notes of one line and its length in ticks.
#[derive(Debug, Default, PartialEq)]
struct Line {
    notes: Vec<Note>,
    len: u32,
    /// Notes deliberately outside the key.
    marked: usize,
}

/// Split at `|` and check that all bars are equally long.
fn bars_match(line: &str, len: impl Fn(&str) -> Result<u32, String>) -> Result<(), String> {
    let lens = line.split('|').map(len).collect::<Result<Vec<_>, _>>()?;
    if lens.windows(2).all(|w| w[0] == w[1]) { Ok(()) } else { Err(format!("uneven bars {lens:?}")) }
}

/// `K x..x ..X.`: a lane letter, then one character per step.
fn drum_line(text: &str, step: u32) -> Result<Line, String> {
    let mut chars = text.chars();
    let lane = chars.next().and_then(|c| LANE_LETTERS.find(c)).ok_or("unknown drum lane")? as u8;
    let rest = chars.as_str();
    bars_match(rest, |b| Ok(b.chars().filter(|c| !" <>".contains(*c)).count() as u32))?;
    let mut line = Line::default();
    let mut micro = 0;
    for c in rest.chars() {
        let mut n = Note::new(line.len, step, lane);
        match c {
            ' ' | '|' => continue,
            '>' => {
                micro = NUDGE;
                continue;
            }
            '<' => {
                micro = -NUDGE;
                continue;
            }
            '.' => n.vel = 0,
            'x' => {}
            'X' => (n.vel, n.accent) = (110, true),
            'o' => n.vel = 74,
            'g' => n.vel = 46,
            '?' => (n.vel, n.prob) = (84, 50),
            '%' => (n.vel, n.prob) = (84, 25),
            '2'..='8' => (n.vel, n.ratchet) = (88, c as u8 - b'0'),
            _ => return Err(format!("unknown step `{c}`")),
        }
        if n.vel > 0 {
            n.micro = std::mem::take(&mut micro);
            line.notes.push(n);
        } else if micro != 0 {
            return Err("nudged rest".into());
        }
        line.len += step;
    }
    Ok(line)
}

/// `Eb4` and whatever follows it.
fn pitch(s: &str) -> Option<(u8, &str)> {
    let mut it = s.chars();
    let base = [9, 11, 0, 2, 4, 5, 7][(it.next()? as usize).checked_sub('A' as usize).filter(|i| *i < 7)?];
    let mut rest = it.as_str();
    let mut p = base;
    if let Some(r) = rest.strip_prefix('#') {
        (p, rest) = (p + 1, r);
    } else if let Some(r) = rest.strip_prefix('b') {
        (p, rest) = (p - 1, r);
    }
    let oct = rest.chars().next()?.to_digit(10)? as i32;
    Some((u8::try_from(p + 12 * (oct + 1)).ok()?, &rest[1..]))
}

/// `C4,Eb4,B3n`: pitches, where `n` marks one that deliberately leaves the key.
fn pitches(mut s: &str) -> Result<(Vec<Tone>, &str), String> {
    let mut out = vec![];
    loop {
        let (p, rest) = pitch(s).ok_or_else(|| format!("bad pitch in `{s}`"))?;
        let marked = rest.strip_prefix('n');
        out.push((p, marked.is_some()));
        let rest = marked.unwrap_or(rest);
        match rest.strip_prefix(',') {
            Some(r) => s = r,
            None => return Ok((out, rest)),
        }
    }
}

/// Leading number of a modifier.
fn number(s: &str) -> Result<(f32, &str), String> {
    let end = s.find(|c: char| !c.is_ascii_digit() && c != '.').unwrap_or(s.len());
    let v = s[..end].parse().map_err(|_| format!("number expected in `{s}`"))?;
    Ok((v, &s[end..]))
}

/// One melodic token; returns the notes and the ticks it occupies.
fn token(tok: &str, step: u32, at: u32, key: Key, chords: &Chords) -> Result<(Vec<Note>, u32, usize), String> {
    let first = tok.chars().next().unwrap_or('.');
    let mut slice = None;
    let (tones, mut rest) = if first == '.' {
        (vec![], &tok[1..])
    } else if first.is_ascii_digit() {
        let (k, r) = number(tok)?;
        slice = Some(k);
        (vec![(60, true)], r)
    } else if first.is_ascii_lowercase() {
        (chords.get(&first).cloned().ok_or_else(|| format!("undefined chord `{first}`"))?, &tok[1..])
    } else {
        pitches(tok)?
    };
    let mut marked = 0;
    for (p, m) in tones.iter().filter(|_| slice.is_none()) {
        if key.contains(*p) == *m {
            let what = if *m { "is in key but marked" } else { "is outside the key" };
            return Err(format!("{} {what}", note_name(*p)));
        }
        marked += *m as usize;
    }
    let mut n = Note::new(at, 0, 0);
    n.vel = 96;
    let (mut len, mut short, mut reverse) = (1.0, false, false);
    while let Some(c) = rest.chars().next() {
        rest = &rest[c.len_utf8()..];
        let mut num = || -> Result<f32, String> {
            let (v, r) = number(rest)?;
            rest = r;
            Ok(v)
        };
        match c {
            '!' => (n.vel, n.accent) = (112, true),
            '~' => n.glide = true,
            '\'' => short = true,
            'r' => reverse = true,
            '*' => n.ratchet = num()? as u8,
            '?' => n.prob = num()? as u8,
            'v' => n.vel = num()? as u8,
            '^' => n.slide = num()? as i8,
            '_' => n.slide = -(num()? as i8),
            '>' => n.micro = num()? as i16,
            '<' => n.micro = -(num()? as i16),
            ':' => len = num()?,
            _ => return Err(format!("unknown modifier `{c}` in `{tok}`")),
        }
    }
    if short && n.ratchet > 1 {
        // The roll would end halfway through its step.
        return Err(format!("short roll `{tok}`"));
    }
    let ticks = (len * step as f32).round() as u32;
    n.len = if short { ticks / 2 } else { ticks }.max(1);
    if let Some(k) = slice {
        if k >= SLICES {
            return Err(format!("no slice {k}"));
        }
        let offset = if reverse { SLICES - 1.0 - k } else { k } / SLICES;
        n.set_lock(inst(sampler::OFFSET), Some(offset));
        if reverse {
            n.set_lock(inst(sampler::REVERSE), Some(1.0));
        }
    }
    let notes = tones.iter().map(|(p, _)| Note { pitch: *p, ..n.clone() }).collect();
    Ok((notes, ticks, marked))
}

fn voice_line(text: &str, step: u32, key: Key, chords: &Chords) -> Result<Line, String> {
    let parse = |s: &str| {
        let mut line = Line::default();
        for tok in s.split_whitespace().filter(|t| *t != "|") {
            let (notes, ticks, marked) = token(tok, step, line.len, key, chords)?;
            line.notes.extend(notes);
            line.len += ticks;
            line.marked += marked;
        }
        Ok::<_, String>(line)
    };
    bars_match(text, |b| Ok(parse(b)?.len))?;
    parse(text)
}

/// A slice plays its part of the break at an even pace, but a swung song delays
/// every second sixteenth. Give each hit on such a step a slice of its own, and
/// end the one before early enough that the hit is not heard twice.
fn swing_slices(notes: Vec<Note>, b: &BreakRhythm, swing: Swing) -> Vec<Note> {
    // The tick whose swung time is where an even sixteenth would have ended.
    let early = STEP * 500 / swing.permille as u32;
    let mut out = vec![];
    for n in notes {
        let first = n.lock(inst(sampler::OFFSET)).map(|o| (o * SLICES).round() as u32);
        let plain = n.ratchet <= 1 && n.lock(inst(sampler::REVERSE)).is_none();
        let (Some(first), true) = (first, plain) else {
            out.push(n);
            continue;
        };
        let steps = n.len.div_ceil(STEP);
        let odd = |k: u32| !((n.start / STEP) + k).is_multiple_of(2);
        let hit = |k: u32| (0..4).any(|r| b.at(r, (first + k) as usize) > 0);
        let alone = |k: u32| k < steps && odd(k) && (k == 0 || hit(k));
        let mut from = 0;
        for k in 1..=steps {
            // Cut before a swung hit, and again after it.
            if k < steps && !alone(k) && !alone(k - 1) {
                continue;
            }
            let mut piece = n.clone();
            piece.start = n.start + from * STEP;
            piece.len = n.len.min(k * STEP) - from * STEP;
            if odd(k) && hit(k) {
                piece.len = piece.len.min((k - from) * STEP - (STEP - early));
            }
            piece.set_lock(inst(sampler::OFFSET), Some((first + from) as f32 / SLICES));
            out.push(piece);
            from = k;
        }
    }
    out
}

/// A project under construction.
pub struct Score {
    pub p: Project,
    pub errors: Vec<String>,
    /// Notes written with the out-of-key mark, counting repeats.
    pub marked: usize,
    chords: Chords,
}

impl Score {
    /// `key` is a pitch class such as `F#`; `swing` is in permille.
    pub fn new(title: &str, genre: &str, bpm: f64, key: &str, scale: Scale, swing: u16) -> Self {
        let mut p = Project::empty();
        p.name = title.into();
        p.genre = genre.into();
        p.tempo = Tempo::from_bpm(bpm);
        p.swing = Swing { permille: swing, unit: SwingUnit::Sixteenth };
        p.scenes.clear();
        let mut s = Self { p, errors: vec![], marked: 0, chords: Chords::new() };
        match pitch(&format!("{key}4")) {
            Some((root, _)) => s.p.key = Key { root: root % 12, scale },
            None => s.errors.push(format!("bad key {key}")),
        }
        s
    }

    /// Name chords for use as single-letter tokens: `"a=C4,Eb4 b=..."`.
    pub fn chords(&mut self, defs: &str) {
        for d in defs.split_whitespace() {
            match d.split_once('=').map(|(k, v)| (k.chars().next(), pitches(v))) {
                Some((Some(c), Ok((v, "")))) if c.is_ascii_lowercase() => {
                    self.chords.insert(c, v);
                }
                _ => self.errors.push(format!("bad chord `{d}`")),
            }
        }
    }

    /// Set parameters of return `i` (0 reverb, 1 delay).
    pub fn ret(&mut self, i: usize, set: &[(&str, f32)]) {
        let e = self.p.returns[i].effects.remove(0);
        let e = self.with(e, set);
        self.p.returns[i].effects.insert(0, e);
    }
    pub fn master(&mut self, volume: f32) {
        self.p.master.strip[strip::VOLUME] = volume;
    }
    fn with(&mut self, mut e: Effect, set: &[(&str, f32)]) -> Effect {
        for (key, v) in set {
            if e.kind.specs().iter().any(|s| s.key == *key) {
                e = e.with(key, *v);
            } else {
                self.errors.push(format!("{} has no `{key}`", e.kind.name()));
            }
        }
        e
    }

    pub fn track(&mut self, name: &str, kind: InstrumentKind, preset: &str) -> Part<'_> {
        let instrument = match presets(kind).iter().find(|p| p.name == preset) {
            Some(p) => p.install(&mut self.p),
            None => {
                self.errors.push(format!("no {} preset `{preset}`", kind.name()));
                Instrument::new(kind)
            }
        };
        self.p.add_track(name, instrument);
        if let Some(t) = self.p.tracks.last_mut() {
            t.patterns.clear();
        }
        Part { s: self }
    }
    pub fn drums(&mut self, name: &str, kit: &str) -> Part<'_> {
        self.track(name, InstrumentKind::Drum, kit)
    }
    pub fn bass(&mut self, name: &str, preset: &str) -> Part<'_> {
        self.track(name, InstrumentKind::Bass, preset)
    }
    pub fn poly(&mut self, name: &str, preset: &str) -> Part<'_> {
        self.track(name, InstrumentKind::Poly, preset)
    }
    /// A break is tuned so that it runs at the tempo of the song.
    pub fn sampler(&mut self, name: &str, preset: &str) -> Part<'_> {
        let bpm = self.p.tempo.bpm();
        let mut part = self.track(name, InstrumentKind::Sampler, preset);
        let sample = part.t().and_then(|t| t.instrument.sample);
        let asset = part.s.p.assets.iter().find(|a| Some(a.id) == sample);
        match asset.and_then(|a| break_rhythm(&a.name)) {
            Some(b) if b.bpm != bpm => part.set(inst(sampler::TUNE), (12.0 * (bpm / b.bpm).log2()) as f32),
            _ => part,
        }
    }

    /// One character per track: a pattern name, or `-` for silence.
    pub fn scene(&mut self, name: &str, row: &str) {
        let row: Vec<char> = row.chars().filter(|c| *c != ' ').collect();
        if row.len() != self.p.tracks.len() {
            self.errors.push(format!("scene {name} has {} columns", row.len()));
        }
        let mut slots = BTreeMap::new();
        for (t, c) in self.p.tracks.iter().zip(row).filter(|x| x.1 != '-') {
            match t.patterns.iter().find(|p| p.name.starts_with(c)) {
                Some(p) => {
                    slots.insert(t.id, p.id);
                }
                None => self.errors.push(format!("scene {name}: {} has no pattern {c}", t.name)),
            }
        }
        let id = SceneId(self.p.fresh());
        self.p.scenes.push(Scene { id, name: name.into(), slots });
    }

    pub fn song(&mut self, sections: &[(SectionKind, &str, u32)]) {
        for &(kind, name, bars) in sections {
            match self.p.scenes.iter().find(|s| s.name == name).map(|s| s.id) {
                Some(scene) => {
                    let id = SectionId(self.p.fresh());
                    self.p.song.push(Section { id, scene, kind, bars, repeats: 1 });
                }
                None => self.errors.push(format!("no scene {name}")),
            }
        }
    }

    pub fn finish(mut self) -> (Project, Vec<String>) {
        for t in &mut self.p.tracks {
            if t.patterns.is_empty() {
                self.errors.push(format!("{} has no patterns", t.name));
            }
        }
        add_macros(&mut self.p);
        (self.p, self.errors)
    }
}

/// Four macros that suit any song, so that the Perform tab is ready to play.
/// They rest at zero and change nothing until they are turned.
fn add_macros(p: &mut Project) {
    let set = |p: &mut Project, i: usize, name: &str, to: &mut dyn FnMut(&Track) -> Option<(Target, f32)>| {
        let routes: Vec<Route> = p
            .tracks
            .iter()
            .filter_map(|t| to(t).map(|(target, amount)| Route { place: Place::Track(t.id), target, amount }))
            .take(MAX_ROUTES)
            .collect();
        p.performance.macros[i] = Macro { name: name.into(), routes };
    };
    let drums = |t: &Track| t.instrument.is_drum();
    let strip = |i: usize| Target::Strip(i as u8);
    set(p, 0, "Open", &mut |t| t.instrument.kind.cutoff_param().map(|i| (Target::Inst(i as u16), 0.3)));
    // Bass and drums stay mostly dry, or the low end would blur.
    let bass = |t: &Track| {
        let notes = t.patterns.iter().flat_map(|p| &p.notes);
        let (sum, n) = notes.fold((0, 0), |(s, n), x| (s + x.pitch as usize, n + 1));
        t.instrument.kind == InstrumentKind::Bass && sum < 45 * n
    };
    set(p, 1, "Space", &mut |t| (!bass(t)).then(|| (strip(strip::SEND_A), if drums(t) { 0.2 } else { 0.5 })));
    set(p, 2, "Echo", &mut |t| (!bass(t) && !drums(t)).then(|| (strip(strip::SEND_B), 0.5)));
    set(p, 3, "No lows", &mut |t| (drums(t) || bass(t)).then(|| (strip(strip::EQ_LOW), -1.0)));
}

/// The most recently added track. Pattern methods act on its latest pattern.
pub struct Part<'a> {
    s: &'a mut Score,
}

impl Part<'_> {
    fn t(&mut self) -> Option<&mut Track> {
        self.s.p.tracks.last_mut()
    }
    fn pattern(&mut self) -> Option<&mut Pattern> {
        self.t()?.patterns.last_mut()
    }
    fn error(&mut self, m: impl std::fmt::Display) {
        let (name, pat) = match self.t() {
            Some(t) => (t.name.clone(), t.patterns.last().map_or(String::new(), |p| p.name.clone())),
            None => Default::default(),
        };
        self.s.errors.push(format!("{name} {pat}: {m}"));
    }

    /// Fader in dB, pan, and the reverb and delay sends.
    pub fn mix(mut self, volume: f32, pan: f32, reverb: f32, delay: f32) -> Self {
        if let Some(t) = self.t() {
            t.strip[..4].copy_from_slice(&[volume, pan, reverb, delay]);
        }
        self
    }
    pub fn eq(mut self, low: f32, mid: f32, high: f32) -> Self {
        if let Some(t) = self.t() {
            t.strip[strip::EQ_LOW] = low;
            t.strip[strip::EQ_MID] = mid;
            t.strip[strip::EQ_HIGH] = high;
        }
        self
    }
    /// Change an instrument parameter away from the preset.
    pub fn set(mut self, target: Target, v: f32) -> Self {
        if let Some(t) = self.t() {
            t.set_base(target, v);
        }
        self
    }
    pub fn fx(mut self, kind: EffectKind, set: &[(&str, f32)]) -> Self {
        let e = Effect::new(SlotId(self.s.p.fresh()), kind);
        let e = self.s.with(e, set);
        if let Some(t) = self.t() {
            t.effects.push(e);
        }
        self
    }
    pub fn arp(mut self, mode: ArpMode, rate: u32, octaves: u8, gate: u8) -> Self {
        if let Some(t) = self.t() {
            t.arp = Arp { on: true, mode, rate, octaves, gate };
        }
        self
    }

    /// A pattern of whole bars on the sixteenth grid.
    pub fn pat(self, name: &str, lines: &[&str]) -> Self {
        let bar = self.s.p.sig.bar_ticks();
        let mut s = self.grid(name, STEP, lines);
        if s.pattern().is_some_and(|p| p.len_ticks() == 0 || !p.len_ticks().is_multiple_of(bar)) {
            s.error("not a whole number of bars");
        }
        s
    }
    /// A pattern of any length and step size. Lines shorter than the longest
    /// repeat, and must divide it evenly.
    pub fn grid(mut self, name: &str, step: u32, lines: &[&str]) -> Self {
        let drum = self.t().is_some_and(|t| t.instrument.is_drum());
        let id = PatternId(self.s.p.fresh());
        if let Some(t) = self.t() {
            t.patterns.push(Pattern::new(id, name, 0));
        }
        let rhythm = self.t().and_then(|t| t.instrument.sample);
        let rhythm = self.s.p.assets.iter().find(|a| Some(a.id) == rhythm).and_then(|a| break_rhythm(&a.name));
        let mut parsed = vec![];
        for l in lines {
            let r = if drum { drum_line(l, step) } else { voice_line(l, step, self.s.p.key, &self.s.chords) };
            match r {
                Ok(l) if l.len > 0 => parsed.push(l),
                Ok(_) => self.error("empty line"),
                Err(e) => self.error(e),
            }
        }
        let len = parsed.iter().map(|l| l.len).max().unwrap_or(0);
        let mut notes = vec![];
        for l in parsed {
            if len % l.len != 0 || !l.len.is_multiple_of(step) {
                self.error(format!("line of {} ticks in a pattern of {len}", l.len));
            }
            for k in 0..len / l.len {
                self.s.marked += l.marked;
                notes.extend(l.notes.iter().map(|n| Note { start: n.start + k * l.len, ..n.clone() }));
            }
        }
        let swing = self.s.p.swing;
        if let Some(b) = rhythm.filter(|_| swing.permille > 500 && step == STEP) {
            notes = swing_slices(notes, &b, swing);
        }
        for n in &mut notes {
            n.id = NoteId(self.s.p.fresh());
        }
        if let Some(p) = self.pattern() {
            (p.steps, p.step_ticks, p.notes) = (len / step, step, notes);
            p.sort();
        }
        self
    }

    /// Step locks from a row of digits: `.` none, `0` is `lo` and `9` is `hi`,
    /// spaced the way the parameter's own knob is. The row repeats.
    pub fn lock(mut self, target: Target, lo: f32, hi: f32, row: &str) -> Self {
        let row: Vec<char> = row.chars().filter(|c| !" |".contains(*c)).collect();
        let Some((spec, drum)) = self.t().and_then(|t| Some((t.spec(target)?, t.instrument.is_drum()))) else {
            self.error("lock on a missing parameter");
            return self;
        };
        let lane = match target {
            Target::Inst(i) if drum => Some((i / DRUM_STRIDE) as u8),
            _ => None,
        };
        let (a, b) = (spec.to_norm(lo), spec.to_norm(hi));
        let mut misses = vec![];
        if let Some(p) = self.pattern() {
            let (step, steps) = (p.step_ticks, p.steps as usize);
            if row.is_empty() || !steps.is_multiple_of(row.len()) {
                misses.push(steps);
            }
            for (i, c) in (0..steps).zip(row.iter().cycle()) {
                let Some(d) = c.to_digit(10) else { continue };
                let v = spec.from_norm(a + (b - a) * d as f32 / 9.0);
                let mut hit = false;
                for n in &mut p.notes {
                    if (n.start / step) as usize == i && lane.is_none_or(|l| l == n.pitch) {
                        hit |= n.set_lock(target, Some(v));
                    }
                }
                if !hit {
                    misses.push(i);
                }
            }
        }
        if !misses.is_empty() {
            self.error(format!("lock row does not fit, steps {misses:?}"));
        }
        self
    }
    /// Automation points as (step, value).
    pub fn auto(mut self, target: Target, points: &[(u32, f32)]) -> Self {
        let Some(spec) = self.t().and_then(|t| t.spec(target)) else {
            self.error("automation of a missing parameter");
            return self;
        };
        if let Some(p) = self.pattern() {
            let step = p.step_ticks;
            let points = points.iter().map(|(s, v)| AutoPoint { tick: s * step, value: spec.sanitize(*v) }).collect();
            p.automation.push(AutoLane { target, points });
        }
        self
    }
    /// Small repeatable deviations in timing (ticks) and velocity.
    pub fn human(mut self, ticks: i16, vel: i32) -> Self {
        if let Some(p) = self.pattern() {
            p.humanize(&[], ticks, vel, 7);
        }
        self
    }
}

impl Preset {
    /// Build the instrument and make sure the sample it needs is in `p`.
    pub fn install(&self, p: &mut Project) -> Instrument {
        let mut i = self.build();
        i.sample = self.sample.and_then(|s| add_sample(p, s));
        i
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const KEY: Key = Key { root: 0, scale: Scale::Minor };

    #[test]
    fn drum_steps() {
        let l = drum_line("S x.X. >g3?%", STEP).unwrap();
        assert_eq!(l.len, 8 * STEP);
        let v: Vec<_> = l.notes.iter().map(|n| (n.start / STEP, n.vel, n.micro, n.ratchet, n.prob)).collect();
        assert_eq!(
            v,
            [
                (0, 100, 0, 1, 100),
                (2, 110, 0, 1, 100),
                (4, 46, 28, 1, 100),
                (5, 88, 0, 3, 100),
                (6, 84, 0, 1, 50),
                (7, 84, 0, 1, 25)
            ]
        );
        assert!(l.notes.iter().all(|n| n.pitch == 1));
        for bad in ["Q x", "K xq", "K x..|x.", "K >.", ""] {
            assert!(drum_line(bad, STEP).is_err(), "{bad}");
        }
    }

    #[test]
    fn melodic_tokens() {
        let mut c = Chords::new();
        c.insert('a', vec![(60, false), (63, false)]);
        let l = voice_line("C2!~:3 . a'v50 | B3n:4 .", STEP, KEY, &c).unwrap();
        assert_eq!((l.len, l.notes.len(), l.marked), (10 * STEP, 4, 1));
        let n = &l.notes[0];
        assert_eq!((n.pitch, n.len, n.accent, n.glide), (36, 3 * STEP, true, true));
        assert_eq!((l.notes[1].len, l.notes[1].vel), (STEP / 2, 50));
        let l = voice_line("Eb4*3?60^12>9 C4_5<9", STEP, KEY, &c).unwrap();
        assert_eq!((l.notes[0].ratchet, l.notes[0].prob, l.notes[0].slide, l.notes[0].micro), (3, 60, 12, 9));
        assert_eq!((l.notes[1].slide, l.notes[1].micro), (-5, -9));
        for bad in ["E4", "Eb4n", "Eb", "b", "C4z", "C", "40", "C4:x", "C4'*2", "C4 | C4 C4"] {
            assert!(voice_line(bad, STEP, KEY, &c).is_err(), "{bad}");
        }
    }

    #[test]
    fn spread_fills_bars() {
        assert_eq!(spread("A1/A2 F1", "* . +'"), "A1 . A2' | F1 . F1'");
    }

    #[test]
    fn slices_become_offset_locks() {
        let l = voice_line("8 8r", STEP, KEY, &Chords::new()).unwrap();
        assert_eq!(l.notes[0].lock(inst(sampler::OFFSET)), Some(0.25));
        assert_eq!(l.notes[1].lock(inst(sampler::OFFSET)), Some(23.0 / 32.0));
        assert_eq!(l.notes[1].lock(inst(sampler::REVERSE)), Some(1.0));
    }

    #[test]
    fn builder_reports_instead_of_panicking() {
        let mut s = Score::new("t", "", 120.0, "C", Scale::Minor, 500);
        s.drums("D", "nope")
            .pat("A", &["K x...", "K x.."])
            .lock(lane(lanes::K, drum::DECAY), 0.1, 0.2, "9")
            .lock(inst(999), 0.0, 1.0, "9")
            .fx(EffectKind::Delay, &[("nope", 1.0)]);
        s.scene("X", "AB");
        s.scene("Y", "Q");
        s.song(&[(SectionKind::Main, "Z", 4)]);
        assert_eq!(s.errors.len(), 9, "{:#?}", s.errors);
    }
}
