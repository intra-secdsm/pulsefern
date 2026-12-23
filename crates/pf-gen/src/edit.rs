//! Tools that change an existing pattern: mutation and Euclidean fills.
use crate::{GenError, GenReport, Keep, Role, clamp01, grid::Grid, guess_role, replace, target};
use pf_model::*;

/// An evenly spread rhythm; see [`crate::euclid`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Euclid {
    pub pulses: u32,
    pub steps: u32,
    pub rotation: i32,
}

/// Replace one drum lane, or one pitch of a melodic pattern, with a Euclidean
/// rhythm. One rhythm step is one grid step and the ring repeats to the end of
/// the pattern, so ring lengths that do not divide it shift against the bar.
pub fn fill_euclid(
    p: &mut Project,
    track: TrackId,
    pattern: PatternId,
    lane: u8,
    e: Euclid,
    keep: &Keep,
) -> Result<GenReport, GenError> {
    let (t, pat) = target(p, track, pattern)?;
    let limit = if t.instrument.is_drum() { t.instrument.lanes.len() } else { 128 };
    if lane as usize >= limit {
        return Err(GenError::MissingLane(lane));
    }
    let len = pat.len_ticks();
    let ring = crate::euclid(e.pulses, e.steps.clamp(1, MAX_STEPS), e.rotation);
    let hits = (0..pat.steps).filter(|i| ring[*i as usize % ring.len()]);
    let new = hits.map(|i| Note::new(i * pat.step_ticks, pat.step_ticks, lane)).collect();
    replace(p, (track, pattern), new, false, |n| n.pitch != lane || keep.holds(n, len), keep)
}

#[derive(Clone, Copy)]
enum Op {
    Step(i32),
    Octave,
    Louder(i32),
    Shift(i32),
    Drop,
    Echo,
    Accent,
    Ratchet,
}

enum Edit {
    Change(Note),
    Add(Note),
    Remove,
}

impl Op {
    fn choices(role: Role) -> &'static [Op] {
        use Op::*;
        match role {
            Role::Drums => &[Louder(-18), Louder(14), Shift(1), Shift(-1), Drop, Echo, Echo, Ratchet],
            Role::Bass => &[Step(1), Step(-1), Step(2), Octave, Louder(-14), Shift(1), Drop, Echo, Accent],
            // Voices of a chord stay together in time.
            Role::Chords => &[Step(1), Step(-1), Octave, Louder(-14), Louder(12), Drop],
            Role::Melody => &[Step(1), Step(-1), Step(2), Step(-2), Louder(-14), Shift(1), Shift(-1), Drop, Echo],
        }
    }

    /// Apply to a copy of `n`. Notes on strong positions are neither moved nor
    /// dropped. Octaves go down unless that leaves the register of the pattern.
    fn propose(self, n: &Note, key: Key, step: u32, lowest: u8, strong: bool) -> Option<Edit> {
        let mut n = n.clone();
        match self {
            Op::Step(by) => n.pitch = key.transpose(n.pitch, by),
            Op::Octave if n.pitch >= lowest.saturating_add(12) => n.pitch -= 12,
            Op::Octave => n.pitch = n.pitch.saturating_add(12),
            Op::Louder(by) => n.vel = (n.vel as i32 + by).clamp(1, 127) as u8,
            Op::Shift(_) | Op::Drop if strong => return None,
            Op::Shift(by) => {
                n.start = n.start.checked_add_signed(by * step as i32)?;
                n.len = n.len.min(step);
            }
            Op::Drop => return Some(Edit::Remove),
            Op::Echo => {
                n.start += step;
                n.len = n.len.min(step);
                n.vel = (n.vel as u32 * 2 / 3).max(1) as u8;
                n.accent = false;
                return Some(Edit::Add(n));
            }
            Op::Accent => n.accent = !n.accent,
            Op::Ratchet => n.ratchet = if n.ratchet == 1 { 2 } else { 1 },
        }
        Some(Edit::Change(n))
    }
}

/// Backbone drums keep their place, so a mutated groove is still that groove.
fn is_backbone(t: &Track, n: &Note) -> bool {
    let model = t.instrument.lanes.get(n.pitch as usize).map(|l| l.model);
    matches!(model, Some(DrumModel::Kick | DrumModel::Snare | DrumModel::Clap))
}

/// Make small musical changes: about half of the unprotected notes at an
/// `amount` of 1, none at 0. Edited notes keep their ids.
pub fn mutate(
    p: &mut Project,
    track: TrackId,
    pattern: PatternId,
    amount: f32,
    seed: u64,
    keep: &Keep,
) -> Result<GenReport, GenError> {
    let (t, pat) = target(p, track, pattern)?;
    let (role, key, len, step) = (guess_role(t), p.key, pat.len_ticks(), pat.step_ticks);
    let slots = Grid::new(len, step, p.sig).slots;
    let share = clamp01(amount) * 0.5;

    // Choose by position and pitch, never by id, so equal patterns mutate equally.
    let mut picked: Vec<(f32, NoteId, Rng, bool)> = vec![];
    for n in pat.notes.iter().filter(|n| !keep.holds(n, len)) {
        let mut rng = Rng::new(hash64(&[seed, n.start as u64, n.pitch as u64]));
        let slot = slots.iter().find(|s| s.tick == n.start);
        let strong = slot.is_some_and(|s| !s.odd());
        if strong && is_backbone(t, n) {
            continue;
        }
        let ease = if slot.is_some_and(|s| s.on_beat()) { 0.5 } else { 1.0 };
        picked.push((rng.unit() / ease, n.id, rng, strong));
    }
    picked.sort_by(|a, b| a.0.total_cmp(&b.0));
    // A non-zero amount always does something if it can.
    let count = picked.iter().filter(|x| x.0 < share).count().max(usize::from(share > 0.0));

    let lowest = pat.notes.iter().map(|n| n.pitch).min().unwrap_or(0);
    let highest = pat.notes.iter().map(|n| n.pitch).max().unwrap_or(0);
    let register = lowest.saturating_sub(5)..=highest.saturating_add(5).min(127);
    let mut notes = pat.notes.clone();
    let mut echoes: Vec<Note> = vec![];
    let (mut changed, mut removed) = (0, 0);
    for (_, id, mut rng, strong) in picked {
        if changed + removed + echoes.len() >= count {
            break;
        }
        let Some(at) = notes.iter().position(|n| n.id == id) else { continue };
        let old = notes[at].clone();
        let clear = |n: &Note, itself: bool| {
            let clash = |o: &Note| {
                let overlaps = o.pitch == n.pitch && o.start < n.end() && n.start < o.end();
                overlaps || role.is_mono() && o.start == n.start
            };
            n.start < len
                && register.contains(&n.pitch)
                && !keep.touches(n.start, n.end())
                && !notes.iter().filter(|o| !itself || o.id != id).chain(&echoes).any(clash)
        };
        // Some ideas do not fit some notes, so allow a few attempts.
        let edit = (0..6).find_map(|_| {
            rng.pick(Op::choices(role)).propose(&old, key, step, lowest, strong).filter(|e| match e {
                Edit::Change(n) if (n.start, n.pitch) == (old.start, old.pitch) => *n != old,
                Edit::Change(n) => clear(n, true),
                Edit::Add(n) => clear(n, false) && notes.len() + echoes.len() < MAX_NOTES,
                Edit::Remove => notes.len() > 2,
            })
        });
        match edit {
            Some(Edit::Change(n)) => {
                notes[at] = n;
                changed += 1;
            }
            Some(Edit::Add(n)) => echoes.push(n),
            Some(Edit::Remove) => {
                notes.remove(at);
                removed += 1;
            }
            None => {}
        }
    }
    let report = GenReport { track, pattern, added: echoes.len(), removed, kept: notes.len() - changed, changed };
    for mut n in echoes {
        n.id = NoteId(p.fresh());
        notes.push(n);
    }
    let pat = p.track_mut(track).and_then(|t| t.pattern_mut(pattern)).ok_or(GenError::MissingPattern)?;
    pat.notes = notes;
    pat.sort();
    Ok(report)
}
