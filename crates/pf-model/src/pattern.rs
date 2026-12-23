use crate::{Key, STEP, Target, hash64};
use serde::{Deserialize, Serialize};

macro_rules! ids {
    ($($name:ident),*) => {$(
        #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
        #[serde(transparent)]
        pub struct $name(pub u64);
    )*};
}
ids!(
    TrackId, PatternId, SceneId, SectionId, AssetId, NoteId, SlotId
);

pub const MAX_LOCKS: usize = 8;
pub const MAX_NOTES: usize = 4096;
pub const MAX_STEPS: u32 = 256;
pub const MAX_RATCHET: u8 = 8;
/// Microtiming limit in ticks (half a sixteenth either way).
pub const MAX_MICRO: i16 = 120;

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Lock {
    pub target: Target,
    pub value: f32,
}

/// One event. Every editor shows and edits this same structure.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Note {
    pub id: NoteId,
    /// Position in ticks from the pattern start, before swing and microtiming.
    pub start: u32,
    pub len: u32,
    /// MIDI pitch; on drum tracks, the lane number.
    pub pitch: u8,
    pub vel: u8,
    /// Chance of playing, in percent.
    pub prob: u8,
    pub accent: bool,
    pub glide: bool,
    /// Offset in ticks, applied after swing.
    pub micro: i16,
    /// Number of evenly spaced hits across the note length.
    pub ratchet: u8,
    /// Pitch slide in semitones reached at the end of the note.
    pub slide: i8,
    pub locks: Vec<Lock>,
}

impl Note {
    pub fn new(start: u32, len: u32, pitch: u8) -> Self {
        Self {
            id: NoteId(0),
            start,
            len,
            pitch,
            vel: 100,
            prob: 100,
            accent: false,
            glide: false,
            micro: 0,
            ratchet: 1,
            slide: 0,
            locks: Vec::new(),
        }
    }
    pub fn end(&self) -> u32 {
        self.start.saturating_add(self.len)
    }
    pub fn lock(&self, t: Target) -> Option<f32> {
        self.locks.iter().find(|l| l.target == t).map(|l| l.value)
    }
    /// Set or clear a lock. Returns false when the note already holds the maximum.
    pub fn set_lock(&mut self, t: Target, v: Option<f32>) -> bool {
        let at = self.locks.iter().position(|l| l.target == t);
        match (at, v) {
            (Some(i), Some(v)) => self.locks[i].value = v,
            (Some(i), None) => {
                self.locks.remove(i);
            }
            (None, Some(v)) if self.locks.len() < MAX_LOCKS => self.locks.push(Lock {
                target: t,
                value: v,
            }),
            (None, Some(_)) => return false,
            (None, None) => {}
        }
        true
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct AutoPoint {
    pub tick: u32,
    pub value: f32,
}

/// Breakpoint automation inside a pattern, linear between points.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct AutoLane {
    pub target: Target,
    pub points: Vec<AutoPoint>,
}

impl AutoLane {
    pub fn value_at(&self, tick: u32) -> Option<f32> {
        let i = self.points.partition_point(|p| p.tick <= tick);
        match (i.checked_sub(1).map(|i| self.points[i]), self.points.get(i)) {
            (Some(a), Some(b)) => {
                let t = (tick - a.tick) as f32 / (b.tick - a.tick).max(1) as f32;
                Some(a.value + (b.value - a.value) * t)
            }
            (Some(a), None) => Some(a.value),
            (None, Some(b)) => Some(b.value),
            (None, None) => None,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Pattern {
    pub id: PatternId,
    pub name: String,
    /// Loop length in grid steps.
    pub steps: u32,
    /// Ticks per grid step.
    pub step_ticks: u32,
    /// Kept sorted by start, then pitch, then id.
    pub notes: Vec<Note>,
    pub automation: Vec<AutoLane>,
}

impl Pattern {
    /// Grid resolutions offered by the editors.
    pub const GRIDS: [(&'static str, u32); 7] = [
        ("1/4", 960),
        ("1/8", 480),
        ("1/8T", 320),
        ("1/16", 240),
        ("1/16T", 160),
        ("1/32", 120),
        ("1/64", 60),
    ];

    pub fn new(id: PatternId, name: impl Into<String>, steps: u32) -> Self {
        Self {
            id,
            name: name.into(),
            steps,
            step_ticks: STEP,
            notes: Vec::new(),
            automation: Vec::new(),
        }
    }
    pub fn len_ticks(&self) -> u32 {
        self.steps * self.step_ticks
    }
    pub fn sort(&mut self) {
        self.notes.sort_by_key(|n| (n.start, n.pitch, n.id));
    }
    pub fn note(&self, id: NoteId) -> Option<&Note> {
        self.notes.iter().find(|n| n.id == id)
    }
    pub fn note_mut(&mut self, id: NoteId) -> Option<&mut Note> {
        self.notes.iter_mut().find(|n| n.id == id)
    }
    /// First note of `pitch` starting inside grid step `step`.
    pub fn at_step(&self, step: u32, pitch: u8) -> Option<&Note> {
        let (a, b) = (step * self.step_ticks, (step + 1) * self.step_ticks);
        self.notes
            .iter()
            .find(|n| n.pitch == pitch && (a..b).contains(&n.start))
    }
    /// Notes beyond the loop end are kept but silent, so shortening is lossless.
    pub fn hidden_notes(&self) -> usize {
        let l = self.len_ticks();
        self.notes.iter().filter(|n| n.start >= l).count()
    }

    fn each(&mut self, sel: &[NoteId], f: impl FnMut(&mut Note)) {
        self.notes
            .iter_mut()
            .filter(|n| sel.is_empty() || sel.contains(&n.id))
            .for_each(f);
        self.sort();
    }
    // Region operations: an empty selection means the whole pattern.
    pub fn transpose(&mut self, sel: &[NoteId], semis: i32) {
        self.each(sel, |n| {
            n.pitch = (n.pitch as i32 + semis).clamp(0, 127) as u8
        });
    }
    pub fn transpose_in_key(&mut self, sel: &[NoteId], key: Key, degrees: i32) {
        self.each(sel, |n| n.pitch = key.transpose(n.pitch, degrees));
    }
    pub fn rotate(&mut self, sel: &[NoteId], steps: i32) {
        let len = self.len_ticks() as i64;
        let by = steps as i64 * self.step_ticks as i64;
        self.each(sel, |n| {
            if (n.start as i64) < len {
                n.start = (n.start as i64 + by).rem_euclid(len) as u32;
            }
        });
    }
    pub fn reverse(&mut self, sel: &[NoteId]) {
        let len = self.len_ticks();
        self.each(sel, |n| {
            if n.start < len {
                n.start = len.saturating_sub(n.end());
            }
        });
    }
    pub fn quantize(&mut self, sel: &[NoteId], grid: u32) {
        let (g, len) = (grid.max(1), self.len_ticks());
        self.each(sel, |n| {
            if n.start < len {
                let q = (n.start + g / 2) / g * g;
                n.start = if q >= len { 0 } else { q };
            }
            n.micro = 0;
        });
    }
    pub fn humanize(&mut self, sel: &[NoteId], ticks: i16, vel: i32, seed: u64) {
        self.each(sel, |n| {
            let h = hash64(&[seed, n.id.0]);
            let a = (h & 0xffff) as i32 * 2 - 0xffff;
            let b = (h >> 16 & 0xffff) as i32 * 2 - 0xffff;
            n.micro = (n.micro as i32 + a * ticks as i32 / 0xffff)
                .clamp(-MAX_MICRO as i32, MAX_MICRO as i32) as i16;
            n.vel = (n.vel as i32 + b * vel / 0xffff).clamp(1, 127) as u8;
        });
    }
    pub fn clear(&mut self, sel: &[NoteId]) {
        self.notes
            .retain(|n| !sel.is_empty() && !sel.contains(&n.id));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pat() -> Pattern {
        let mut p = Pattern::new(PatternId(1), "t", 16);
        for (i, s) in [0u32, 4, 7, 15].iter().enumerate() {
            let mut n = Note::new(s * STEP, STEP, 40 + i as u8);
            n.id = NoteId(i as u64 + 1);
            p.notes.push(n);
        }
        p
    }

    #[test]
    fn rotate_and_reverse_are_invertible() {
        let a = pat();
        let mut b = a.clone();
        b.rotate(&[], 5);
        assert_ne!(a, b);
        b.rotate(&[], -5);
        assert_eq!(a, b);
        b.reverse(&[]);
        assert_eq!(b.notes[0].start, 0);
        b.reverse(&[]);
        assert_eq!(a, b);
    }

    #[test]
    fn selection_limits_edits() {
        let mut p = pat();
        p.transpose(&[NoteId(2)], 12);
        assert_eq!(p.note(NoteId(2)).unwrap().pitch, 53);
        assert_eq!(p.note(NoteId(1)).unwrap().pitch, 40);
        p.clear(&[NoteId(1)]);
        assert_eq!(p.notes.len(), 3);
    }

    #[test]
    fn locks_are_bounded_and_automation_interpolates() {
        let mut n = Note::new(0, STEP, 60);
        for i in 0..MAX_LOCKS as u16 {
            assert!(n.set_lock(Target::Inst(i), Some(1.0)));
        }
        assert!(!n.set_lock(Target::Inst(99), Some(1.0)));
        assert!(n.set_lock(Target::Inst(0), None));
        assert_eq!(n.locks.len(), MAX_LOCKS - 1);
        let l = AutoLane {
            target: Target::Strip(0),
            points: vec![
                AutoPoint {
                    tick: 100,
                    value: 0.0,
                },
                AutoPoint {
                    tick: 200,
                    value: 1.0,
                },
            ],
        };
        assert_eq!(l.value_at(0), Some(0.0));
        assert_eq!(l.value_at(150), Some(0.5));
        assert_eq!(l.value_at(900), Some(1.0));
    }
}
