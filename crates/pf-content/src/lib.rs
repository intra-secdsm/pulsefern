//! Factory content: presets, procedurally synthesized samples and one arranged
//! starter project per genre. The music is written in a small text notation,
//! described in `docs/content.md`.
//!
//! Nothing here can panic on bad content: mistakes in the tables are collected
//! while building and reported by the tests.
mod digital;
mod notation;
mod presets;
mod samples;
mod starters;

pub use presets::{Preset, presets};
pub use samples::{BreakRhythm, add_sample, break_rhythm, samples};

use pf_model::{Genre, Project};

/// The arranged starter project of a genre.
pub fn starter(g: Genre) -> Project {
    starters::score(g).finish().0
}

/// The project shown on first launch. Its first scene is the full groove, so
/// pressing play is immediately rewarding.
pub fn demo() -> Project {
    starters::demo().finish().0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn content_has_no_notation_mistakes() {
        let mut bad = vec![];
        for (name, score) in
            Genre::ALL.iter().map(|g| (g.name(), starters::score(*g))).chain([("demo", starters::demo())])
        {
            let marked = score.marked;
            let (p, errors) = score.finish();
            bad.extend(errors.iter().map(|e| format!("{name}: {e}")));
            bad.extend(p.validate().err().map(|e| format!("{name}: {e}")));
            // Independent of the parser: only notes marked `n` may leave the key.
            let outside = p
                .tracks
                .iter()
                .filter(|t| !t.instrument.is_drum() && t.instrument.sample.is_none())
                .flat_map(|t| &t.patterns)
                .flat_map(|x| &x.notes)
                .filter(|n| !p.key.contains(n.pitch))
                .count();
            if outside != marked {
                bad.push(format!("{name}: {outside} notes outside the key, {marked} marked"));
            }
        }
        assert!(bad.is_empty(), "\n{}", bad.join("\n"));
    }
}
