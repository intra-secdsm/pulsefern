//! One arranged project per genre, written in the notation of [`crate::notation`].
mod broken;
mod demo;
mod house;
mod slow;
mod techno;

pub use demo::demo;

use crate::notation::Score;
use pf_model::{Genre, Scale};

pub fn score(g: Genre) -> Score {
    let mut s = match g {
        Genre::DetroitTechno => techno::detroit(g),
        Genre::AcidTechno => techno::acid(g),
        Genre::MinimalTechno => techno::minimal(g),
        Genre::Industrial => techno::industrial(g),
        Genre::Hardcore => techno::hardcore(g),
        Genre::ChicagoHouse => house::chicago(g),
        Genre::DeepHouse => house::deep(g),
        Genre::Trance => house::trance(g),
        Genre::ProgressiveHouse => house::progressive(g),
        Genre::Electro => broken::electro(g),
        Genre::DrumAndBass => broken::drum_and_bass(g),
        Genre::Jungle => broken::jungle(g),
        Genre::Dubstep => broken::dubstep(g),
        Genre::UkGarage => broken::uk_garage(g),
        Genre::Breakbeat => broken::breakbeat(g),
        Genre::Synthwave => slow::synthwave(g),
        Genre::Idm => slow::idm(g),
        Genre::Ambient => slow::ambient(g),
        Genre::Downtempo => slow::downtempo(g),
        Genre::TripHop => slow::trip_hop(g),
    };
    s.p.notes = about(g).into();
    s
}

/// What to listen for and where to start editing, shown as the project notes.
fn about(g: Genre) -> &'static str {
    match g {
        Genre::DetroitTechno => "Minor-ninth stabs step down over a bass that answers the kick. Try the stab cutoff.",
        Genre::AcidTechno => {
            "One sliding, accented line mutates bar by bar; a twelve-step second line drifts against it."
        }
        Genre::ChicagoHouse => "Swung hats, claps and a Dorian piano vamp. An off-beat organ joins it for the peak.",
        Genre::DeepHouse => "Four warm seventh and ninth chords move mostly by step above a syncopated sub.",
        Genre::Trance => "Rolling sixteenth bass, chopped chords and an arpeggio; the break opens up before the climb.",
        Genre::ProgressiveHouse => {
            "Two bars per chord. Slow filter automation does the work; the pluck loops every twelve steps."
        }
        Genre::Electro => "A broken machine beat and a resonant robot bass with locked cutoffs. No four-on-the-floor.",
        Genre::DrumAndBass => {
            "Two-step drums under a moving reese; the middle section halves the beat for a throatier bass."
        }
        Genre::Jungle => "One synthesized break is re-ordered by sample-offset locks above a long sine sub.",
        Genre::Dubstep => "Half-time: the snare falls once per bar. The wobble speed is locked note by note.",
        Genre::UkGarage => "Two-step kicks, heavy swing, organ stabs and a bass that slides into the off-beats.",
        Genre::Breakbeat => {
            "A chopped break trades with a drum machine, some of whose kicks land just behind the grid."
        }
        Genre::Synthwave => "Octave bass, long gated snares, brass chords and a detuned lead in B minor.",
        Genre::Industrial => "A relentless sixteenth-note bass grinds against the flat second; the anvil is a sample.",
        Genre::MinimalTechno => {
            "Loops of 7, 12, 14 and 19 steps run against the straight kick, so the groove keeps shifting."
        }
        Genre::Idm => "Fourteen-step drums, triplet ticks, ratchets and chance over a calm Lydian progression.",
        Genre::Ambient => "Slow pads under bells whose loops never line up. Best with the long reverb left alone.",
        Genre::Downtempo => "The chords walk down with the bass; the snare sits a little late.",
        Genre::TripHop => "A dusty sampled beat, an upright-style bass and a G7b9 that pulls back to C minor.",
        Genre::Hardcore => {
            "A distorted kick at 180 with an off-beat bass; the anthem waits for the break and returns in the finale."
        }
    }
}

/// A score at the genre's default tempo.
pub fn new(g: Genre, title: &str, key: &str, scale: Scale, swing: u16) -> Score {
    Score::new(title, g.name(), g.bpm(), key, scale, swing)
}

/// What every starter module needs.
mod prelude {
    pub use super::new;
    pub use crate::notation::{Score, inst, lane, lanes::*, spread, strip};
    pub use pf_model::{
        ArpMode, EffectKind::*, Genre, STEP, Scale, SectionKind::*, drum, sampler, strip::VOLUME, synth,
    };
}
