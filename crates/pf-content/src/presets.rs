//! Factory presets: parameter values that differ from the initial patch.
use crate::notation::lanes::*;
use pf_model::{DRUM_STRIDE, Instrument, InstrumentKind, drum::*};

/// A route of the modulation matrix.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Route {
    pub source: usize,
    pub target: usize,
    pub amount: f32,
    pub both_ways: bool,
}

/// A named instrument setting. Drum presets are complete kits.
#[derive(Debug)]
pub struct Preset {
    pub name: &'static str,
    pub category: &'static str,
    pub kind: InstrumentKind,
    /// Factory sample the preset plays, by its name in [`crate::samples`].
    pub sample: Option<&'static str>,
    /// Added to the level of the instrument, in dB. Set by measurement so that
    /// presets are comparably loud, see `docs/content.md`.
    pub(crate) trim: f32,
    pub(crate) params: &'static [(u16, f32)],
    pub(crate) routes: &'static [Route],
}

impl Preset {
    /// The instrument with every parameter set. Sampler presets still need
    /// their audio: use [`Preset::install`] to add it to a project as well.
    pub fn build(&self) -> Instrument {
        let mut i = Instrument::new(self.kind);
        i.preset = self.name.into();
        for &(id, v) in self.params {
            i.set_param(id, v);
        }
        for (slot, r) in self.routes.iter().enumerate() {
            i.route(slot, r.source, r.target, r.amount, r.both_ways);
        }
        let level = self.kind.level_param() as u16;
        for l in 0..i.lanes.len().max(1) as u16 {
            let id = l * DRUM_STRIDE + level;
            i.set_param(id, i.param(id).unwrap_or(0.0) + self.trim);
        }
        i
    }
}

/// All presets of an instrument, grouped by category.
pub fn presets(kind: InstrumentKind) -> &'static [Preset] {
    match kind {
        InstrumentKind::Drum => KITS,
        InstrumentKind::Bass => BASS,
        InstrumentKind::Poly => POLY,
        InstrumentKind::Sampler => SAMPLER,
        InstrumentKind::Fm => crate::digital::FM,
        InstrumentKind::Wavetable => crate::digital::WAVETABLE,
        InstrumentKind::Granular => crate::digital::GRANULAR,
    }
}

macro_rules! kits {
    ($($cat:literal $name:literal $trim:literal { $($lane:ident: $($p:ident $v:expr),*;)* })*) => {
        &[$(Preset {
            name: $name,
            category: $cat,
            kind: InstrumentKind::Drum,
            sample: None,
            trim: $trim,
            params: &[$($((($lane as u16) * DRUM_STRIDE + $p as u16, $v),)*)*],
            routes: &[],
        }),*]
    };
}

static KITS: &[Preset] = kits! {
    "Techno" "Motor Room" -0.6 {
        K: TUNE 2.0, DECAY 0.5, SWEEP 0.5, SWEEP_TIME 0.03, SNAP 0.4, TONE 0.35, DRIVE 0.25;
        S: TUNE 1.0, DECAY 0.17, TONE 0.6, SNAP 0.6, DRIVE 0.3, LEVEL -5.0;
        C: DECAY 0.26, TONE 0.55, DRIVE 0.3, LEVEL -3.0;
        H: TUNE 1.0, DECAY 0.05, SNAP 0.35, LEVEL -7.0;
        O: TUNE 1.0, DECAY 0.3, SNAP 0.35;
        R: TUNE 2.0, DECAY 0.05, TONE 0.6, LEVEL -5.0;
        L: TUNE -3.0, DECAY 0.3;
        T: TUNE 5.0, DECAY 0.22;
        A: DECAY 0.07, SNAP 0.7, LEVEL -7.0;
    }
    "Techno" "Warehouse" -2.5 {
        K: TUNE 1.0, DECAY 0.62, SWEEP 0.65, SWEEP_TIME 0.045, SNAP 0.55, TONE 0.5, DRIVE 0.45;
        S: TUNE 3.0, DECAY 0.22, TONE 0.7, SNAP 0.75, DRIVE 0.3;
        C: DECAY 0.34, TONE 0.7, DRIVE 0.3;
        H: TUNE 3.0, DECAY 0.045, TONE 0.7, SNAP 0.5, LEVEL -7.0;
        O: TUNE 3.0, DECAY 0.42, TONE 0.7, SNAP 0.5;
        R: TUNE -2.0, DECAY 0.08, DRIVE 0.4;
        L: TUNE -7.0, DECAY 0.45, DRIVE 0.3;
        T: TUNE 2.0, DECAY 0.35, DRIVE 0.3;
        Y: DECAY 2.2, TONE 0.7;
        Z: TUNE 7.0, DECAY 0.25, SWEEP 0.8;
        A: LEVEL -7.0;
    }
    "Techno" "Pinpoint" 2.4 {
        K: LEVEL -1.0, TUNE 4.0, DECAY 0.28, SWEEP 0.35, SWEEP_TIME 0.015, SNAP 0.25, TONE 0.1;
        S: TUNE 7.0, DECAY 0.07, TONE 0.8, SNAP 0.4, DRIVE 0.3, LEVEL -5.0;
        C: DECAY 0.09, TONE 0.9, DRIVE 0.3, LEVEL -2.0;
        H: TUNE 5.0, DECAY 0.02, TONE 0.9, SNAP 0.2, LEVEL -3.0;
        O: TUNE 5.0, DECAY 0.12, TONE 0.9, SNAP 0.2, LEVEL -6.0;
        R: TUNE 9.0, DECAY 0.025, TONE 0.8, LEVEL -5.0;
        L: TUNE 0.0, DECAY 0.14, SWEEP 0.2;
        T: TUNE 9.0, DECAY 0.1, SWEEP 0.2;
        Y: DECAY 0.7, TONE 0.9;
        B: TUNE 7.0, DECAY 0.07;
        A: DECAY 0.03, SNAP 0.9, LEVEL -5.0;
        Z: TUNE 12.0, DECAY 0.05, SWEEP 0.3;
    }
    "Hard" "Foundry" -1.1 {
        K: TUNE 0.0, DECAY 0.4, SWEEP 0.8, SWEEP_TIME 0.03, SNAP 0.9, TONE 0.8, DRIVE 0.65;
        S: TUNE -3.0, DECAY 0.3, TONE 0.35, SNAP 0.6, DRIVE 0.75;
        C: DECAY 0.4, TONE 0.3, DRIVE 0.65;
        H: TUNE -5.0, DECAY 0.06, TONE 0.4, SNAP 0.1, DRIVE 0.4;
        O: TUNE -5.0, DECAY 0.3, TONE 0.4, SNAP 0.1, DRIVE 0.4;
        R: TUNE -9.0, DECAY 0.16, TONE 0.9, DRIVE 0.6;
        L: TUNE -9.0, DECAY 0.35, DRIVE 0.6;
        T: TUNE -1.0, DECAY 0.3, DRIVE 0.6;
        Y: TUNE -7.0, DECAY 1.3, SNAP 0.1, LEVEL -8.0;
        B: TUNE -10.0, DECAY 0.4, DRIVE 0.5;
        Z: TUNE -4.0, DECAY 0.2, TONE 0.9, DRIVE 0.6;
        A: LEVEL -8.0;
    }
    "Hard" "Overdrive" -1.8 {
        K: TUNE 2.0, DECAY 0.55, SWEEP 0.9, SWEEP_TIME 0.075, SNAP 0.6, TONE 0.9, DRIVE 1.0;
        S: TUNE 5.0, DECAY 0.2, TONE 0.7, SNAP 0.7, DRIVE 0.7;
        C: DECAY 0.3, TONE 0.8, DRIVE 0.7;
        H: TUNE 2.0, DECAY 0.035, TONE 0.8, SNAP 0.7, LEVEL -7.0;
        O: TUNE 2.0, DECAY 0.18, TONE 0.8, SNAP 0.7;
        R: TUNE 4.0, DECAY 0.06, DRIVE 0.7;
        L: TUNE -4.0, DECAY 0.3, DRIVE 0.9;
        T: TUNE 6.0, DECAY 0.22, DRIVE 0.9;
        Y: DECAY 1.8, TONE 0.8;
        Z: TUNE 12.0, DECAY 0.3, SWEEP 1.0, DRIVE 0.6;
        A: LEVEL -7.0;
    }
    "House" "Jack Works" 0.7 {
        K: TUNE 3.0, DECAY 0.45, SWEEP 0.45, SWEEP_TIME 0.025, SNAP 0.5, TONE 0.25, DRIVE 0.15;
        S: TUNE 2.0, DECAY 0.15, SNAP 0.55, DRIVE 0.3, LEVEL -5.0;
        C: DECAY 0.3, TONE 0.45, DRIVE 0.3, LEVEL -3.0;
        H: DECAY 0.06, TONE 0.45, SNAP 0.3, LEVEL -7.0;
        O: DECAY 0.42, TONE 0.45, SNAP 0.3;
        R: TUNE 0.0, DECAY 0.045;
        L: TUNE -2.0, DECAY 0.32, SWEEP 0.7;
        T: TUNE 6.0, DECAY 0.26, SWEEP 0.7;
        B: TUNE 0.0, DECAY 0.22;
        A: DECAY 0.1, TONE 0.4, LEVEL -8.0;
    }
    "House" "Velvet Floor" 2.2 {
        K: LEVEL -1.0, TUNE 1.0, DECAY 0.36, SWEEP 0.3, SWEEP_TIME 0.02, SNAP 0.12, TONE 0.05;
        S: TUNE -1.0, DECAY 0.13, TONE 0.25, SNAP 0.4, DRIVE 0.3, LEVEL -3.0;
        C: DECAY 0.2, TONE 0.2, DRIVE 0.3, LEVEL -1.0;
        H: TUNE -2.0, DECAY 0.035, TONE 0.25, SNAP 0.6;
        O: TUNE -2.0, DECAY 0.22, TONE 0.25, SNAP 0.6;
        R: TUNE -3.0, DECAY 0.04, TONE 0.2;
        L: TUNE -4.0, DECAY 0.22, SNAP 0.1;
        T: TUNE 3.0, DECAY 0.18, SNAP 0.1;
        Y: DECAY 1.1, TONE 0.2;
        A: DECAY 0.09, TONE 0.15, SNAP 0.2, LEVEL -6.0;
    }
    "House" "Skyline" -0.3 {
        K: TUNE 3.0, DECAY 0.4, SWEEP 0.7, SWEEP_TIME 0.022, SNAP 0.7, TONE 0.4, DRIVE 0.3;
        S: TUNE 4.0, DECAY 0.2, TONE 0.8, SNAP 0.7, DRIVE 0.3, LEVEL -5.0;
        C: DECAY 0.36, TONE 0.8, DRIVE 0.3, LEVEL -5.0;
        H: TUNE 4.0, DECAY 0.04, TONE 0.8, LEVEL -7.0;
        O: TUNE 4.0, DECAY 0.24, TONE 0.8;
        L: TUNE -1.0, DECAY 0.3;
        T: TUNE 7.0, DECAY 0.22;
        Y: DECAY 2.8, TONE 0.8;
        A: DECAY 0.06, TONE 0.8, SNAP 0.8, LEVEL -8.0;
        Z: TUNE 5.0, DECAY 0.5, SWEEP 0.5, SWEEP_TIME 0.15;
    }
    "Electro" "Round Eight" -0.9 {
        K: TUNE -1.0, DECAY 1.1, SWEEP 0.25, SWEEP_TIME 0.02, SNAP 0.2, TONE 0.1, DRIVE 0.1;
        S: TUNE 0.0, DECAY 0.16, TONE 0.45, SNAP 0.35, DRIVE 0.3, LEVEL -5.0;
        C: DECAY 0.24, TONE 0.6, DRIVE 0.3, LEVEL -3.0;
        H: TUNE 0.0, DECAY 0.045, TONE 0.6, SNAP 0.0, LEVEL -3.0;
        O: TUNE 0.0, DECAY 0.38, TONE 0.6, SNAP 0.0, LEVEL -7.0;
        R: TUNE 1.0, DECAY 0.03, TONE 0.7, LEVEL -4.0;
        L: TUNE -6.0, DECAY 0.5, SWEEP 0.15, SNAP 0.1;
        T: TUNE 1.0, DECAY 0.4, SWEEP 0.15, SNAP 0.1;
        Y: DECAY 1.9, SNAP 0.0;
        B: DECAY 0.25;
        A: DECAY 0.06, SNAP 0.6, LEVEL -6.0;
    }
    "Electro" "Robot Shop" -2.0 {
        K: TUNE 1.0, DECAY 0.6, SWEEP 0.6, SWEEP_TIME 0.05, SNAP 0.35, TONE 0.4, DRIVE 0.4;
        S: TUNE 2.0, DECAY 0.24, TONE 0.85, SNAP 0.55, DRIVE 0.2;
        C: DECAY 0.3, TONE 0.9, DRIVE 0.3, LEVEL -5.0;
        H: TUNE 7.0, DECAY 0.03, TONE 0.8, SNAP 0.0, LEVEL 0.0;
        O: TUNE 7.0, DECAY 0.2, TONE 0.8, SNAP 0.0, LEVEL -4.0;
        R: TUNE 6.0, DECAY 0.04, LEVEL -5.0;
        L: TUNE -5.0, DECAY 0.4, SWEEP 0.9;
        T: TUNE 4.0, DECAY 0.35, SWEEP 0.9;
        B: TUNE 4.0, DECAY 0.14;
        Z: TUNE 0.0, DECAY 0.22, SWEEP 0.9, SWEEP_TIME 0.05;
        A: LEVEL -7.0;
    }
    "Electro" "Shortwave" 1.1 {
        K: TUNE 5.0, DECAY 0.22, SWEEP 1.0, SWEEP_TIME 0.012, SNAP 0.8, TONE 0.7, DRIVE 0.35;
        S: TUNE 10.0, DECAY 0.1, TONE 0.9, SNAP 0.8, DRIVE 0.4;
        C: TUNE 5.0, DECAY 0.06, TONE 1.0, DRIVE 0.3, LEVEL -3.0;
        H: TUNE 12.0, DECAY 0.015, TONE 1.0, SNAP 0.1, LEVEL 7.0;
        O: TUNE -8.0, DECAY 0.16, TONE 0.2, SNAP 0.0, LEVEL -5.0;
        R: TUNE 14.0, DECAY 0.03, TONE 1.0, LEVEL -4.0;
        L: TUNE 2.0, DECAY 0.2, SWEEP 1.0, SWEEP_TIME 0.08;
        T: TUNE 14.0, DECAY 0.12, SWEEP 1.0;
        Y: TUNE 6.0, DECAY 0.9, SNAP 0.0, LEVEL -8.0;
        B: TUNE 11.0, DECAY 0.06;
        A: TUNE 6.0, DECAY 0.03, SNAP 1.0, LEVEL -7.0;
        Z: TUNE 16.0, DECAY 0.09, SWEEP 0.6, TONE 1.0;
    }
    "Breaks" "Tight Break" 1.0 {
        K: TUNE 4.0, DECAY 0.24, SWEEP 0.55, SWEEP_TIME 0.02, SNAP 0.6, TONE 0.4, DRIVE 0.4;
        S: TUNE 3.0, DECAY 0.19, TONE 0.6, SNAP 0.5, DRIVE 0.45;
        C: DECAY 0.16, TONE 0.7, DRIVE 0.3, LEVEL -3.0;
        H: TUNE 2.0, DECAY 0.045, TONE 0.6, SNAP 0.6, LEVEL -8.0;
        O: TUNE 2.0, DECAY 0.22, TONE 0.6, SNAP 0.6;
        R: TUNE 3.0, DECAY 0.05;
        L: TUNE -2.0, DECAY 0.22;
        T: TUNE 6.0, DECAY 0.18;
        Y: DECAY 1.4, SNAP 0.6;
        A: DECAY 0.05, SNAP 0.8, LEVEL -7.0;
    }
    "Breaks" "Two-Step" 1.6 {
        K: TUNE 4.0, DECAY 0.3, SWEEP 0.4, SWEEP_TIME 0.018, SNAP 0.45, TONE 0.2, DRIVE 0.15;
        S: TUNE 6.0, DECAY 0.11, TONE 0.7, SNAP 0.6, DRIVE 0.3, LEVEL -5.0;
        C: TUNE 2.0, DECAY 0.17, TONE 0.75, DRIVE 0.3, LEVEL -4.0;
        H: TUNE 4.0, DECAY 0.03, TONE 0.75, SNAP 0.4, LEVEL -5.0;
        O: TUNE 4.0, DECAY 0.15, TONE 0.75, SNAP 0.4, LEVEL -7.0;
        R: TUNE 5.0, DECAY 0.035, TONE 0.7, LEVEL -4.0;
        L: TUNE 0.0, DECAY 0.16;
        T: TUNE 8.0, DECAY 0.13;
        B: TUNE 5.0, DECAY 0.09;
        A: TUNE 2.0, DECAY 0.045, SNAP 0.7, LEVEL -6.0;
    }
    "Breaks" "Dust Room" 0.2 {
        K: TUNE 2.0, DECAY 0.3, SWEEP 0.35, SWEEP_TIME 0.03, SNAP 0.3, TONE 0.3, DRIVE 0.55;
        S: TUNE -2.0, DECAY 0.23, TONE 0.15, SNAP 0.5, DRIVE 0.6;
        C: TUNE -4.0, DECAY 0.22, TONE 0.2, DRIVE 0.4, LEVEL -3.0;
        H: TUNE -6.0, DECAY 0.05, TONE 0.15, SNAP 0.7, DRIVE 0.4;
        O: TUNE -6.0, DECAY 0.26, TONE 0.15, SNAP 0.7, DRIVE 0.4, LEVEL -13.0;
        R: TUNE -5.0, DECAY 0.05, TONE 0.2;
        L: TUNE -6.0, DECAY 0.3, DRIVE 0.4;
        T: TUNE 1.0, DECAY 0.24, DRIVE 0.4;
        Y: TUNE -5.0, DECAY 1.2, TONE 0.1, SNAP 0.6;
        A: TUNE -5.0, DECAY 0.08, TONE 0.2, SNAP 0.4, LEVEL -6.0;
    }
    "Bass music" "Concrete" -2.1 {
        K: TUNE 1.0, DECAY 0.5, SWEEP 0.75, SWEEP_TIME 0.04, SNAP 0.7, TONE 0.45, DRIVE 0.5;
        S: TUNE 0.0, DECAY 0.38, TONE 0.5, SNAP 0.65, DRIVE 0.5;
        C: DECAY 0.5, TONE 0.5, DRIVE 0.3, LEVEL -4.0;
        H: TUNE 1.0, DECAY 0.04, TONE 0.7, SNAP 0.8;
        O: TUNE 1.0, DECAY 0.4, TONE 0.7, SNAP 0.8;
        R: TUNE -1.0, DECAY 0.07, TONE 0.7, LEVEL -5.0;
        L: TUNE -8.0, DECAY 0.6;
        T: TUNE 0.0, DECAY 0.45;
        Y: DECAY 2.6;
        Z: TUNE -5.0, DECAY 0.6, SWEEP 0.7, SWEEP_TIME 0.2;
        A: LEVEL -7.0;
    }
    "Synth" "Neon Gate" 0.2 {
        K: TUNE 2.0, DECAY 0.38, SWEEP 0.5, SWEEP_TIME 0.03, SNAP 0.6, TONE 0.3, DRIVE 0.2;
        S: TUNE -2.0, DECAY 0.55, TONE 0.4, SNAP 0.6, DRIVE 0.3;
        C: DECAY 0.45, TONE 0.4, DRIVE 0.3, LEVEL -5.0;
        H: DECAY 0.05, TONE 0.5, SNAP 0.6;
        O: DECAY 0.28, TONE 0.5, SNAP 0.6;
        L: TUNE -4.0, DECAY 0.7, SWEEP 0.9, SWEEP_TIME 0.12;
        T: TUNE 3.0, DECAY 0.6, SWEEP 0.9, SWEEP_TIME 0.12;
        Y: DECAY 2.4;
        A: DECAY 0.05, LEVEL -4.0;
        R: LEVEL -5.0;
    }
    "Synth" "Fog" 0.5 {
        K: TUNE -3.0, DECAY 0.8, SWEEP 0.12, SWEEP_TIME 0.05, SNAP 0.02, TONE 0.0;
        S: TUNE -5.0, DECAY 0.35, TONE 0.05, SNAP 0.85, LEVEL -9.0;
        C: DECAY 0.4, TONE 0.05, LEVEL -5.0;
        H: TUNE -3.0, DECAY 0.09, TONE 0.3, SNAP 0.9, LEVEL -14.0;
        O: TUNE -3.0, DECAY 0.8, TONE 0.3, SNAP 0.9, LEVEL -17.0;
        R: TUNE -8.0, DECAY 0.12, TONE 0.05, LEVEL -9.0;
        L: TUNE -9.0, DECAY 0.9, SWEEP 0.1, SNAP 0.0;
        T: TUNE 0.0, DECAY 0.7, SWEEP 0.1, SNAP 0.0;
        Y: TUNE -4.0, DECAY 3.5, TONE 0.3, LEVEL -14.0;
        B: TUNE 9.0, DECAY 0.8, LEVEL -16.0;
        A: DECAY 0.25, TONE 0.1, SNAP 0.0, LEVEL -14.0;
        Z: TUNE -7.0, DECAY 1.2, SWEEP 0.2, SWEEP_TIME 0.25, LEVEL -12.0;
    }
};

mod synths {
    use super::Preset;
    use pf_model::{InstrumentKind, synth::*};

    // Oscillator waves other than the saw, which is the default.
    const PULSE: f32 = 1.0;
    const TRI: f32 = 2.0;
    const SINE: f32 = 3.0;
    // Filter types.
    const LP12: f32 = 1.0;
    const HP: f32 = 2.0;
    const BP: f32 = 3.0;
    // LFO shapes, targets and synced divisions.
    const SQUARE: f32 = 2.0;
    const RAMP: f32 = 3.0;
    const RANDOM: f32 = 4.0;
    const PITCH: f32 = 1.0;
    const AMP: f32 = 2.0;
    const PWIDTH: f32 = 3.0;
    const PANNING: f32 = 4.0;
    const D16: f32 = 2.0;
    const D8T: f32 = 3.0;
    const D8: f32 = 5.0;
    const D4: f32 = 8.0;
    const BAR: f32 = 11.0;
    const ON: f32 = 1.0;

    macro_rules! synths {
        ($kind:ident; $($cat:literal $name:literal $trim:literal { $($p:ident $v:expr),* $(,)? })*) => {
            &[$(Preset {
                name: $name,
                category: $cat,
                kind: InstrumentKind::$kind,
                sample: None,
                trim: $trim,
                params: &[$(($p as u16, $v)),*],
                routes: &[],
            }),*]
        };
    }

    pub static BASS: &[Preset] = synths! { Bass;
        "Sub" "Deep Sine" -5.0 {
            OSC1_WAVE SINE, CUTOFF 900.0, FILTER_ENV 0.0, RESONANCE 0.0, FILTER_DRIVE 0.25, A_ATTACK 0.006,
            A_SUSTAIN 0.9, A_RELEASE 0.12, VELOCITY 0.3, GLIDE 0.08
        }
        "Sub" "Round Sub" -2.5 {
            OSC1_WAVE TRI, SUB 0.5, CUTOFF 380.0, FILTER_ENV 0.12, RESONANCE 0.05, F_DECAY 0.4, A_ATTACK 0.005,
            A_SUSTAIN 0.85, A_RELEASE 0.1, VELOCITY 0.35
        }
        "Sub" "Long Boom" -1.6 {
            OSC1_WAVE SINE, CUTOFF 1600.0, FILTER_ENV 0.0, FILTER_DRIVE 0.5, A_DECAY 2.6, A_SUSTAIN 0.0,
            A_RELEASE 0.5, GLIDE 0.09
        }
        "Sub" "Warm Floor" -0.6 {
            OSC1_WAVE TRI, OSC2_WAVE PULSE, OSC_MIX 0.25, SUB 0.6, CUTOFF 420.0, FILTER_ENV 0.16, FILTER_DRIVE 0.4,
            A_DECAY 0.5, A_SUSTAIN 0.7, A_RELEASE 0.09
        }
        "Acid" "Acid Saw" -0.5 {
            CUTOFF 320.0, RESONANCE 0.78, FILTER_ENV 0.5, F_DECAY 0.38, F_SUSTAIN 0.0, KEY_TRACK 0.2,
            FILTER_DRIVE 0.35, A_DECAY 0.8, A_SUSTAIN 0.6, A_RELEASE 0.04, ACCENT 1.0, VELOCITY 0.2, GLIDE 0.07
        }
        "Acid" "Acid Square" -3.1 {
            OSC1_WAVE PULSE, CUTOFF 290.0, RESONANCE 0.72, FILTER_ENV 0.46, F_DECAY 0.28, F_SUSTAIN 0.0,
            KEY_TRACK 0.2, FILTER_DRIVE 0.3, A_DECAY 0.7, A_SUSTAIN 0.5, A_RELEASE 0.04, ACCENT 1.0, VELOCITY 0.2,
            GLIDE 0.08
        }
        "Acid" "Rubber Squelch" 4.7 {
            CUTOFF 480.0, RESONANCE 0.6, FILTER_ENV 0.42, F_DECAY 0.16, F_SUSTAIN 0.05, SUB 0.35, A_DECAY 0.4,
            A_SUSTAIN 0.4, A_RELEASE 0.05, ACCENT 0.6, GLIDE 0.06
        }
        "Acid" "Acid Scream" -0.5 {
            OSC2_WAVE PULSE, OSC_MIX 0.35, CUTOFF 620.0, RESONANCE 0.88, FILTER_ENV 0.52, F_DECAY 0.55,
            F_SUSTAIN 0.0, FILTER_DRIVE 0.75, A_SUSTAIN 0.75, A_RELEASE 0.05, ACCENT 1.0, VELOCITY 0.2, GLIDE 0.05
        }
        "Reese" "Slow Reese" -0.7 {
            OSC_MIX 0.5, OSC2_FINE 14.0, SUB 0.45, CUTOFF 720.0, FILTER_ENV 0.0, RESONANCE 0.1, LFO_RATE 0.17,
            LFO_DEPTH 0.18, A_ATTACK 0.01, A_SUSTAIN 1.0, A_RELEASE 0.12, WIDTH 0.15
        }
        "Reese" "Wide Reese" -3.8 {
            OSC_MIX 0.5, OSC2_FINE -11.0, UNISON 3.0, SPREAD 0.35, SUB 0.6, CUTOFF 1500.0, FILTER_ENV 0.0,
            RESONANCE 0.15, FILTER_DRIVE 0.4, A_ATTACK 0.008, A_SUSTAIN 1.0, A_RELEASE 0.1, WIDTH 0.45
        }
        "Reese" "Dark Reese" -4.4 {
            OSC2_WAVE PULSE, OSC_MIX 0.5, OSC2_FINE -19.0, SUB 0.5, CUTOFF 330.0, FILTER_ENV 0.1, F_ATTACK 0.15,
            RESONANCE 0.3, FILTER_DRIVE 0.6, A_ATTACK 0.01, A_SUSTAIN 1.0, A_RELEASE 0.15
        }
        "Groove" "Rubber Line" 8.6 {
            OSC2_WAVE PULSE, OSC_MIX 0.35, CUTOFF 380.0, RESONANCE 0.36, FILTER_ENV 0.36, F_DECAY 0.2, SUB 0.25,
            A_DECAY 0.4, A_SUSTAIN 0.35, A_RELEASE 0.06
        }
        "Groove" "Organ Floor" 2.4 {
            OSC1_WAVE SINE, OSC2_WAVE SINE, OSC_MIX 0.35, OSC2_SEMI 12.0, OSC2_FINE 0.0, SUB 0.3, CUTOFF 3500.0,
            FILTER_ENV 0.0, FILTER_DRIVE 0.35, A_DECAY 0.35, A_SUSTAIN 0.45, A_RELEASE 0.06
        }
        "Groove" "Jack Bass" 8.0 {
            OSC1_WAVE PULSE, PULSE_WIDTH 0.3, OSC_MIX 0.3, OSC2_SEMI 12.0, OSC2_FINE 0.0, SUB 0.4, CUTOFF 300.0,
            RESONANCE 0.2, FILTER_ENV 0.5, F_DECAY 0.09, F_SUSTAIN 0.05, A_DECAY 0.25, A_SUSTAIN 0.2, A_RELEASE 0.05
        }
        "Groove" "Hollow Pulse" 1.4 {
            OSC1_WAVE PULSE, OSC2_WAVE SINE, OSC_MIX 0.45, OSC2_FINE 0.0, PULSE_WIDTH 0.2, CUTOFF 950.0,
            FILTER_ENV 0.2, RESONANCE 0.15, A_SUSTAIN 0.6, A_RELEASE 0.08
        }
        "Groove" "Felt Bass" 2.9 {
            OSC1_WAVE TRI, OSC_MIX 0.15, CUTOFF 420.0, FILTER_ENV 0.2, F_DECAY 0.3, RESONANCE 0.1, A_ATTACK 0.005,
            A_DECAY 1.2, A_SUSTAIN 0.4, A_RELEASE 0.12
        }
        "Groove" "Smoke Upright" 6.4 {
            OSC1_WAVE TRI, OSC2_WAVE SINE, OSC_MIX 0.4, OSC2_FINE 0.0, NOISE 0.04, CUTOFF 460.0, FILTER_ENV 0.4,
            F_DECAY 0.09, F_SUSTAIN 0.05, RESONANCE 0.12, A_DECAY 1.1, A_SUSTAIN 0.2, A_RELEASE 0.18, GLIDE 0.05
        }
        "Pluck" "Pluck Bass" 9.7 {
            SUB 0.4, CUTOFF 260.0, FILTER_ENV 0.55, F_DECAY 0.14, F_SUSTAIN 0.0, A_DECAY 0.32, A_SUSTAIN 0.0,
            A_RELEASE 0.08
        }
        "Pluck" "Rolling Sixteen" 8.1 {
            OSC_MIX 0.45, OSC2_FINE 9.0, SUB 0.5, CUTOFF 430.0, FILTER_ENV 0.36, F_DECAY 0.12, F_SUSTAIN 0.1,
            A_DECAY 0.22, A_SUSTAIN 0.25, A_RELEASE 0.04
        }
        "Pluck" "Pin Drop" 11.1 {
            OSC1_WAVE SINE, OSC2_WAVE TRI, OSC2_SEMI 12.0, OSC2_FINE 0.0, OSC_MIX 0.2, CUTOFF 1200.0,
            FILTER_ENV 0.2, F_DECAY 0.05, A_DECAY 0.24, A_SUSTAIN 0.0, A_RELEASE 0.05
        }
        "Synth" "Octave Runner" 5.1 {
            OSC2_WAVE PULSE, OSC2_SEMI 12.0, OSC2_FINE 5.0, OSC_MIX 0.3, CUTOFF 720.0, FILTER_ENV 0.3, F_DECAY 0.2,
            RESONANCE 0.2, A_DECAY 0.3, A_SUSTAIN 0.5, A_RELEASE 0.05
        }
        "Synth" "Neon Pulse" -2.2 {
            OSC1_WAVE PULSE, OSC_MIX 0.2, PWM 0.6, LFO_RATE 0.45, SUB 0.35, CUTOFF 1100.0, FILTER_ENV 0.15,
            A_SUSTAIN 0.8, A_RELEASE 0.09
        }
        "Synth" "Robot Funk" 6.4 {
            OSC1_WAVE PULSE, OSC_MIX 0.3, OSC2_FINE 3.0, PULSE_WIDTH 0.22, CUTOFF 780.0, RESONANCE 0.62,
            FILTER_ENV 0.4, F_DECAY 0.08, F_SUSTAIN 0.05, FILTER_DRIVE 0.4, A_DECAY 0.25, A_SUSTAIN 0.3, A_RELEASE 0.04, GLIDE 0.05
        }
        "Hard" "Machine Hammer" 10.3 {
            OSC_MIX 0.4, OSC2_SEMI 12.0, OSC2_FINE 4.0, NOISE 0.1, CUTOFF 850.0, FILTER_ENV 0.3, F_DECAY 0.09,
            FILTER_DRIVE 0.6, A_DECAY 0.18, A_SUSTAIN 0.0, A_RELEASE 0.04
        }
        "Hard" "Iron Ostinato" 6.6 {
            OSC1_WAVE PULSE, OSC2_WAVE PULSE, OSC_MIX 0.5, OSC2_SEMI -12.0, OSC2_FINE 6.0, CUTOFF 1100.0,
            RESONANCE 0.3, FILTER_ENV 0.2, F_DECAY 0.12, FILTER_DRIVE 0.85, A_DECAY 0.25, A_SUSTAIN 0.2,
            A_RELEASE 0.04
        }
        "Hard" "Low Hoover" -1.8 {
            OSC2_WAVE PULSE, OSC_MIX 0.5, OSC2_SEMI -12.0, OSC2_FINE 10.0, UNISON 3.0, SPREAD 0.5, PWM 0.8,
            LFO_RATE 3.0, CUTOFF 2300.0, FILTER_ENV 0.1, FILTER_DRIVE 0.4, A_SUSTAIN 0.9, GLIDE 0.14, WIDTH 0.3
        }
        "Wobble" "Wobble Eighth" -3.6 {
            OSC2_WAVE PULSE, OSC_MIX 0.45, OSC2_FINE 8.0, SUB 0.7, CUTOFF 420.0, RESONANCE 0.42, FILTER_ENV 0.0,
            FILTER_DRIVE 0.6, LFO_SYNC ON, LFO_DIV D8, LFO_DEPTH 0.5, LFO_RETRIG ON, A_SUSTAIN 1.0, A_RELEASE 0.08
        }
        "Wobble" "Triplet Chew" -3.3 {
            OSC1_WAVE PULSE, OSC_MIX 0.4, OSC2_SEMI 12.0, SUB 0.7, FILTER_TYPE LP12, CUTOFF 380.0, RESONANCE 0.6,
            FILTER_ENV 0.0, FILTER_DRIVE 0.8, LFO_WAVE RAMP, LFO_SYNC ON, LFO_DIV D8T, LFO_DEPTH 0.45,
            LFO_RETRIG ON, A_SUSTAIN 1.0, A_RELEASE 0.08
        }
        "Wobble" "Throat Sweep" -3.8 {
            OSC1_WAVE PULSE, OSC2_WAVE PULSE, OSC_MIX 0.5, OSC2_FINE -12.0, SUB 0.6, CUTOFF 900.0, RESONANCE 0.5,
            FILTER_ENV 0.0, FILTER_DRIVE 0.9, LFO_SYNC ON, LFO_DIV D4, LFO_DEPTH 0.85, LFO_DEST PWIDTH,
            LFO_RETRIG ON, A_SUSTAIN 1.0, A_RELEASE 0.1
        }
    };

    pub static POLY: &[Preset] = synths! { Poly;
        "Pad" "Slow Horizon" -3.4 {
            OSC_MIX 0.5, OSC2_FINE 12.0, UNISON 2.0, SPREAD 0.3, CUTOFF 950.0, FILTER_ENV 0.15, F_ATTACK 1.5,
            F_DECAY 3.0, F_SUSTAIN 0.5, A_ATTACK 0.9, A_SUSTAIN 0.85, A_RELEASE 2.4, LFO_RATE 0.08, LFO_DEPTH 0.12,
            WIDTH 0.8
        }
        "Pad" "Glass Choir" -5.5 {
            OSC1_WAVE TRI, OSC2_WAVE SINE, OSC2_SEMI 12.0, OSC2_FINE 6.0, OSC_MIX 0.4, NOISE 0.05, CUTOFF 4200.0,
            FILTER_ENV 0.0, A_ATTACK 0.7, A_SUSTAIN 0.9, A_RELEASE 2.8, LFO_RATE 4.6, LFO_DEPTH 0.08,
            LFO_DEST PITCH, WIDTH 0.9
        }
        "Pad" "Night Drive" -8.4 {
            OSC1_WAVE PULSE, OSC_MIX 0.45, OSC2_FINE -9.0, PWM 0.7, LFO_RATE 0.35, CUTOFF 1500.0, FILTER_ENV 0.1,
            A_ATTACK 0.35, A_SUSTAIN 0.9, A_RELEASE 1.4, WIDTH 0.7
        }
        "Pad" "Deep Water" -3.3 {
            OSC1_WAVE TRI, OSC_MIX 0.35, SUB 0.2, CUTOFF 520.0, RESONANCE 0.3, FILTER_ENV 0.2, F_ATTACK 2.0,
            F_DECAY 4.0, F_SUSTAIN 0.4, A_ATTACK 1.4, A_SUSTAIN 0.9, A_RELEASE 3.2, LFO_WAVE 1.0, LFO_RATE 0.11,
            LFO_DEPTH 0.2, WIDTH 0.6
        }
        "Pad" "Gated Sky" -6.0 {
            OSC_MIX 0.5, OSC2_FINE 11.0, UNISON 3.0, SPREAD 0.4, CUTOFF 3400.0, FILTER_ENV 0.12, F_DECAY 0.4,
            A_ATTACK 0.006, A_SUSTAIN 0.9, A_RELEASE 0.14, VELOCITY 0.7, WIDTH 0.9
        }
        "Pad" "Frozen Air" 2.4 {
            OSC1_WAVE SINE, OSC2_WAVE TRI, OSC2_SEMI 12.0, OSC2_FINE -8.0, OSC_MIX 0.5, NOISE 0.2, FILTER_TYPE HP,
            CUTOFF 420.0, RESONANCE 0.1, FILTER_ENV 0.0, A_ATTACK 2.2, A_SUSTAIN 1.0, A_RELEASE 4.0, LFO_RATE 0.13,
            LFO_DEPTH 0.15, WIDTH 1.0
        }
        "Pad" "Tape Haze" -7.2 {
            OSC2_WAVE PULSE, OSC_MIX 0.4, OSC2_FINE 15.0, FILTER_TYPE LP12, CUTOFF 1000.0, FILTER_ENV 0.08,
            NOISE 0.06, A_ATTACK 0.4, A_SUSTAIN 0.85, A_RELEASE 1.6, LFO_RATE 0.7, LFO_DEPTH 0.12, LFO_DEST PITCH,
            WIDTH 0.6
        }
        "Pad" "Dark Matter" -3.3 {
            OSC_MIX 0.5, OSC2_SEMI -12.0, OSC2_FINE 9.0, CUTOFF 380.0, RESONANCE 0.36, FILTER_ENV 0.0, LFO_SYNC ON,
            LFO_DIV BAR, LFO_DEPTH 0.28, A_ATTACK 0.8, A_SUSTAIN 1.0, A_RELEASE 2.0, WIDTH 0.7
        }
        "Strings" "Motor Strings" -6.8 {
            OSC_MIX 0.5, OSC2_FINE 9.0, UNISON 2.0, SPREAD 0.25, CUTOFF 2700.0, FILTER_ENV 0.1, RESONANCE 0.05,
            A_ATTACK 0.16, A_SUSTAIN 0.9, A_RELEASE 0.8, LFO_RATE 5.2, LFO_DEPTH 0.09, LFO_DEST PITCH, WIDTH 0.7
        }
        "Strings" "Paper Strings" -7.5 {
            OSC2_SEMI 12.0, OSC2_FINE 7.0, OSC_MIX 0.5, FILTER_TYPE LP12, CUTOFF 3600.0, FILTER_ENV 0.0,
            RESONANCE 0.0, A_ATTACK 0.25, A_SUSTAIN 0.95, A_RELEASE 1.0, LFO_RATE 6.1, LFO_DEPTH 0.11,
            LFO_DEST PITCH, WIDTH 1.0
        }
        "Strings" "Cold Section" -6.6 {
            OSC1_WAVE PULSE, OSC2_WAVE PULSE, PULSE_WIDTH 0.14, OSC_MIX 0.5, OSC2_FINE -10.0, CUTOFF 1700.0,
            FILTER_ENV 0.08, A_ATTACK 0.45, A_SUSTAIN 0.9, A_RELEASE 1.2, WIDTH 0.5
        }
        "Keys" "Warm Tines" -5.1 {
            OSC1_WAVE SINE, OSC2_WAVE TRI, OSC2_SEMI 12.0, OSC2_FINE 3.0, OSC_MIX 0.22, CUTOFF 2600.0,
            FILTER_ENV 0.25, F_DECAY 0.4, FILTER_DRIVE 0.35, A_DECAY 1.8, A_SUSTAIN 0.25, A_RELEASE 0.35,
            LFO_RATE 4.4, LFO_DEPTH 0.45, LFO_DEST PANNING, VELOCITY 0.8, WIDTH 0.2
        }
        "Keys" "Jack Piano" 2.9 {
            OSC2_WAVE PULSE, OSC_MIX 0.35, OSC2_FINE 4.0, CUTOFF 1300.0, FILTER_ENV 0.5, F_DECAY 0.4,
            F_SUSTAIN 0.15, KEY_TRACK 0.5, RESONANCE 0.05, A_DECAY 1.0, A_SUSTAIN 0.15, A_RELEASE 0.14,
            VELOCITY 0.75, WIDTH 0.4
        }
        "Keys" "Drawbar Organ" -12.8 {
            OSC1_WAVE SINE, OSC2_WAVE SINE, OSC2_SEMI 12.0, OSC2_FINE 1.0, OSC_MIX 0.45, SUB 0.5, CUTOFF 6000.0,
            FILTER_ENV 0.0, FILTER_DRIVE 0.45, A_ATTACK 0.004, A_DECAY 0.2, A_SUSTAIN 0.8, A_RELEASE 0.06,
            VELOCITY 0.2, WIDTH 0.3
        }
        "Keys" "Dusty Keys" -2.8 {
            OSC1_WAVE TRI, OSC2_WAVE PULSE, OSC_MIX 0.3, OSC2_FINE 11.0, NOISE 0.03, CUTOFF 1200.0, FILTER_ENV 0.22,
            F_DECAY 0.5, FILTER_DRIVE 0.4, A_DECAY 1.4, A_SUSTAIN 0.2, A_RELEASE 0.3, LFO_RATE 0.9, LFO_DEPTH 0.11,
            LFO_DEST PITCH
        }
        "Keys" "Toy Bell" -3.1 {
            OSC1_WAVE SINE, OSC2_WAVE SINE, OSC2_SEMI 24.0, OSC2_FINE 6.0, OSC_MIX 0.4, CUTOFF 7000.0,
            FILTER_ENV 0.2, F_DECAY 0.3, F_SUSTAIN 0.0, A_DECAY 1.3, A_SUSTAIN 0.0, A_RELEASE 0.9, WIDTH 0.6
        }
        "Keys" "Soft Clav" 0.0 {
            OSC1_WAVE PULSE, PULSE_WIDTH 0.16, OSC_MIX 0.0, CUTOFF 1500.0, RESONANCE 0.3, FILTER_ENV 0.4,
            F_DECAY 0.12, F_SUSTAIN 0.1, A_DECAY 0.5, A_SUSTAIN 0.15, A_RELEASE 0.05, VELOCITY 0.8
        }
        "Stab" "Motor Stab" 0.0 {
            OSC_MIX 0.5, OSC2_FINE 10.0, CUTOFF 900.0, RESONANCE 0.36, FILTER_ENV 0.45, F_DECAY 0.26,
            F_SUSTAIN 0.0, A_DECAY 0.5, A_SUSTAIN 0.0, A_RELEASE 0.2, WIDTH 0.6
        }
        "Stab" "Rave Stab" -2.0 {
            OSC2_WAVE PULSE, OSC_MIX 0.45, OSC2_FINE -8.0, UNISON 3.0, SPREAD 0.35, CUTOFF 2600.0, FILTER_ENV 0.35,
            F_DECAY 0.3, FILTER_DRIVE 0.4, A_DECAY 0.4, A_SUSTAIN 0.2, A_RELEASE 0.1, WIDTH 0.8
        }
        "Stab" "Skip Organ" 0.8 {
            OSC1_WAVE SINE, OSC2_WAVE PULSE, OSC2_SEMI 12.0, OSC2_FINE 2.0, OSC_MIX 0.35, SUB 0.3, CUTOFF 2300.0,
            FILTER_ENV 0.3, F_DECAY 0.08, A_DECAY 0.24, A_SUSTAIN 0.2, A_RELEASE 0.07, WIDTH 0.5
        }
        "Stab" "Dub Chord" 6.6 {
            OSC_MIX 0.4, OSC2_FINE 6.0, FILTER_TYPE BP, CUTOFF 700.0, RESONANCE 0.35, FILTER_ENV 0.25, F_DECAY 0.2,
            A_DECAY 0.34, A_SUSTAIN 0.0, A_RELEASE 0.25, WIDTH 0.7
        }
        "Stab" "Warehouse Hit" -0.9 {
            OSC_MIX 0.5, OSC2_SEMI -12.0, OSC2_FINE 13.0, CUTOFF 1600.0, FILTER_ENV 0.3, F_DECAY 0.18,
            FILTER_DRIVE 0.8, RESONANCE 0.25, A_DECAY 0.3, A_SUSTAIN 0.0, A_RELEASE 0.12, WIDTH 0.5
        }
        "Pluck" "Dew Pluck" 1.8 {
            OSC1_WAVE TRI, OSC_MIX 0.35, CUTOFF 700.0, FILTER_ENV 0.55, F_DECAY 0.18, F_SUSTAIN 0.0, A_DECAY 0.5,
            A_SUSTAIN 0.0, A_RELEASE 0.35, WIDTH 0.6
        }
        "Pluck" "Dawn Pluck" 2.4 {
            OSC_MIX 0.5, OSC2_FINE 12.0, UNISON 3.0, SPREAD 0.3, CUTOFF 1100.0, FILTER_ENV 0.5, F_DECAY 0.2,
            F_SUSTAIN 0.05, A_DECAY 0.45, A_SUSTAIN 0.05, A_RELEASE 0.3, WIDTH 0.8
        }
        "Pluck" "Thumb Wood" -0.1 {
            OSC1_WAVE SINE, OSC2_WAVE SINE, OSC2_SEMI 19.0, OSC2_FINE 9.0, OSC_MIX 0.2, NOISE 0.05, CUTOFF 2400.0,
            FILTER_ENV 0.3, F_DECAY 0.05, F_SUSTAIN 0.0, A_DECAY 0.5, A_SUSTAIN 0.0, A_RELEASE 0.25
        }
        "Pluck" "Pin Pluck" 2.2 {
            OSC1_WAVE PULSE, OSC_MIX 0.0, PULSE_WIDTH 0.3, CUTOFF 1500.0, RESONANCE 0.55, FILTER_ENV 0.3,
            F_DECAY 0.06, F_SUSTAIN 0.0, A_DECAY 0.11, A_SUSTAIN 0.0, A_RELEASE 0.06, WIDTH 0.0
        }
        "Lead" "Night Lead" -6.0 {
            OSC_MIX 0.5, OSC2_FINE 14.0, UNISON 2.0, SPREAD 0.25, CUTOFF 3200.0, FILTER_ENV 0.15, A_ATTACK 0.01,
            A_SUSTAIN 0.8, A_RELEASE 0.25, LFO_RATE 5.4, LFO_DEPTH 0.11, LFO_DEST PITCH, GLIDE 0.07, WIDTH 0.5
        }
        "Lead" "Super Dawn" -5.1 {
            OSC_MIX 0.5, OSC2_FINE 9.0, UNISON 5.0, SPREAD 0.4, CUTOFF 7000.0, FILTER_ENV 0.1, A_ATTACK 0.005,
            A_DECAY 0.6, A_SUSTAIN 0.65, A_RELEASE 0.3, GLIDE 0.05, WIDTH 0.9
        }
        "Lead" "Square Voice" -10.6 {
            OSC1_WAVE PULSE, OSC2_WAVE PULSE, OSC_MIX 0.35, PWM 0.4, LFO_RATE 5.0, LFO_DEPTH 0.12, LFO_DEST PITCH,
            CUTOFF 2400.0, FILTER_ENV 0.1, A_ATTACK 0.02, A_SUSTAIN 0.8, A_RELEASE 0.2, GLIDE 0.08
        }
        "Lead" "Robot Lead" -8.0 {
            OSC1_WAVE PULSE, PULSE_WIDTH 0.28, OSC_MIX 0.0, CUTOFF 1300.0, RESONANCE 0.55, FILTER_ENV 0.2,
            LFO_WAVE RANDOM, LFO_SYNC ON, LFO_DIV D16, LFO_DEPTH 0.3, A_DECAY 0.2, A_SUSTAIN 0.5, A_RELEASE 0.06,
            WIDTH 0.0
        }
        "Lead" "Burnt Lead" -12.1 {
            OSC2_WAVE PULSE, OSC_MIX 0.5, OSC2_SEMI 12.0, CUTOFF 2800.0, RESONANCE 0.3, FILTER_ENV 0.2,
            FILTER_DRIVE 1.0, A_SUSTAIN 0.8, A_RELEASE 0.1, GLIDE 0.05
        }
        "Lead" "Lonely Whistle" -9.3 {
            OSC1_WAVE SINE, OSC2_WAVE TRI, OSC_MIX 0.25, NOISE 0.03, CUTOFF 5000.0, FILTER_ENV 0.0, A_ATTACK 0.05,
            A_SUSTAIN 0.9, A_RELEASE 0.3, LFO_RATE 5.7, LFO_DEPTH 0.14, LFO_DEST PITCH, GLIDE 0.11
        }
        "Lead" "Hoover Cry" -8.4 {
            OSC2_WAVE PULSE, OSC_MIX 0.5, OSC2_SEMI -12.0, OSC2_FINE 12.0, UNISON 4.0, SPREAD 0.6, PWM 0.9,
            LFO_RATE 4.0, CUTOFF 3800.0, FILTER_ENV 0.05, A_ATTACK 0.01, A_SUSTAIN 0.9, A_RELEASE 0.15, GLIDE 0.16,
            WIDTH 0.7
        }
        "Brass" "Neon Brass" -6.4 {
            OSC_MIX 0.5, OSC2_FINE 8.0, CUTOFF 900.0, FILTER_ENV 0.34, F_ATTACK 0.06, F_DECAY 0.8, F_SUSTAIN 0.55,
            RESONANCE 0.12, A_ATTACK 0.03, A_SUSTAIN 0.85, A_RELEASE 0.3, WIDTH 0.6
        }
        "Brass" "Low Horns" -8.1 {
            OSC2_WAVE PULSE, OSC_MIX 0.35, CUTOFF 460.0, FILTER_ENV 0.3, F_ATTACK 0.14, F_DECAY 1.2, F_SUSTAIN 0.5,
            A_ATTACK 0.08, A_SUSTAIN 0.9, A_RELEASE 0.4
        }
        "Arp" "Crystal Arp" 0.3 {
            OSC1_WAVE PULSE, OSC2_WAVE TRI, OSC2_SEMI 12.0, OSC2_FINE 5.0, OSC_MIX 0.4, PULSE_WIDTH 0.35,
            CUTOFF 1800.0, FILTER_ENV 0.4, F_DECAY 0.16, F_SUSTAIN 0.05, A_DECAY 0.3, A_SUSTAIN 0.05, A_RELEASE 0.25,
            WIDTH 0.7
        }
        "Arp" "Sequence Glow" 1.9 {
            OSC_MIX 0.35, OSC2_FINE 6.0, CUTOFF 780.0, RESONANCE 0.3, FILTER_ENV 0.38, F_DECAY 0.18, F_SUSTAIN 0.05,
            A_DECAY 0.35, A_SUSTAIN 0.2, A_RELEASE 0.15
        }
        "Arp" "Bit Runner" 1.5 {
            OSC1_WAVE PULSE, PULSE_WIDTH 0.25, OSC_MIX 0.0, CUTOFF 6500.0, FILTER_ENV 0.0, A_DECAY 0.18,
            A_SUSTAIN 0.1, A_RELEASE 0.04, WIDTH 0.0
        }
        "Texture" "Vapor" -1.5 {
            OSC1_WAVE SINE, OSC2_WAVE SINE, OSC2_SEMI 12.0, OSC_MIX 0.5, NOISE 1.0, FILTER_TYPE BP, CUTOFF 1500.0,
            RESONANCE 0.5, FILTER_ENV 0.0, KEY_TRACK 1.0, LFO_RATE 0.21, LFO_DEPTH 0.3, A_ATTACK 1.0, A_SUSTAIN 1.0,
            A_RELEASE 2.5, WIDTH 0.8
        }
        "Texture" "Metal Rain" -7.3 {
            OSC1_WAVE PULSE, OSC2_WAVE PULSE, OSC2_SEMI 19.0, OSC2_FINE 31.0, OSC_MIX 0.5, FILTER_TYPE BP,
            CUTOFF 2600.0, RESONANCE 0.72, FILTER_ENV 0.0, LFO_WAVE RANDOM, LFO_SYNC ON, LFO_DIV D16, LFO_DEPTH 0.55,
            A_ATTACK 0.02, A_SUSTAIN 0.7, A_RELEASE 1.2, WIDTH 1.0
        }
        "Texture" "Stutter Haze" -2.4 {
            OSC_MIX 0.5, OSC2_FINE 17.0, CUTOFF 2000.0, FILTER_ENV 0.0, LFO_WAVE SQUARE, LFO_SYNC ON, LFO_DIV D16,
            LFO_DEPTH 0.95, LFO_DEST AMP, A_ATTACK 0.3, A_SUSTAIN 0.9, A_RELEASE 0.8, WIDTH 0.9
        }
    };
}
use synths::{BASS, POLY};

mod sampled {
    use super::Preset;
    use pf_model::{InstrumentKind, sampler::*};

    macro_rules! sampled {
        ($($cat:literal $name:literal $trim:literal $sample:literal { $($p:ident $v:expr),* $(,)? })*) => {
            &[$(Preset {
                name: $name,
                category: $cat,
                kind: InstrumentKind::Sampler,
                sample: Some($sample),
                trim: $trim,
                params: &[$(($p as u16, $v)),*],
                routes: &[],
            }),*]
        };
    }

    /// Break presets are gated and monophonic, so a slice stops when its note does.
    pub static SAMPLER: &[Preset] = sampled! {
        "Break" "Cellar Chops" -0.3 "Break Cellar 165" { MODE 1.0, POLY 0.0, RELEASE 0.02 }
        "Break" "Porch Chops" -0.8 "Break Porch 90" { MODE 1.0, POLY 0.0, RELEASE 0.03 }
        "Break" "Kiln Chops" -0.7 "Break Kiln 135" { MODE 1.0, POLY 0.0, RELEASE 0.02 }
        "Texture" "Vinyl Bed" -2.3 "Vinyl Dust" {
            MODE 1.0, LOOP 1.0, LOOP_START 0.1, LOOP_FADE 0.2, ATTACK 0.3, RELEASE 0.6, VELOCITY 0.0
        }
        "Tonal" "Rain Stab" -7.5 "Minor Stab" { RELEASE 0.2 }
        "Tonal" "Rewound Stab" -4.5 "Minor Stab" { REVERSE 1.0, MODE 1.0, ATTACK 0.05, RELEASE 0.1, CUTOFF 6000.0 }
        "Tonal" "Glass Pluck" -4.5 "Glass Pluck" { RELEASE 0.4 }
        "Tonal" "Dark Marimba" -1.0 "Glass Pluck" { TUNE -12.0, CUTOFF 1200.0, DECAY 0.9, SUSTAIN 0.0 }
        "Hit" "Anvil" -7.5 "Anvil" { }
        "Hit" "Sunken Bell" -9.5 "Anvil" { TUNE -17.0, CUTOFF 3000.0, RELEASE 0.5 }
    };
}
use sampled::SAMPLER;
