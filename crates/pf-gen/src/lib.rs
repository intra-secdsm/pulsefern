//! Local, deterministic algorithmic composition.
//!
//! Everything written here is an ordinary, editable note. The seed decides the
//! notes once, at generation time; it is unrelated to the per-note playback
//! chance that the sequencer rolls while the project is running.
mod edit;
mod grid;
mod harmony;
mod parts;
mod profile;

pub use edit::{Euclid, fill_euclid, mutate};
pub use grid::euclid;

use grid::{Dice, Grid};
use harmony::Harmony;
use parts::{Composer, Kick};
use pf_model::*;
use std::fmt;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Role {
    Drums,
    Bass,
    Chords,
    Melody,
}

impl Role {
    pub const ALL: [Role; 4] = [Role::Drums, Role::Bass, Role::Chords, Role::Melody];
    pub fn name(self) -> &'static str {
        match self {
            Role::Drums => "Drums",
            Role::Bass => "Bass",
            Role::Chords => "Chords",
            Role::Melody => "Melody",
        }
    }
    /// One voice at a time, so protected notes also claim their time span.
    fn is_mono(self) -> bool {
        matches!(self, Role::Bass | Role::Melody)
    }
}

/// Most likely role of a track, from its instrument, arpeggiator, name and notes.
pub fn guess_role(t: &Track) -> Role {
    const NAMES: [(Role, &[&str]); 3] = [
        (Role::Bass, &["bass", "sub", "303", "reese"]),
        (Role::Melody, &["lead", "melod", "arp", "seq", "pluck", "bell", "hook", "riff", "solo"]),
        (Role::Chords, &["chord", "pad", "stab", "key", "piano", "organ", "string", "atmos", "drone", "texture"]),
    ];
    if t.instrument.is_drum() {
        return Role::Drums;
    }
    if t.arp.on {
        // The arpeggiator needs held chords to work on.
        return Role::Chords;
    }
    let name = t.name.to_lowercase();
    if let Some((role, _)) = NAMES.iter().find(|(_, words)| words.iter().any(|w| name.contains(w))) {
        return *role;
    }
    if t.instrument.kind == InstrumentKind::Bass {
        return Role::Bass;
    }
    // The other synths play one voice for basses and for leads.
    if t.instrument.kind.mod_base() == Some(voice::MOD) && t.instrument.params[voice::VOICES] < 0.5 {
        let pitches = || t.patterns.iter().flat_map(|p| &p.notes).map(|n| n.pitch as u32);
        let low = pitches().sum::<u32>() <= pitches().count() as u32 * 50;
        return if low { Role::Bass } else { Role::Melody };
    }
    let notes = || t.patterns.iter().flat_map(|p| p.notes.windows(2));
    let stacked = notes().filter(|w| w[0].start == w[1].start).count();
    if notes().count() > 0 && stacked * 4 < notes().count() { Role::Melody } else { Role::Chords }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GenSettings {
    pub genre: Genre,
    pub role: Role,
    pub seed: u64,
    /// How many of the optional notes sound, 0..1. Genre anchors always do.
    pub density: f32,
    /// Syncopation, ghost notes, fills, richer harmony and articulation, 0..1.
    pub complexity: f32,
    /// How far later bars depart from the first, 0..1.
    pub variation: f32,
}

impl GenSettings {
    pub fn new(genre: Genre, role: Role, seed: u64) -> Self {
        Self { genre, role, seed, density: 0.5, complexity: 0.5, variation: 0.5 }
    }
}

/// What generation must leave alone. Ranges are half-open tick intervals; a
/// note is protected as soon as any part of it lies inside one.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Keep {
    pub notes: Vec<NoteId>,
    pub ranges: Vec<(u32, u32)>,
}

impl Keep {
    fn touches(&self, start: u32, end: u32) -> bool {
        self.ranges.iter().any(|(a, b)| a < b && start < *b && end > *a)
    }
    /// Notes past the loop end are silent leftovers of a longer pattern and
    /// stay as well.
    fn holds(&self, n: &Note, len: u32) -> bool {
        n.start >= len || self.notes.contains(&n.id) || self.touches(n.start, n.end())
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct GenReport {
    pub track: TrackId,
    pub pattern: PatternId,
    pub added: usize,
    pub removed: usize,
    /// Notes left exactly as they were.
    pub kept: usize,
    /// Notes edited in place, keeping their id. Only `mutate` does this.
    pub changed: usize,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum GenError {
    MissingTrack,
    MissingPattern,
    MissingScene,
    MissingLane(u8),
    /// The named track is locked against generation.
    Locked(String),
    /// Drum parts need a drum track and melodic parts any other kind.
    WrongInstrument {
        track: String,
        role: Role,
    },
    /// The pattern length, grid or time signature is out of bounds.
    InvalidPattern,
    /// Protected and new notes together exceed `MAX_NOTES`.
    TooManyNotes,
}

impl fmt::Display for GenError {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self {
            GenError::MissingTrack => f.write_str("The track no longer exists."),
            GenError::MissingPattern => f.write_str("The pattern no longer exists."),
            GenError::MissingScene => f.write_str("The scene no longer exists."),
            GenError::MissingLane(l) => write!(f, "The drum kit has no lane {}.", l + 1),
            GenError::Locked(t) => write!(f, "Track \"{t}\" is locked against generation."),
            GenError::WrongInstrument { track, role: Role::Drums } => {
                write!(f, "Track \"{track}\" is not a drum track, so it cannot play a drum part.")
            }
            GenError::WrongInstrument { track, role } => {
                write!(f, "Track \"{track}\" is a drum track and cannot play a {} part.", role.name().to_lowercase())
            }
            GenError::InvalidPattern => f.write_str("The pattern length, grid or time signature is not valid."),
            GenError::TooManyNotes => write!(f, "The pattern would exceed {MAX_NOTES} notes."),
        }
    }
}

impl std::error::Error for GenError {}

fn clamp01(v: f32) -> f32 {
    if v.is_nan() { 0.5 } else { v.clamp(0.0, 1.0) }
}

/// Track and pattern, provided both exist and generation may touch them.
fn target(p: &Project, track: TrackId, pattern: PatternId) -> Result<(&Track, &Pattern), GenError> {
    let t = p.track(track).ok_or(GenError::MissingTrack)?;
    let pat = t.pattern(pattern).ok_or(GenError::MissingPattern)?;
    if t.gen_lock {
        return Err(GenError::Locked(t.name.clone()));
    }
    if !(1..=MAX_STEPS).contains(&pat.steps) || !(30..=3840).contains(&pat.step_ticks) || !p.sig.is_valid() {
        return Err(GenError::InvalidPattern);
    }
    Ok((t, pat))
}

/// What a part needs to know about the others in its scene.
#[derive(Default)]
struct Ensemble {
    /// Loop length of the shared progression; the pattern's own by default.
    period: Option<u32>,
    kick: Option<Kick>,
    /// Drums already covered by an earlier drum track.
    drums: Vec<DrumModel>,
    /// How many tracks with the same role come before this one.
    part: u32,
}

fn compose(t: &Track, pat: &Pattern, p: &Project, s: &GenSettings, e: &Ensemble) -> Vec<Note> {
    let profile = profile::profile(s.genre);
    let len = pat.len_ticks();
    let grid = Grid::new(len, pat.step_ticks, p.sig);
    let [density, complexity, variation] = [s.density, s.complexity, s.variation].map(clamp01);
    // Harmony depends on the genre and seed but not the role, so parts generated
    // one by one with the same seed and length still share their chords.
    let seed = hash64(&[s.seed, s.genre as u64]);
    let shared = Dice { seed, density, complexity, variation };
    let harmony = Harmony::new(p.key, &profile.harmony, &shared, e.period.unwrap_or(len), grid.bar);
    // Doubled parts are thinner, differ in rhythm and alternate in register.
    let dice = |role: Role, part: u32| {
        let thin = if part == 0 { 1.0 } else { 0.7 };
        Dice { seed: hash64(&[seed, role as u64, part as u64]), density: density * thin, ..shared }
    };
    let own = parts::genre_kick(profile, &grid, &dice(Role::Drums, 0));
    let c = Composer {
        profile,
        grid,
        dice: dice(s.role, e.part),
        harmony,
        swing: p.swing,
        bar: p.sig.bar_ticks(),
        lift: 12 * (e.part % 2) as u8,
        kick: e.kick.as_ref().unwrap_or(&own),
    };
    match s.role {
        Role::Drums => c.drums(&t.instrument.lanes, &e.drums),
        Role::Bass => c.bass(),
        Role::Chords => c.chords(),
        Role::Melody => c.melody(),
    }
}

/// Fit `new` around the protected notes of a pattern and replace the rest.
fn replace(
    p: &mut Project,
    (track, pattern): (TrackId, PatternId),
    new: Vec<Note>,
    mono: bool,
    held: impl Fn(&Note) -> bool,
    keep: &Keep,
) -> Result<GenReport, GenError> {
    let pat = p.track(track).and_then(|t| t.pattern(pattern)).ok_or(GenError::MissingPattern)?;
    let len = pat.len_ticks();
    let (kept, old): (Vec<Note>, Vec<Note>) = pat.notes.iter().cloned().partition(held);
    let walls: Vec<&Note> = kept.iter().filter(|k| k.start < len).collect();
    let fit = |mut n: Note| {
        let rivals = || walls.iter().filter(|k| mono || k.pitch == n.pitch);
        if keep.touches(n.start, n.start + 1) || rivals().any(|k| (k.start..k.end()).contains(&n.start)) {
            return None;
        }
        let notes = rivals().map(|k| k.start);
        let ranges = keep.ranges.iter().filter(|(a, b)| a < b).map(|r| r.0);
        let end = notes.chain(ranges).filter(|t| *t > n.start).fold(n.end().min(len), u32::min);
        n.len = end - n.start;
        Some(n)
    };
    let mut new: Vec<Note> = new.into_iter().filter_map(fit).collect();
    if kept.len() + new.len() > MAX_NOTES {
        return Err(GenError::TooManyNotes);
    }
    for n in &mut new {
        n.id = NoteId(p.fresh());
    }
    let report = GenReport { track, pattern, added: new.len(), removed: old.len(), kept: kept.len(), changed: 0 };
    let pat = p.track_mut(track).and_then(|t| t.pattern_mut(pattern)).ok_or(GenError::MissingPattern)?;
    pat.notes = kept;
    pat.notes.append(&mut new);
    pat.sort();
    Ok(report)
}

fn generate_in(
    p: &mut Project,
    at: (TrackId, PatternId),
    s: &GenSettings,
    keep: &Keep,
    e: &Ensemble,
) -> Result<GenReport, GenError> {
    let (t, pat) = target(p, at.0, at.1)?;
    if t.instrument.is_drum() != (s.role == Role::Drums) {
        return Err(GenError::WrongInstrument { track: t.name.clone(), role: s.role });
    }
    let len = pat.len_ticks();
    let new = compose(t, pat, p, s, e);
    replace(p, at, new, s.role.is_mono(), |n| keep.holds(n, len), keep)
}

/// Replace the unprotected notes of a pattern with a new part. On an error the
/// project is unchanged.
pub fn generate(
    p: &mut Project,
    track: TrackId,
    pattern: PatternId,
    s: &GenSettings,
    keep: &Keep,
) -> Result<GenReport, GenError> {
    generate_in(p, (track, pattern), s, keep, &Ensemble::default())
}

fn gcd(a: u32, b: u32) -> u32 {
    if b == 0 { a } else { gcd(b, a % b) }
}

/// Generate every unlocked track of a scene over one shared progression.
///
/// The progression is as long as all melodic loops have in common: a one-bar
/// bass under four-bar chords would otherwise repeat against the wrong chords.
/// The bass follows the kicks actually present, including those of a locked
/// drum track. Patterns shared with other scenes change there too. On an error
/// the project is unchanged; an empty result means every track was locked.
pub fn generate_scene(
    p: &mut Project,
    scene: SceneId,
    genre: Genre,
    seed: u64,
    density: f32,
    complexity: f32,
    variation: f32,
) -> Result<Vec<GenReport>, GenError> {
    let slots = &p.scene(scene).ok_or(GenError::MissingScene)?.slots;
    let mut parts: Vec<(TrackId, PatternId, Role, bool)> =
        p.tracks.iter().filter_map(|t| slots.get(&t.id).map(|pat| (t.id, *pat, guess_role(t), t.gen_lock))).collect();
    parts.sort_by_key(|part| part.2 != Role::Drums);

    let mut work = p.clone();
    let mut e = Ensemble::default();
    for (t, pat, role, locked) in &parts {
        let pat = p.track(*t).and_then(|t| t.pattern(*pat)).ok_or(GenError::MissingPattern)?;
        if *role != Role::Drums && !locked {
            e.period = Some(gcd(pat.len_ticks(), e.period.unwrap_or(0)));
        }
    }
    let mut reports = vec![];
    for (i, &(t, pat, role, locked)) in parts.iter().enumerate() {
        e.part = parts[..i].iter().filter(|q| q.2 == role).count() as u32;
        if !locked {
            let s = GenSettings { genre, role, seed, density, complexity, variation };
            reports.push(generate_in(&mut work, (t, pat), &s, &Keep::default(), &e)?);
        }
        if role == Role::Drums
            && let Some((t, pat)) = work.track(t).and_then(|t| Some((t, t.pattern(pat)?)))
        {
            let len = pat.len_ticks();
            let played = pat.notes.iter().filter(|n| n.start < len);
            let hits: Vec<(u32, DrumModel)> =
                played.filter_map(|n| Some((n.start, t.instrument.lanes.get(n.pitch as usize)?.model))).collect();
            let kicks: Vec<u32> = hits.iter().filter(|h| h.1 == DrumModel::Kick).map(|h| h.0).collect();
            if e.kick.is_none() && !kicks.is_empty() {
                e.kick = Some(Kick { ticks: kicks, len });
            }
            e.drums.extend(hits.iter().map(|h| h.1));
        }
    }
    *p = work;
    Ok(reports)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn part(g: Genre, role: Role, seed: u64, key: Key) -> (Vec<Note>, Harmony) {
        let kind = if role == Role::Bass { InstrumentKind::Bass } else { InstrumentKind::Poly };
        let mut p = Project::empty();
        p.key = key;
        p.add_track(role.name(), Instrument::new(kind));
        p.tracks[0].patterns[0].steps = 128;
        let s = GenSettings::new(g, role, seed);
        let shared = Dice { seed: hash64(&[seed, g as u64]), density: 0.5, complexity: 0.5, variation: 0.5 };
        let t = &p.tracks[0];
        let h = Harmony::new(key, &profile::profile(g).harmony, &shared, 128 * STEP, 16 * STEP);
        (compose(t, &t.patterns[0], &p, &s, &Ensemble::default()), h)
    }

    #[test]
    fn templates_are_well_formed() {
        for g in Genre::ALL {
            let p = profile::profile(*g);
            let lines = [&p.bass.line, &p.chords.line, &p.melody.line];
            let takes = lines.iter().flat_map(|l| l.takes).chain(p.drums.iter().flat_map(|l| l.takes));
            for t in takes.chain(p.fills.iter().map(|f| &f.1)) {
                assert!(t.len() == 16 || t.len() == 32, "{g:?}: {t} has {} positions", t.len());
                assert!(t.bytes().all(|c| b"Xxg.123456789".contains(&c)), "{g:?}: {t}");
            }
            assert!(p.drums.iter().all(|l| l.takes.is_empty() != l.euclid.is_empty()));
            assert!(lines.iter().all(|l| l.range.1 >= l.range.0 + 19) && p.harmony.degrees.len() > 2);
            assert!(p.chords.line.range.1 >= p.chords.line.range.0 + 24);
        }
    }

    #[test]
    fn melodies_use_chord_tones_on_beats_and_mostly_steps_between() {
        let key = Key { root: 9, scale: Scale::Minor };
        for g in Genre::ALL {
            let (mut steps, mut total) = (0, 0);
            for seed in 0..20 {
                let (notes, h) = part(*g, Role::Melody, seed, key);
                for n in notes.iter().filter(|n| n.start % PPQ == 0) {
                    assert!(h.at(n.start).has(n.pitch), "{g:?} {seed} {n:?}");
                }
                for w in notes.windows(2).filter(|w| w[1].start % (4 * PPQ) > w[0].start % (4 * PPQ)) {
                    total += 1;
                    steps += usize::from(w[0].pitch.abs_diff(w[1].pitch) <= 4);
                }
                assert!(notes.windows(2).all(|w| w[0].pitch.abs_diff(w[1].pitch) <= 16), "{g:?} {seed}");
            }
            assert!(steps * 2 >= total, "{g:?}: {steps} of {total}");
        }
    }

    #[test]
    fn chords_follow_the_progression_and_move_little() {
        for scale in Scale::ALL {
            for g in Genre::ALL {
                for seed in 0..6 {
                    let (notes, h) = part(*g, Role::Chords, seed, Key { root: 5, scale });
                    let mut chords: Vec<Vec<u8>> = vec![];
                    for c in notes.chunk_by(|a, b| a.start == b.start) {
                        assert!(c.iter().all(|n| h.at(n.start).0.contains(&(n.pitch % 12))), "{g:?} {scale:?}");
                        assert!(c.iter().all(|n| n.end() <= h.until(n.start, 128 * STEP)), "{g:?} rings on");
                        chords.push(c.iter().map(|n| n.pitch).collect());
                    }
                    let mean = |v: &[u8]| v.iter().map(|p| *p as f32).sum::<f32>() / v.len() as f32;
                    for w in chords.windows(2) {
                        assert!((mean(&w[0]) - mean(&w[1])).abs() < 8.0, "{g:?} {scale:?} jumps {w:?}");
                    }
                }
            }
        }
    }

    #[test]
    fn bass_opens_each_chord_on_its_root() {
        for g in Genre::ALL {
            for seed in 0..20 {
                let (notes, h) = part(*g, Role::Bass, seed, Key::default());
                let mut last = None;
                for n in &notes {
                    let chord = h.at(n.start);
                    assert!(last == Some(chord) || n.pitch % 12 == chord.root(), "{g:?} {seed} {n:?}");
                    last = Some(chord);
                }
            }
        }
    }
}
