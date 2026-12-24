//! Factory presets of the FM, wavetable and granular synths.
use crate::presets::{Preset, Route};
use pf_model::modulation::source as from;
use pf_model::voice::*;
use pf_model::{InstrumentKind, RATIOS, fm::*, granular as g, wavetable as w};

/// `=>` moves a target one way, `~` swings it both ways around its setting.
macro_rules! both {
    (=>) => {
        false
    };
    (~) => {
        true
    };
}
macro_rules! presets {
    ($kind:ident; $($cat:literal $name:literal $trim:literal $(on $sample:literal)?
        { $($p:expr, $v:expr);* $(;)? } [ $($src:ident $arrow:tt $dst:expr, $amount:expr);* $(;)? ])*) => {
        &[$(Preset {
            name: $name,
            category: $cat,
            kind: InstrumentKind::$kind,
            sample: sample!($($sample)?),
            trim: $trim,
            params: &[$(($p as u16, $v)),*],
            routes: &[$(Route { source: from::$src, target: $dst, amount: $amount, both_ways: both!($arrow) }),*],
        }),*]
    };
}
macro_rules! sample {
    () => {
        None
    };
    ($s:literal) => {
        Some($s)
    };
}
/// Parameter `k` of operator `n`, counted from 1.
const fn op(n: usize, k: usize) -> usize {
    OPS + (n - 1) * STRIDE + k
}
const R1: usize = op(1, RATIO);
const L1: usize = op(1, pf_model::fm::LEVEL);
const A1: usize = op(1, ATTACK);
const D1: usize = op(1, DECAY);
const S1: usize = op(1, SUSTAIN);
const E1: usize = op(1, RELEASE);
const R2: usize = op(2, RATIO);
const L2: usize = op(2, pf_model::fm::LEVEL);
const A2: usize = op(2, ATTACK);
const D2: usize = op(2, DECAY);
const S2: usize = op(2, SUSTAIN);
const E2: usize = op(2, RELEASE);
const V2: usize = op(2, pf_model::fm::VELOCITY);
const R3: usize = op(3, RATIO);
const F3: usize = op(3, FINE);
const L3: usize = op(3, pf_model::fm::LEVEL);
const A3: usize = op(3, ATTACK);
const D3: usize = op(3, DECAY);
const S3: usize = op(3, SUSTAIN);
const E3: usize = op(3, RELEASE);
const R4: usize = op(4, RATIO);
const F4: usize = op(4, FINE);
const L4: usize = op(4, pf_model::fm::LEVEL);
const A4: usize = op(4, ATTACK);
const D4: usize = op(4, DECAY);
const S4: usize = op(4, SUSTAIN);
const E4: usize = op(4, RELEASE);
const V4: usize = op(4, pf_model::fm::VELOCITY);
const VOL: usize = pf_model::voice::LEVEL;
const TOUCH: usize = pf_model::voice::VELOCITY;

/// Number of the ratio closest to `r`; the build fails if there is none.
const fn x(r: f32) -> f32 {
    let mut i = 0;
    while i < RATIOS.len() {
        let d = RATIOS[i].1 - r;
        if d < 0.02 && d > -0.02 {
            return i as f32;
        }
        i += 1;
    }
    panic!("not a ratio")
}

// Algorithms.
const STACK: f32 = 0.0;
const JOINED: f32 = 1.0;
const SPLIT: f32 = 2.0;
const PAIRS: f32 = 3.0;
const FORK: f32 = 4.0;
const FAN: f32 = 5.0;
const TRIO: f32 = 6.0;
const ORGAN: f32 = 7.0;

const MONO: f32 = 0.0;
const ON: f32 = 1.0;
// Filters.
const LP24: f32 = 0.0;
const LP12: f32 = 1.0;
const HP: f32 = 2.0;
const BP: f32 = 3.0;

const LFO_RATE: usize = MOD + pf_model::modulation::LFO_RATE;
const LFO_WAVE: usize = MOD + pf_model::modulation::LFO_WAVE;
const LFO_SYNC: usize = MOD + pf_model::modulation::LFO_SYNC;
const LFO_DIV: usize = MOD + pf_model::modulation::LFO_DIV;
const LFO_NOTE: usize = MOD + pf_model::modulation::LFO_SCOPE;
const M_ATTACK: usize = MOD + pf_model::modulation::ENV_ATTACK;
const M_DECAY: usize = MOD + pf_model::modulation::ENV_DECAY;
const M_SUSTAIN: usize = MOD + pf_model::modulation::ENV_SUSTAIN;
const SQUARE: f32 = 2.0;
const HOLD: f32 = 4.0;
const D16: f32 = 2.0;
const D8: f32 = 5.0;

// The first macro always changes the character most, the second adds movement.
pub static FM: &[Preset] = presets! { Fm;
    "Keys" "Tine Piano" -5.0 {
        ALGORITHM, PAIRS; R1, x(1.0); D1, 3.2; S1, 0.0; E1, 0.35; R2, x(1.0); L2, 0.4; D2, 1.4; S2, 0.1; V2, 0.6;
        R3, x(1.0); F3, 4.0; L3, 0.45; D3, 1.6; S3, 0.0; R4, x(14.0); L4, 0.32; D4, 0.14; S4, 0.0; V4, 0.8;
        A_RELEASE, 0.4; WIDTH, 0.5
    } [MACRO1 => L4, 0.4; MACRO1 => L2, 0.25]
    "Keys" "Velvet Keys" -5.7 {
        ALGORITHM, SPLIT; D1, 2.4; S1, 0.2; R2, x(2.0); L2, 0.28; D2, 0.9; S2, 0.1; R3, x(1.0); F3, 5.0; L3, 0.3;
        D3, 1.8; S3, 0.2; R4, x(3.0); L4, 0.2; D4, 0.4; S4, 0.0; A_RELEASE, 0.35; LFO_RATE, 4.6
    } [MACRO1 => INDEX, 0.4; LFO => VOL, -0.04]
    "Keys" "Wire Clav" -2.2 {
        ALGORITHM, JOINED; D1, 0.9; S1, 0.0; E1, 0.05; R2, x(3.0); L2, 0.5; D2, 0.35; S2, 0.05; R3, x(4.0); L3, 0.4;
        D3, 0.09; S3, 0.0; R4, x(1.0); L4, 0.45; D4, 0.4; S4, 0.2; FEEDBACK, 0.5; V2, 0.7; A_RELEASE, 0.06;
        TOUCH, 0.6; WIDTH, 0.2
    } [MACRO1 => L2, 0.3; MACRO2 => FEEDBACK, 0.5]
    "Keys" "Drawbar Room" -8.4 {
        ALGORITHM, ORGAN; R1, x(0.5); L1, 0.7; R2, x(1.0); L2, 0.8; R3, x(3.0); L3, 0.4; R4, x(4.0); L4, 0.25;
        FEEDBACK, 0.2; A_ATTACK, 0.004; A_RELEASE, 0.07; TOUCH, 0.1; WIDTH, 0.6; LFO_RATE, 6.4
    } [MACRO1 => L4, 0.6; LFO ~ TUNE, 0.0025]
    "Bell" "Cathedral Bell" -8.1 {
        ALGORITHM, PAIRS; D1, 7.0; S1, 0.0; E1, 3.0; R2, x(3.5); L2, 0.45; D2, 5.0; S2, 0.0; E2, 3.0; F3, 6.0; L3, 0.7;
        D3, 4.5; S3, 0.0; E3, 2.5; R4, x(std::f32::consts::SQRT_2); L4, 0.5; D4, 3.0; S4, 0.0; E4, 2.0;
        A_RELEASE, 3.0; WIDTH, 0.7
    } [MACRO1 => INDEX, 0.4; KEY ~ INDEX, -0.3]
    "Bell" "Glass Chime" -7.4 {
        ALGORITHM, SPLIT; R1, x(2.0); D1, 2.8; S1, 0.0; E1, 1.4; R2, x(5.404); L2, 0.3; D2, 0.5; S2, 0.0; R3, x(7.0);
        L3, 0.22; D3, 1.4; S3, 0.0; R4, x(8.933); L4, 0.3; D4, 0.1; S4, 0.0; A_RELEASE, 1.6; WIDTH, 0.6
    } [MACRO1 => L3, 0.4; RANDOM ~ L2, 0.08]
    "Bell" "Music Box" -1.0 {
        ALGORITHM, TRIO; R1, x(2.0); D1, 1.3; S1, 0.0; R2, x(8.0); L2, 0.24; D2, 0.3; S2, 0.0; R3, x(4.0); L3, 0.4;
        D3, 0.6; S3, 0.0; R4, x(11.0); L4, 0.3; D4, 0.06; S4, 0.0; A_RELEASE, 0.8; WIDTH, 0.8
    } [MACRO1 => L4, 0.4; RANDOM ~ TUNE, 0.0015]
    "Bell" "Temple Bowl" -5.2 {
        ALGORITHM, FORK; R1, x(1.0); A1, 0.02; D1, 9.0; S1, 0.0; E1, 3.5; R2, x(2.756); L2, 0.45; A2, 0.03; D2, 6.0;
        S2, 0.0; E2, 3.0; R3, x(5.404); L3, 0.14; D3, 4.0; S3, 0.0; E3, 2.0; R4, x(1.0); L4, 0.2; A_ATTACK, 0.01;
        A_RELEASE, 3.5; WIDTH, 0.9; LFO_RATE, 0.7
    } [LFO => VOL, -0.07; MACRO1 => L3, 0.3]
    "Mallet" "Rosewood" 0.1 {
        ALGORITHM, PAIRS; D1, 0.7; S1, 0.0; E1, 0.3; R2, x(4.0); L2, 0.34; D2, 0.09; S2, 0.0; V2, 0.7; R3, x(4.0);
        L3, 0.2; D3, 0.16; S3, 0.0; R4, x(10.0); L4, 0.3; D4, 0.03; S4, 0.0; A_RELEASE, 0.35; WIDTH, 0.4
    } [MACRO1 => D1, 0.3; VELOCITY => L4, 0.25]
    "Mallet" "Kalimba Fork" 0.2 {
        ALGORITHM, FAN; D1, 1.1; S1, 0.0; R2, x(6.0); L2, 0.16; D2, 0.2; S2, 0.0; R3, x(2.0); F3, 8.0; L3, 0.24;
        D3, 0.7; S3, 0.0; R4, x(5.404); L4, 0.3; D4, 0.05; S4, 0.0; A_RELEASE, 0.6; WIDTH, 0.6
    } [MACRO1 => L4, 0.35; RANDOM ~ L4, 0.06]
    "Metal" "Gamelan Dust" -3.2 {
        ALGORITHM, FAN; R1, x(1.0); D1, 2.2; S1, 0.0; E1, 1.0; R2, x(2.756); L2, 0.6; D2, 1.5; S2, 0.0; R3, x(5.404);
        L3, 0.4; D3, 0.8; S3, 0.0; R4, x(1.732); L4, 0.45; D4, 0.6; S4, 0.0; A_RELEASE, 1.1; WIDTH, 0.8
    } [MACRO1 => L4, 0.35; RANDOM ~ TUNE, 0.002]
    "Metal" "Pipe Strike" -3.9 {
        ALGORITHM, STACK; D1, 1.0; S1, 0.0; R2, x(2.414); L2, 0.6; D2, 0.7; S2, 0.0; R3, x(4.236); L3, 0.4; D3, 0.25;
        S3, 0.0; R4, x(8.933); L4, 0.3; D4, 0.05; S4, 0.0; FEEDBACK, 0.6; A_RELEASE, 0.5; WIDTH, 0.7
    } [MACRO1 => INDEX, 0.4; VELOCITY => L3, 0.15]
    "Metal" "Broken Radio" -4.8 {
        ALGORITHM, JOINED; S1, 0.7; R2, x(1.732); L2, 0.5; R3, x(5.404); L3, 0.4; R4, x(0.25); L4, 0.7; FEEDBACK, 1.0;
        FILTER_TYPE, BP; CUTOFF, 1_800.0; RESONANCE, 0.3; LFO_WAVE, HOLD; LFO_SYNC, ON; LFO_DIV, D16; A_RELEASE, 0.2;
        WIDTH, 0.9
    } [LFO ~ L3, 0.4; MACRO1 => CUTOFF, 0.3; MACRO2 => L4, 0.3]
    "Bass" "Solid Punch" 2.1 {
        VOICES, MONO; ALGORITHM, PAIRS; D1, 1.2; S1, 0.55; E1, 0.1; R2, x(1.0); L2, 0.46; D2, 0.22; S2, 0.12;
        R3, x(0.5); L3, 0.75; D3, 1.5; S3, 0.6; R4, x(2.0); L4, 0.28; D4, 0.06; S4, 0.0; FEEDBACK, 0.3;
        A_RELEASE, 0.09; WIDTH, 0.0
    } [MACRO1 => L2, 0.3; ACCENT => L2, 0.15]
    "Bass" "Metal Slap" 3.6 {
        VOICES, MONO; ALGORITHM, STACK; D1, 0.9; S1, 0.3; R2, x(1.0); L2, 0.55; D2, 0.3; S2, 0.1; R3, x(3.0); L3, 0.42;
        D3, 0.1; S3, 0.0; R4, x(5.0); L4, 0.36; D4, 0.04; S4, 0.0; FEEDBACK, 0.4; A_RELEASE, 0.08; WIDTH, 0.1
    } [MACRO1 => L3, 0.3; VELOCITY => L4, 0.2]
    "Bass" "Index Growl" -1.2 {
        VOICES, MONO; ALGORITHM, JOINED; S1, 0.9; R2, x(1.0); L2, 0.4; R3, x(0.5); L3, 0.4; R4, x(2.0); L4, 0.3;
        FEEDBACK, 0.6; CUTOFF, 2_600.0; RESONANCE, 0.15; FILTER_TYPE, LP24; LFO_SYNC, ON; LFO_DIV, D8; LFO_NOTE, ON;
        A_RELEASE, 0.1; GLIDE, 0.07; WIDTH, 0.2
    } [LFO ~ L2, 0.22; MACRO1 => CUTOFF, 0.25; MACRO2 => L3, 0.3]
    "Bass" "Round Operator" -1.6 {
        VOICES, MONO; ALGORITHM, SPLIT; S1, 0.85; D1, 0.8; R2, x(1.0); L2, 0.22; D2, 0.5; S2, 0.3; R3, x(2.0); L3, 0.14;
        D3, 0.1; S3, 0.0; R4, x(1.0); A_ATTACK, 0.004; A_RELEASE, 0.1; WIDTH, 0.0
    } [MACRO1 => INDEX, 0.5]
    "Lead" "Brass Ribbon" -8.3 {
        ALGORITHM, PAIRS; A1, 0.03; S1, 0.85; R2, x(1.0); L2, 0.4; A2, 0.06; D2, 0.5; S2, 0.75; F3, 9.0; L3, 0.8; A3, 0.04;
        S3, 0.8; R4, x(1.0); L4, 0.36; A4, 0.08; D4, 0.6; S4, 0.7; FEEDBACK, 0.35; V2, 0.4; V4, 0.4; A_RELEASE, 0.18;
        LFO_RATE, 5.2; M_ATTACK, 0.8; M_SUSTAIN, 1.0; WIDTH, 0.5
    } [MACRO1 => INDEX, 0.3; LFO ~ TUNE, 0.0025]
    "Lead" "Feedback Saw" -5.5 {
        VOICES, MONO; ALGORITHM, FORK; S1, 0.9; R2, x(2.0); L2, 0.5; S2, 0.8; R3, x(1.0); L3, 0.38; S3, 0.8; R4, x(1.0);
        L4, 0.42; FEEDBACK, 0.85; CUTOFF, 7_000.0; GLIDE, 0.09; A_RELEASE, 0.14; WIDTH, 0.6; LFO_RATE, 5.6
    } [LFO ~ TUNE, 0.003; MACRO1 => L4, 0.4]
    "Pad" "Slow Halo" -10.1 {
        ALGORITHM, PAIRS; A1, 1.0; R2, x(2.0); L2, 0.26; A2, 2.0; D2, 4.0; S2, 0.5; R3, x(1.0); F3, 11.0; L3, 0.9; A3, 1.3;
        R4, x(3.0); L4, 0.24; A4, 2.6; S4, 0.7; A_ATTACK, 0.6; A_RELEASE, 1.8; TOUCH, 0.3; WIDTH, 1.0; LFO_RATE, 0.13
    } [LFO ~ L2, 0.1; MACRO1 => INDEX, 0.35]
    "Pad" "Breathing Fifth" -6.9 {
        ALGORITHM, FAN; A1, 0.8; R2, x(1.5); L2, 0.6; A2, 1.2; R3, x(3.0); L3, 0.3; A3, 1.6; R4, x(1.0); F4, 14.0; L4, 0.26;
        A4, 1.5; A_ATTACK, 0.5; A_RELEASE, 1.6; TOUCH, 0.3; WIDTH, 1.0; LFO_RATE, 0.21; CUTOFF, 5_500.0
    } [LFO ~ L4, 0.12; LFO => CUTOFF, -0.15; MACRO1 => L4, 0.3]
};

pub static WAVETABLE: &[Preset] = presets! { Wavetable;
    "Bass" "Folded Floor" 2.2 {
        VOICES, MONO; w::TABLE_A, 6.0; w::POS_A, 0.18; w::SUB, 0.6; A_DECAY, 0.6; A_SUSTAIN, 0.7; A_RELEASE, 0.08;
        M_DECAY, 0.18; CUTOFF, 3_000.0; FILTER_TYPE, LP12; WIDTH, 0.0
    } [ENV => w::POS_A, 0.25; MACRO1 => w::POS_A, 0.4]
    "Bass" "Talking Bass" -0.3 {
        VOICES, MONO; w::TABLE_A, 2.0; w::POS_A, 0.5; w::SUB, 0.5; FILTER_DRIVE, 0.4; CUTOFF, 5_000.0; A_RELEASE, 0.09;
        LFO_SYNC, ON; LFO_DIV, D8; LFO_NOTE, ON; GLIDE, 0.07; WIDTH, 0.1
    } [LFO ~ w::POS_A, 0.35; MACRO1 => CUTOFF, -0.4]
    "Bass" "Torn Reese" 2.9 {
        VOICES, MONO; w::TABLE_A, 0.0; w::POS_A, 0.75; w::TABLE_B, 7.0; w::POS_B, 0.2; w::MIX, 0.4; w::B_FINE, 14.0;
        w::UNISON, 3.0; w::SPREAD, 0.3; w::SUB, 0.5; CUTOFF, 900.0; FILTER_TYPE, LP24; RESONANCE, 0.15; LFO_RATE, 0.2;
        A_ATTACK, 0.006; A_RELEASE, 0.12; WIDTH, 0.3
    } [LFO ~ w::POS_B, 0.2; LFO ~ CUTOFF, 0.06; MACRO1 => CUTOFF, 0.35]
    "Bass" "Stair Pluck" 10.2 {
        VOICES, MONO; w::TABLE_A, 5.0; w::POS_A, 0.05; w::SUB, 0.55; A_DECAY, 0.35; A_SUSTAIN, 0.15; A_RELEASE, 0.07;
        M_DECAY, 0.12; WIDTH, 0.0
    } [ENV => w::POS_A, 0.5; ACCENT => w::POS_A, 0.2; MACRO1 => A_DECAY, 0.3]
    "Keys" "Paper Piano" -0.9 {
        w::TABLE_A, 0.0; w::POS_A, 0.2; w::TABLE_B, 4.0; w::POS_B, 0.1; w::MIX, 0.3; w::B_FINE, 3.0; A_DECAY, 1.8;
        A_SUSTAIN, 0.0; A_RELEASE, 0.3; M_DECAY, 0.4; TOUCH, 0.7
    } [ENV => w::POS_A, 0.2; VELOCITY => w::POS_A, 0.18; MACRO1 => w::MIX, 0.5]
    "Keys" "Vowel Organ" -6.3 {
        w::TABLE_A, 2.0; w::POS_A, 0.1; w::TABLE_B, 5.0; w::POS_B, 0.07; w::MIX, 0.45; w::B_SEMI, 12.0; w::B_FINE, 4.0;
        A_ATTACK, 0.006; A_RELEASE, 0.1; TOUCH, 0.2; LFO_RATE, 5.8; WIDTH, 0.6
    } [MACRO1 => w::POS_A, 0.9; LFO ~ TUNE, 0.002]
    "Bell" "Frozen Bell" -2.6 {
        w::TABLE_A, 4.0; w::POS_A, 0.5; w::TABLE_B, 4.0; w::POS_B, 0.05; w::MIX, 0.5; w::B_FINE, 7.0; A_DECAY, 3.0;
        A_SUSTAIN, 0.0; A_RELEASE, 1.8; M_DECAY, 1.6; WIDTH, 0.8
    } [ENV => w::POS_A, 0.4; MACRO1 => w::MIX, -0.5]
    "Pluck" "Comb Harp" 7.4 {
        w::TABLE_A, 3.0; w::POS_A, 0.1; A_DECAY, 0.8; A_SUSTAIN, 0.0; A_RELEASE, 0.5; CUTOFF, 1_400.0; FILTER_ENV, 0.35;
        F_DECAY, 0.25; F_SUSTAIN, 0.0; M_DECAY, 0.5; w::UNISON, 2.0; w::SPREAD, 0.2; WIDTH, 0.7
    } [ENV => w::POS_A, 0.5; RANDOM ~ w::POS_A, 0.1; MACRO1 => CUTOFF, 0.3]
    "Pluck" "Pulse Dart" 7.0 {
        w::TABLE_A, 1.0; w::POS_A, 0.2; w::TABLE_B, 1.0; w::POS_B, 0.6; w::MIX, 0.4; w::B_SEMI, 12.0; A_DECAY, 0.28;
        A_SUSTAIN, 0.05; A_RELEASE, 0.2; CUTOFF, 2_600.0; FILTER_ENV, 0.3; F_DECAY, 0.12; F_SUSTAIN, 0.0; WIDTH, 0.6
    } [VELOCITY => CUTOFF, 0.15; MACRO1 => w::POS_A, 0.7]
    "Pluck" "Random Marbles" 3.3 {
        w::TABLE_A, 5.0; w::POS_A, 0.35; A_DECAY, 0.4; A_SUSTAIN, 0.0; A_RELEASE, 0.35; w::TABLE_B, 0.0; w::POS_B, 0.0;
        w::MIX, 0.4; w::B_FINE, 0.0; WIDTH, 0.8
    } [RANDOM ~ w::POS_A, 0.35; MACRO1 => A_DECAY, 0.35]
    "Lead" "Fold Lead" -3.2 {
        VOICES, MONO; w::TABLE_A, 6.0; w::POS_A, 0.45; w::UNISON, 2.0; w::SPREAD, 0.18; GLIDE, 0.08; A_RELEASE, 0.15;
        LFO_RATE, 5.5; CUTOFF, 6_500.0; WIDTH, 0.5
    } [LFO ~ TUNE, 0.0035; MACRO1 => w::POS_A, 0.5; VELOCITY => w::POS_A, 0.1]
    "Lead" "Choir Wire" -7.9 {
        w::TABLE_A, 2.0; w::POS_A, 0.3; w::UNISON, 4.0; w::SPREAD, 0.35; A_ATTACK, 0.03; A_RELEASE, 0.25; LFO_RATE, 5.0;
        M_ATTACK, 0.3; M_SUSTAIN, 1.0; WIDTH, 0.9
    } [LFO ~ TUNE, 0.003; ENV => w::POS_A, 0.3; MACRO1 => w::POS_A, 0.4]
    "Lead" "Seven Strings" -5.6 {
        w::TABLE_A, 0.0; w::POS_A, 0.95; w::TABLE_B, 0.0; w::POS_B, 0.9; w::MIX, 0.4; w::B_SEMI, 12.0; w::UNISON, 5.0;
        w::SPREAD, 0.45; w::PHASE, 1.0; A_RELEASE, 0.3; CUTOFF, 9_000.0; WIDTH, 1.0
    } [MACRO1 => CUTOFF, -0.4; MACRO2 => w::SPREAD, 0.4]
    "Pad" "Glacier" 0.3 {
        w::TABLE_A, 3.0; w::POS_A, 0.4; w::TABLE_B, 0.0; w::POS_B, 0.35; w::MIX, 0.45; w::B_FINE, 9.0; w::UNISON, 3.0;
        w::SPREAD, 0.3; w::PHASE, 1.0; A_ATTACK, 1.0; A_RELEASE, 2.2; CUTOFF, 3_200.0; LFO_RATE, 0.09; TOUCH, 0.3;
        WIDTH, 1.0
    } [LFO ~ w::POS_A, 0.35; LFO ~ CUTOFF, 0.08; MACRO1 => CUTOFF, 0.3]
    "Pad" "Open Mouths" -3.6 {
        w::TABLE_A, 2.0; w::POS_A, 0.5; w::TABLE_B, 2.0; w::POS_B, 0.1; w::MIX, 0.5; w::B_FINE, -8.0; w::UNISON, 2.0;
        w::SPREAD, 0.25; w::PHASE, 1.0; A_ATTACK, 0.7; A_RELEASE, 1.5; LFO_RATE, 0.12; LFO_NOTE, ON; TOUCH, 0.3; WIDTH, 0.9
    } [LFO ~ w::POS_A, 0.4; LFO ~ w::POS_B, -0.3; MACRO1 => CUTOFF, -0.4]
    "Pad" "Torn Sky" -4.4 {
        w::TABLE_A, 7.0; w::POS_A, 0.3; w::UNISON, 4.0; w::SPREAD, 0.4; w::PHASE, 1.0; w::NOISE, 0.12; CUTOFF, 1_700.0;
        RESONANCE, 0.2; A_ATTACK, 0.9; A_RELEASE, 2.0; LFO_RATE, 0.07; TOUCH, 0.3; WIDTH, 1.0
    } [LFO ~ w::POS_A, 0.3; LFO ~ CUTOFF, 0.12; MACRO1 => w::NOISE, 0.5]
    "Rhythm" "Step Machine" -5.9 {
        w::TABLE_A, 5.0; w::POS_A, 0.4; w::TABLE_B, 1.0; w::POS_B, 0.5; w::MIX, 0.35; LFO_WAVE, HOLD; LFO_SYNC, ON;
        LFO_DIV, D16; A_RELEASE, 0.15; WIDTH, 0.7
    } [LFO ~ w::POS_A, 0.4; LFO ~ CUTOFF, 0.15; MACRO1 => w::MIX, 0.5]
    "Rhythm" "Gate Prism" 2.2 {
        w::TABLE_A, 3.0; w::POS_A, 0.7; w::UNISON, 3.0; w::SPREAD, 0.3; LFO_WAVE, SQUARE; LFO_SYNC, ON; LFO_DIV, D16;
        A_ATTACK, 0.01; A_RELEASE, 0.4; M_ATTACK, 2.0; M_SUSTAIN, 1.0; WIDTH, 1.0
    } [LFO => VOL, -0.5; ENV => w::POS_A, -0.6; MACRO1 => CUTOFF, -0.4]
    "Texture" "Static Bloom" -5.3 {
        w::TABLE_A, 7.0; w::POS_A, 0.8; w::TABLE_B, 4.0; w::POS_B, 0.6; w::MIX, 0.5; w::B_SEMI, 7.0; w::NOISE, 0.3;
        FILTER_TYPE, HP; CUTOFF, 500.0; A_ATTACK, 0.5; A_RELEASE, 1.4; LFO_WAVE, HOLD; LFO_RATE, 7.0; TOUCH, 0.3; WIDTH, 1.0
    } [LFO ~ w::POS_B, 0.4; AMP_ENV => w::POS_A, -0.5; MACRO1 => CUTOFF, 0.4]
};

pub static GRANULAR: &[Preset] = presets! { Granular;
    "Pad" "Choir Cloud" -1.8 on "Choir Breath" {
        g::POSITION, 0.3; g::JITTER, 0.25; g::SIZE, 0.18; g::DENSITY, 30.0; g::PITCH_SPREAD, 0.1; A_ATTACK, 0.6;
        A_RELEASE, 1.6; LFO_RATE, 0.08; TOUCH, 0.3; WIDTH, 1.0
    } [LFO ~ g::POSITION, 0.25; MACRO1 => g::PITCH_SPREAD, 0.05]
    "Pad" "Bowed Horizon" -3.4 on "Bowed Tin" {
        g::POSITION, 0.1; g::SCAN, 0.15; g::JITTER, 0.12; g::SIZE, 0.3; g::DENSITY, 18.0; g::PITCH_SPREAD, 0.06;
        A_ATTACK, 0.9; A_RELEASE, 2.0; CUTOFF, 5_000.0; TOUCH, 0.3; WIDTH, 1.0
    } [MACRO1 => CUTOFF, 0.2; MACRO2 => g::JITTER, 0.6]
    "Pad" "Frozen Stab" -5.6 on "Minor Stab" {
        g::POSITION, 0.12; g::JITTER, 0.06; g::SIZE, 0.12; g::DENSITY, 40.0; g::PITCH_SPREAD, 0.08; A_ATTACK, 0.2;
        A_RELEASE, 1.0; CUTOFF, 3_500.0; WIDTH, 1.0
    } [MACRO1 => g::POSITION, 0.5; MACRO2 => g::SIZE, -0.4]
    "Keys" "Glass Dust" -0.7 on "Glass Pluck" {
        g::POSITION, 0.0; g::SCAN, 0.5; g::JITTER, 0.02; g::SIZE, 0.06; g::DENSITY, 45.0; g::WINDOW, 1.0; g::TIMING, 0.6;
        A_DECAY, 1.6; A_SUSTAIN, 0.0; A_RELEASE, 0.6; WIDTH, 0.8
    } [MACRO1 => g::DENSITY, -0.4; MACRO2 => g::PITCH_SPREAD, 0.5]
    "Keys" "Whispered Keys" 5.1 on "Choir Breath" {
        g::POSITION, 0.55; g::SCAN, 0.4; g::JITTER, 0.05; g::SIZE, 0.07; g::DENSITY, 50.0; g::REPEAT, ON; A_ATTACK, 0.01;
        A_DECAY, 1.4; A_SUSTAIN, 0.2; A_RELEASE, 0.4; WIDTH, 0.7
    } [RANDOM ~ g::POSITION, 0.1; MACRO1 => g::POSITION, -0.5]
    "Rhythm" "Grain Motor" -4.1 on "Bowed Tin" {
        g::POSITION, 0.4; g::SIZE, 0.035; g::DENSITY, 16.0; g::TIMING, 0.0; g::JITTER, 0.02; g::WINDOW, 1.0;
        g::PITCH_SPREAD, 0.0; g::REPEAT, ON; A_RELEASE, 0.12; WIDTH, 0.6
    } [MACRO1 => g::DENSITY, 0.4; MACRO2 => g::JITTER, 0.8]
    "Rhythm" "Break Confetti" 2.8 on "Break Kiln 135" {
        g::POSITION, 0.0; g::SCAN, 1.0; g::JITTER, 0.12; g::SIZE, 0.07; g::DENSITY, 14.0; g::TIMING, 0.2; g::WINDOW, 1.0;
        g::REVERSE, 0.2; g::PITCH_SPREAD, 0.0; A_RELEASE, 0.15; WIDTH, 0.8
    } [MACRO1 => g::JITTER, 0.7; MACRO2 => g::REVERSE, 0.8]
    "Texture" "Rain Garden" 2.3 on "Rain Garden" {
        g::POSITION, 0.5; g::JITTER, 1.0; g::SIZE, 0.25; g::DENSITY, 12.0; g::PITCH_SPREAD, 0.0; g::REVERSE, 0.25;
        A_ATTACK, 0.4; A_RELEASE, 1.8; TOUCH, 0.3; WIDTH, 1.0
    } [MACRO1 => g::DENSITY, 0.3; MACRO2 => g::REVERSE, 0.7]
    "Texture" "Metal Fog" 4.5 on "Anvil" {
        g::POSITION, 0.25; g::JITTER, 0.3; g::SIZE, 0.22; g::DENSITY, 26.0; g::PITCH_SPREAD, 7.0; g::WINDOW, 2.0;
        A_ATTACK, 0.5; A_RELEASE, 1.6; CUTOFF, 2_800.0; TOUCH, 0.3; WIDTH, 1.0
    } [MACRO1 => CUTOFF, 0.25; MACRO2 => g::PITCH_SPREAD, 0.6]
    "Texture" "Dust Storm" 8.7 on "Vinyl Dust" {
        g::POSITION, 0.5; g::JITTER, 1.0; g::SIZE, 0.06; g::DENSITY, 160.0; g::PITCH_SPREAD, 12.0; FILTER_TYPE, LP12;
        CUTOFF, 3_200.0; RESONANCE, 0.2; FILTER_DRIVE, 1.0; KEY_TRACK, 1.0; A_ATTACK, 0.15; A_RELEASE, 0.8; TOUCH, 0.3; WIDTH, 1.0;
        LFO_RATE, 0.3
    } [LFO ~ g::DENSITY, 0.3; MACRO1 => RESONANCE, 0.35]
};
