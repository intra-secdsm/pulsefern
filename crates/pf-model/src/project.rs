use crate::performance::remap_target;
use crate::*;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashSet};
use std::sync::Arc;

/// Bumped whenever the manifest changes incompatibly.
pub const SCHEMA_VERSION: u32 = 4;

pub const MAX_TRACKS: usize = 32;
pub const MAX_PATTERNS: usize = 256;
pub const MAX_SCENES: usize = 256;
pub const MAX_SECTIONS: usize = 512;
pub const MAX_INSERTS: usize = 6;
pub const MAX_ASSETS: usize = 512;
pub const MAX_AUTO_LANES: usize = 16;
pub const MAX_AUTO_POINTS: usize = 1024;
pub const NUM_RETURNS: usize = 2;
/// Longest accepted sample: ten minutes at 48 kHz.
pub const MAX_SAMPLE_FRAMES: usize = 48_000 * 600;

/// Decoded audio, always stored as stereo frames.
#[derive(Debug, PartialEq)]
pub struct SampleData {
    pub rate: u32,
    pub frames: Vec<[f32; 2]>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Asset {
    pub id: AssetId,
    pub name: String,
    /// Where the audio came from, for provenance and licence notes.
    pub source: String,
    /// SHA-256 of the stored audio; identifies content across machines.
    pub hash: String,
    /// `None` means the file was missing on load and can be relinked.
    #[serde(skip)]
    pub data: Option<Arc<SampleData>>,
}

impl PartialEq for Asset {
    fn eq(&self, o: &Self) -> bool {
        self.id == o.id
            && self.name == o.name
            && self.source == o.source
            && self.hash == o.hash
            && match (&self.data, &o.data) {
                (Some(a), Some(b)) => Arc::ptr_eq(a, b) || a == b,
                (None, None) => true,
                _ => false,
            }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum ArpMode {
    #[default]
    Up,
    Down,
    UpDown,
    Random,
    AsPlayed,
}

impl ArpMode {
    pub const ALL: [(ArpMode, &'static str); 5] = [
        (ArpMode::Up, "Up"),
        (ArpMode::Down, "Down"),
        (ArpMode::UpDown, "Up-down"),
        (ArpMode::Random, "Random"),
        (ArpMode::AsPlayed, "As played"),
    ];
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Arp {
    pub on: bool,
    pub mode: ArpMode,
    pub rate: u32,
    pub octaves: u8,
    /// Share of each arp step that sounds, in percent.
    pub gate: u8,
}

impl Default for Arp {
    fn default() -> Self {
        Self { on: false, mode: ArpMode::Up, rate: STEP, octaves: 1, gate: 60 }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Track {
    pub id: TrackId,
    pub name: String,
    pub color: [u8; 3],
    pub instrument: Instrument,
    pub patterns: Vec<Pattern>,
    pub effects: Vec<Effect>,
    pub strip: Vec<f32>,
    pub mute: bool,
    pub solo: bool,
    pub arp: Arp,
    /// Snap entered and transposed notes to the project key.
    pub scale_lock: bool,
    /// Protects the track from generation and mutation.
    pub gen_lock: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub midi: Option<MidiSend>,
}

impl Track {
    pub fn pattern(&self, id: PatternId) -> Option<&Pattern> {
        self.patterns.iter().find(|p| p.id == id)
    }
    pub fn pattern_mut(&mut self, id: PatternId) -> Option<&mut Pattern> {
        self.patterns.iter_mut().find(|p| p.id == id)
    }
    pub fn spec(&self, t: Target) -> Option<&'static ParamSpec> {
        match t {
            Target::Inst(i) => self.instrument.spec(i),
            Target::Strip(i) => STRIP.get(i as usize),
            Target::Fx { slot, param } => self.effects.get(slot as usize)?.kind.specs().get(param as usize),
        }
    }
    pub fn base_value(&self, t: Target) -> Option<f32> {
        match t {
            Target::Inst(i) => self.instrument.param(i),
            Target::Strip(i) => self.strip.get(i as usize).copied(),
            Target::Fx { slot, param } => self.effects.get(slot as usize)?.params.get(param as usize).copied(),
        }
    }
    pub fn set_base(&mut self, t: Target, v: f32) {
        let Some(v) = self.spec(t).map(|s| s.sanitize(v)) else {
            return;
        };
        match t {
            Target::Inst(i) => self.instrument.set_param(i, v),
            Target::Strip(i) => self.strip[i as usize] = v,
            Target::Fx { slot, param } => self.effects[slot as usize].params[param as usize] = v,
        }
    }
    /// Human-readable name of a lockable target.
    pub fn target_name(&self, t: Target) -> String {
        let Some(s) = self.spec(t) else {
            return "Missing parameter".into();
        };
        match t {
            Target::Inst(i) if self.instrument.is_drum() => {
                format!("{}: {}", self.instrument.lanes[(i / DRUM_STRIDE) as usize].name, s.name)
            }
            Target::Fx { slot, .. } => {
                format!("{}: {}", self.effects[slot as usize].kind.name(), s.name)
            }
            _ => s.name.into(),
        }
    }
    /// Remap lock and automation targets after inserts are moved or removed.
    /// `map[old]` is the new position, or `None` when the effect is gone.
    pub fn remap_fx(&mut self, map: &[Option<u8>]) {
        for p in &mut self.patterns {
            p.automation.retain_mut(|a| remap_target(&mut a.target, map));
            for n in &mut p.notes {
                n.locks.retain_mut(|l| remap_target(&mut l.target, map));
            }
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Bus {
    pub name: String,
    pub effects: Vec<Effect>,
    pub strip: Vec<f32>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Scene {
    pub id: SceneId,
    pub name: String,
    /// Tracks without an entry are silent in this scene.
    pub slots: BTreeMap<TrackId, PatternId>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum SectionKind {
    Intro,
    Build,
    #[default]
    Main,
    Breakdown,
    Drop,
    Transition,
    Outro,
}

impl SectionKind {
    pub const ALL: [(SectionKind, &'static str); 7] = [
        (SectionKind::Intro, "Intro"),
        (SectionKind::Build, "Build"),
        (SectionKind::Main, "Main"),
        (SectionKind::Breakdown, "Breakdown"),
        (SectionKind::Drop, "Drop"),
        (SectionKind::Transition, "Transition"),
        (SectionKind::Outro, "Outro"),
    ];
    pub fn name(self) -> &'static str {
        Self::ALL.iter().find(|k| k.0 == self).map_or("", |k| k.1)
    }
}

/// One occurrence of a scene in the song.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Section {
    pub id: SectionId,
    pub scene: SceneId,
    pub kind: SectionKind,
    pub bars: u32,
    /// Patterns restart at the beginning of every repeat.
    pub repeats: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct TempoMark {
    /// Zero-based bar at which the tempo takes effect.
    pub bar: u32,
    pub tempo: Tempo,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Project {
    pub schema: u32,
    pub name: String,
    pub notes: String,
    pub genre: String,
    pub tempo: Tempo,
    pub sig: TimeSig,
    pub swing: Swing,
    pub key: Key,
    pub seed: u64,
    /// When false, probability repeats identically on every pattern pass.
    pub vary_chance: bool,
    pub tracks: Vec<Track>,
    pub returns: Vec<Bus>,
    pub master: Bus,
    pub scenes: Vec<Scene>,
    pub song: Vec<Section>,
    pub tempo_marks: Vec<TempoMark>,
    pub assets: Vec<Asset>,
    #[serde(default, skip_serializing_if = "Performance::is_default")]
    pub performance: Performance,
    next_id: u64,
}

pub const TRACK_COLORS: [[u8; 3]; 10] = [
    [255, 107, 74],
    [255, 184, 46],
    [122, 214, 92],
    [48, 205, 183],
    [74, 163, 255],
    [146, 122, 255],
    [234, 104, 204],
    [255, 128, 149],
    [173, 200, 88],
    [130, 170, 200],
];

impl Default for Project {
    fn default() -> Self {
        Self::empty()
    }
}

impl Project {
    /// No tracks, one empty scene, standard returns and master chain.
    pub fn empty() -> Self {
        let mut p = Self {
            schema: SCHEMA_VERSION,
            name: "Untitled".into(),
            notes: String::new(),
            genre: String::new(),
            tempo: Tempo::default(),
            sig: TimeSig::default(),
            swing: Swing::default(),
            key: Key::default(),
            seed: 42,
            vary_chance: true,
            tracks: vec![],
            returns: vec![],
            master: Bus { name: "Master".into(), effects: vec![], strip: defaults(STRIP) },
            scenes: vec![],
            song: vec![],
            tempo_marks: vec![],
            assets: vec![],
            performance: Performance::default(),
            next_id: 1,
        };
        let r = Effect::new(SlotId(p.fresh()), EffectKind::Reverb).with("mix", 1.0);
        let d = Effect::new(SlotId(p.fresh()), EffectKind::Delay).with("mix", 1.0);
        let l = Effect::new(SlotId(p.fresh()), EffectKind::Limiter);
        p.returns = vec![
            Bus { name: "A Reverb".into(), effects: vec![r], strip: defaults(STRIP) },
            Bus { name: "B Delay".into(), effects: vec![d], strip: defaults(STRIP) },
        ];
        p.master.effects = vec![l];
        let id = SceneId(p.fresh());
        p.scenes.push(Scene { id, name: "Scene 1".into(), slots: BTreeMap::new() });
        p
    }

    pub fn fresh(&mut self) -> u64 {
        let id = self.next_id;
        self.next_id += 1;
        id
    }

    /// Add a track with one empty 16-step pattern, active in every scene.
    pub fn add_track(&mut self, name: &str, instrument: Instrument) -> Option<TrackId> {
        if self.tracks.len() >= MAX_TRACKS {
            return None;
        }
        let id = TrackId(self.fresh());
        let pid = PatternId(self.fresh());
        let color = TRACK_COLORS[self.tracks.len() % TRACK_COLORS.len()];
        self.tracks.push(Track {
            id,
            name: name.into(),
            color,
            instrument,
            patterns: vec![Pattern::new(pid, "A", 16)],
            effects: vec![],
            strip: defaults(STRIP),
            mute: false,
            solo: false,
            arp: Arp::default(),
            scale_lock: false,
            gen_lock: false,
            midi: None,
        });
        for s in &mut self.scenes {
            s.slots.insert(id, pid);
        }
        Some(id)
    }

    pub fn remove_track(&mut self, id: TrackId) {
        self.tracks.retain(|t| t.id != id);
        self.performance.drop_track(id);
        for s in &mut self.scenes {
            s.slots.remove(&id);
        }
        let buses = self.returns.iter_mut().chain([&mut self.master]).map(|b| &mut b.effects);
        for e in self.tracks.iter_mut().map(|t| &mut t.effects).chain(buses).flatten() {
            e.key = e.key.filter(|k| *k != id);
        }
    }

    /// Independent copy of a track, including its patterns and scene slots.
    pub fn duplicate_track(&mut self, id: TrackId) -> Option<TrackId> {
        if self.tracks.len() >= MAX_TRACKS {
            return None;
        }
        let at = self.tracks.iter().position(|t| t.id == id)?;
        let mut t = self.tracks[at].clone();
        t.id = TrackId(self.fresh());
        t.name.push_str(" copy");
        let mut map = BTreeMap::new();
        for p in &mut t.patterns {
            let new = PatternId(self.fresh());
            map.insert(p.id, new);
            p.id = new;
        }
        for e in &mut t.effects {
            e.id = SlotId(self.fresh());
        }
        let new = t.id;
        for s in &mut self.scenes {
            if let Some(p) = s.slots.get(&id).and_then(|p| map.get(p)) {
                s.slots.insert(new, *p);
            }
        }
        self.tracks.insert(at + 1, t);
        Some(new)
    }

    pub fn track(&self, id: TrackId) -> Option<&Track> {
        self.tracks.iter().find(|t| t.id == id)
    }
    pub fn track_mut(&mut self, id: TrackId) -> Option<&mut Track> {
        self.tracks.iter_mut().find(|t| t.id == id)
    }
    pub fn scene(&self, id: SceneId) -> Option<&Scene> {
        self.scenes.iter().find(|s| s.id == id)
    }
    pub fn scene_mut(&mut self, id: SceneId) -> Option<&mut Scene> {
        self.scenes.iter_mut().find(|s| s.id == id)
    }
    pub fn asset(&self, id: AssetId) -> Option<&Asset> {
        self.assets.iter().find(|a| a.id == id)
    }

    /// Insert a note, giving it an id. Returns `None` when the pattern is full.
    pub fn add_note(&mut self, t: TrackId, p: PatternId, mut n: Note) -> Option<NoteId> {
        let id = NoteId(self.fresh());
        let pat = self.track_mut(t)?.pattern_mut(p)?;
        if pat.notes.len() >= MAX_NOTES {
            return None;
        }
        n.id = id;
        pat.notes.push(n);
        pat.sort();
        Some(id)
    }

    /// Copy a pattern within its track.
    pub fn duplicate_pattern(&mut self, t: TrackId, p: PatternId) -> Option<PatternId> {
        let new = PatternId(self.fresh());
        let track = self.track_mut(t)?;
        if track.patterns.len() >= MAX_PATTERNS {
            return None;
        }
        let mut c = track.pattern(p)?.clone();
        c.id = new;
        c.name = next_name(&c.name, &track.patterns);
        track.patterns.push(c);
        Some(new)
    }

    /// Add a recording of `source`, or of the whole scene, as a new sampler
    /// track that takes the place of the original in `scene`. The recorded
    /// tracks keep their patterns, which can be chosen again at any time, and
    /// other scenes do not change.
    pub fn add_recording(&mut self, scene: SceneId, source: Option<TrackId>, mut asset: Asset) -> Option<TrackId> {
        if self.tracks.len() >= MAX_TRACKS || self.assets.len() >= MAX_ASSETS {
            return None;
        }
        let slots = &self.scene(scene)?.slots;
        let mut pat = match source {
            Some(t) => {
                let p = self.track(t)?.pattern(*slots.get(&t)?)?;
                Pattern::new(PatternId(0), "A", p.steps).with_grid(p.step_ticks)
            }
            None => {
                let steps = self.scene_bars(scene) * self.sig.bar_ticks() / STEP;
                Pattern::new(PatternId(0), "A", steps.min(MAX_STEPS))
            }
        };
        asset.id = AssetId(self.fresh());
        let mut i = Instrument::new(InstrumentKind::Sampler);
        i.preset = asset.name.clone();
        i.sample = Some(asset.id);
        i.params[sampler::VELOCITY] = 0.0;
        // Notes sound to the end of the recording, over the next pass.
        let mut n = Note::new(0, pat.len_ticks(), i.params[sampler::ROOT] as u8);
        n.id = NoteId(self.fresh());
        pat.id = PatternId(self.fresh());
        pat.notes.push(n);
        let id = TrackId(self.fresh());
        let from = source.and_then(|t| self.track(t));
        let mut strip = defaults(STRIP);
        if let Some(t) = from {
            // The recording is dry, so the returns have to be fed again.
            for s in [strip::SEND_A, strip::SEND_B] {
                strip[s] = t.strip[s];
            }
        }
        let at = source.and_then(|t| self.tracks.iter().position(|x| x.id == t)).map_or(self.tracks.len(), |i| i + 1);
        let track = Track {
            id,
            name: asset.name.clone(),
            color: from.map_or(TRACK_COLORS[self.tracks.len() % TRACK_COLORS.len()], |t| t.color),
            instrument: i,
            effects: vec![],
            strip,
            mute: false,
            solo: false,
            arp: Arp::default(),
            scale_lock: false,
            gen_lock: false,
            midi: None,
            patterns: vec![pat],
        };
        let pid = track.patterns[0].id;
        self.tracks.insert(at, track);
        self.assets.push(asset);
        let slots = &mut self.scene_mut(scene)?.slots;
        slots.retain(|t, _| source.is_some_and(|s| s != *t));
        slots.insert(id, pid);
        Some(id)
    }

    /// How many scenes use a pattern.
    pub fn pattern_uses(&self, p: PatternId) -> usize {
        self.scenes.iter().filter(|s| s.slots.values().any(|x| *x == p)).count()
    }

    /// Give one scene its own copy of the pattern it uses on a track.
    pub fn make_unique(&mut self, scene: SceneId, t: TrackId) -> Option<PatternId> {
        let old = *self.scene(scene)?.slots.get(&t)?;
        let new = self.duplicate_pattern(t, old)?;
        self.scene_mut(scene)?.slots.insert(t, new);
        Some(new)
    }

    /// Longest pattern in a scene, rounded up to whole bars.
    pub fn scene_bars(&self, id: SceneId) -> u32 {
        let bar = self.sig.bar_ticks();
        let longest =
            self.scene(id).into_iter().flat_map(|s| s.slots.iter()).filter_map(|(t, p)| self.track(*t)?.pattern(*p));
        longest.map(|p| p.len_ticks().div_ceil(bar)).max().unwrap_or(1).max(1)
    }

    pub fn song_bars(&self) -> u32 {
        self.song.iter().map(|s| s.bars * s.repeats).sum()
    }

    /// Check every bound and cross-reference. Files are untrusted, so nothing
    /// reaches the engine without passing this.
    pub fn validate(&self) -> Result<(), String> {
        let err = |m: String| Err(m);
        if self.schema != SCHEMA_VERSION {
            return err(format!("unsupported schema version {}", self.schema));
        }
        if !self.tempo.is_valid() || self.tempo_marks.iter().any(|m| !m.tempo.is_valid()) {
            return err("tempo outside 40-300 BPM".into());
        }
        if !self.sig.is_valid() || !(500..=750).contains(&self.swing.permille) || self.key.root > 11 {
            return err("invalid time signature, swing or key".into());
        }
        let limits = [
            ("tracks", self.tracks.len(), MAX_TRACKS),
            ("scenes", self.scenes.len(), MAX_SCENES),
            ("sections", self.song.len(), MAX_SECTIONS),
            ("tempo marks", self.tempo_marks.len(), MAX_SECTIONS),
            ("assets", self.assets.len(), MAX_ASSETS),
        ];
        for (what, n, max) in limits {
            if n > max {
                return err(format!("too many {what}: {n} (limit {max})"));
            }
        }
        if self.scenes.is_empty() || self.returns.len() != NUM_RETURNS {
            return err("project needs at least one scene and two returns".into());
        }
        if self.tempo_marks.windows(2).any(|w| w[0].bar >= w[1].bar) {
            return err("tempo marks out of order".into());
        }
        let mut ids = HashSet::new();
        let mut max_id = 0;
        let mut unique = |id: u64| {
            max_id = max_id.max(id);
            ids.insert(id)
        };
        let assets: HashSet<AssetId> = self.assets.iter().map(|a| a.id).collect();
        for a in &self.assets {
            if !unique(a.id.0) {
                return err("duplicate id".into());
            }
        }
        for b in self.returns.iter().chain([&self.master]) {
            check_strip(&b.strip, &b.effects)?;
            for e in &b.effects {
                if !unique(e.id.0) {
                    return err("duplicate id".into());
                }
                if e.key.is_some_and(|k| self.track(k).is_none()) {
                    return err(format!("\"{}\" listens to a missing track", b.name));
                }
            }
        }
        for t in &self.tracks {
            let ctx = |m: &str| Err(format!("track \"{}\": {m}", t.name));
            check_strip(&t.strip, &t.effects)?;
            if !unique(t.id.0) || t.effects.iter().any(|e| !unique(e.id.0)) {
                return ctx("duplicate id");
            }
            if t.effects.iter().any(|e| e.key.is_some_and(|k| self.track(k).is_none())) {
                return ctx("listens to a missing track");
            }
            if t.instrument.lanes.len() > MAX_LANES || (t.instrument.is_drum() && t.instrument.lanes.is_empty()) {
                return ctx("invalid drum lane count");
            }
            if t.instrument.assets().any(|a| !assets.contains(&a)) {
                return ctx("refers to an unknown sample");
            }
            if t.midi.is_some_and(|m| !m.is_valid()) {
                return ctx("invalid MIDI port or channel");
            }
            if t.patterns.is_empty() || t.patterns.len() > MAX_PATTERNS {
                return ctx("invalid pattern count");
            }
            if !(1..=4).contains(&t.arp.octaves)
                || !(1..=100).contains(&t.arp.gate)
                || !(60..=3840).contains(&t.arp.rate)
            {
                return ctx("invalid arpeggiator settings");
            }
            for p in &t.patterns {
                if !unique(p.id.0) {
                    return ctx("duplicate id");
                }
                if !(1..=MAX_STEPS).contains(&p.steps) || !(30..=3840).contains(&p.step_ticks) {
                    return ctx("invalid pattern length");
                }
                if p.notes.len() > MAX_NOTES
                    || p.automation.len() > MAX_AUTO_LANES
                    || p.automation.iter().any(|a| a.points.len() > MAX_AUTO_POINTS)
                {
                    return ctx("pattern has too much data");
                }
                if p.automation.iter().any(|a| {
                    a.points.windows(2).any(|w| w[0].tick > w[1].tick) || a.points.iter().any(|q| !q.value.is_finite())
                }) {
                    return ctx("invalid automation");
                }
                let mut notes = HashSet::new();
                for n in &p.notes {
                    max_id_check(&mut notes, n.id)?;
                    let ok = n.len >= 1
                        && n.len <= 1 << 20
                        && n.start <= 1 << 20
                        && n.pitch < 128
                        && (1..=127).contains(&n.vel)
                        && n.prob <= 100
                        && n.micro.abs() <= MAX_MICRO
                        && (1..=MAX_RATCHET).contains(&n.ratchet)
                        && n.slide.abs() <= 24
                        && n.locks.len() <= MAX_LOCKS
                        && n.locks.iter().all(|l| l.value.is_finite());
                    if !ok {
                        return ctx("note out of range");
                    }
                }
            }
        }
        let scenes: HashSet<SceneId> = self.scenes.iter().map(|s| s.id).collect();
        for s in &self.scenes {
            if !unique(s.id.0) {
                return err("duplicate id".into());
            }
            for (t, p) in &s.slots {
                if self.track(*t).and_then(|t| t.pattern(*p)).is_none() {
                    return err(format!("scene \"{}\" refers to a missing pattern", s.name));
                }
            }
        }
        for s in &self.song {
            if !unique(s.id.0) || !scenes.contains(&s.scene) {
                return err("song section refers to a missing scene".into());
            }
            if !(1..=256).contains(&s.bars) || !(1..=64).contains(&s.repeats) {
                return err("song section length out of range".into());
            }
        }
        self.performance.check(self)?;
        let max_note =
            self.tracks.iter().flat_map(|t| &t.patterns).flat_map(|p| &p.notes).map(|n| n.id.0).max().unwrap_or(0);
        if self.next_id <= max_id.max(max_note) {
            return err("identifier counter is behind existing ids".into());
        }
        Ok(())
    }
}

fn max_id_check(seen: &mut HashSet<NoteId>, id: NoteId) -> Result<(), String> {
    if seen.insert(id) { Ok(()) } else { Err("duplicate note id".into()) }
}

fn check_strip(strip: &[f32], fx: &[Effect]) -> Result<(), String> {
    if strip.len() != STRIP.len() || strip.iter().any(|v| !v.is_finite()) {
        return Err("invalid channel strip".into());
    }
    if fx.len() > MAX_INSERTS {
        return Err("too many effects on one channel".into());
    }
    Ok(())
}

/// "A" -> "B"; anything else gains or increments a trailing number.
fn next_name(base: &str, taken: &[Pattern]) -> String {
    let free = |n: &str| !taken.iter().any(|p| p.name == n);
    if base.len() == 1 && base.as_bytes()[0].is_ascii_uppercase() {
        for c in base.as_bytes()[0]..=b'Z' {
            let s = (c as char).to_string();
            if free(&s) {
                return s;
            }
        }
    }
    let stem = base.trim_end_matches(|c: char| c.is_ascii_digit()).trim_end();
    (2..).map(|i| format!("{stem} {i}")).find(|s| free(s)).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn project() -> (Project, TrackId, PatternId) {
        let mut p = Project::empty();
        let t = p.add_track("Drums", Instrument::new(InstrumentKind::Drum)).unwrap();
        let pid = p.track(t).unwrap().patterns[0].id;
        p.add_note(t, pid, Note::new(0, STEP, 0)).unwrap();
        (p, t, pid)
    }

    #[test]
    fn new_projects_validate() {
        let (p, ..) = project();
        p.validate().unwrap();
        Project::empty().validate().unwrap();
    }

    #[test]
    fn make_unique_separates_shared_patterns() {
        let (mut p, t, pid) = project();
        let s = p.scenes[0].id;
        let new = p.make_unique(s, t).unwrap();
        assert_ne!(new, pid);
        p.track_mut(t).unwrap().pattern_mut(new).unwrap().notes.clear();
        assert_eq!(p.track(t).unwrap().pattern(pid).unwrap().notes.len(), 1);
        assert_eq!(p.track(t).unwrap().pattern(new).unwrap().name, "B");
        p.validate().unwrap();
    }

    #[test]
    fn duplicate_and_remove_tracks_keep_references_valid() {
        let (mut p, t, _) = project();
        let c = p.duplicate_track(t).unwrap();
        p.validate().unwrap();
        p.remove_track(t);
        p.validate().unwrap();
        assert_eq!(p.scenes[0].slots.len(), 1);
        assert!(p.scenes[0].slots.contains_key(&c));
    }

    #[test]
    fn validation_rejects_bad_data() {
        let bad: [fn(&mut Project); 6] = [
            |p| p.tempo = Tempo(1),
            |p| p.tracks[0].patterns[0].notes[0].vel = 0,
            |p| p.tracks[0].patterns[0].steps = 0,
            |p| p.scenes.clear(),
            |p| p.schema = 99,
            |p| {
                let n = p.tracks[0].patterns[0].notes[0].clone();
                p.tracks[0].patterns[0].notes.push(n);
            },
        ];
        for f in bad {
            let (mut p, ..) = project();
            f(&mut p);
            assert!(p.validate().is_err());
        }
    }

    #[test]
    fn fx_remap_drops_only_removed_targets() {
        let (mut p, t, pid) = project();
        let tr = p.track_mut(t).unwrap();
        let n = &mut tr.pattern_mut(pid).unwrap().notes[0];
        n.set_lock(Target::Fx { slot: 0, param: 1 }, Some(0.1));
        n.set_lock(Target::Fx { slot: 1, param: 1 }, Some(0.2));
        n.set_lock(Target::Strip(0), Some(-3.0));
        tr.remap_fx(&[None, Some(0)]);
        let n = &tr.pattern(pid).unwrap().notes[0];
        assert_eq!(n.lock(Target::Fx { slot: 0, param: 1 }), Some(0.2));
        assert_eq!(n.locks.len(), 2);
    }
}
