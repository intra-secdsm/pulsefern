//! Parameter metadata. Parameter numbers are table indices and are part of the
//! file format: append new entries, never reorder or remove them.
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Unit {
    None,
    Percent,
    Hz,
    Seconds,
    Semitones,
    Cents,
    Decibels,
    Ratio,
    Pan,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Curve {
    Linear,
    /// Logarithmic response; requires `min > 0`.
    Log,
    /// Whole-number choices; `labels` names them when present.
    Stepped,
}

#[derive(Clone, Copy, Debug)]
pub struct ParamSpec {
    pub key: &'static str,
    pub name: &'static str,
    pub unit: Unit,
    pub min: f32,
    pub max: f32,
    pub default: f32,
    pub curve: Curve,
    pub labels: &'static [&'static str],
}

impl ParamSpec {
    /// Force a value into range; non-finite input becomes the default.
    pub fn sanitize(&self, v: f32) -> f32 {
        if !v.is_finite() {
            return self.default;
        }
        let v = v.clamp(self.min, self.max);
        if self.curve == Curve::Stepped { v.round() } else { v }
    }
    pub fn to_norm(&self, v: f32) -> f32 {
        let v = self.sanitize(v);
        match self.curve {
            Curve::Log => (v / self.min).ln() / (self.max / self.min).ln(),
            _ => (v - self.min) / (self.max - self.min),
        }
    }
    pub fn from_norm(&self, n: f32) -> f32 {
        let n = n.clamp(0.0, 1.0);
        self.sanitize(match self.curve {
            Curve::Log => self.min * (self.max / self.min).powf(n),
            _ => self.min + n * (self.max - self.min),
        })
    }
    /// Stepped parameters switch at once; everything else is smoothed.
    pub fn smoothed(&self) -> bool {
        self.curve != Curve::Stepped
    }
    pub fn format(&self, v: f32) -> String {
        if let Some(l) = self.labels.get(v.round().max(0.0) as usize)
            && self.curve == Curve::Stepped
        {
            return (*l).to_string();
        }
        match self.unit {
            Unit::Percent => format!("{:.0} %", v * 100.0),
            Unit::Hz if v >= 1000.0 => format!("{:.2} kHz", v / 1000.0),
            Unit::Hz if v < 20.0 => format!("{v:.2} Hz"),
            Unit::Hz => format!("{v:.0} Hz"),
            Unit::Seconds if v < 1.0 => format!("{:.0} ms", v * 1000.0),
            Unit::Seconds => format!("{v:.2} s"),
            Unit::Semitones => format!("{v:+.1} st"),
            Unit::Cents => format!("{v:+.0} ct"),
            Unit::Decibels if v <= -59.9 => "-inf dB".into(),
            Unit::Decibels => format!("{v:+.1} dB"),
            Unit::Ratio => format!("{v:.1}:1"),
            Unit::Pan if v.abs() < 0.005 => "C".into(),
            Unit::Pan if v < 0.0 => format!("L{:.0}", -v * 100.0),
            Unit::Pan => format!("R{:.0}", v * 100.0),
            Unit::None if self.curve == Curve::Stepped => format!("{v:.0}"),
            Unit::None => format!("{v:.2}"),
        }
    }
}

const fn p(
    key: &'static str,
    name: &'static str,
    unit: Unit,
    min: f32,
    max: f32,
    default: f32,
    curve: Curve,
) -> ParamSpec {
    ParamSpec { key, name, unit, min, max, default, curve, labels: &[] }
}
const fn ch(key: &'static str, name: &'static str, labels: &'static [&'static str], default: f32) -> ParamSpec {
    ParamSpec {
        key,
        name,
        unit: Unit::None,
        min: 0.0,
        max: labels.len() as f32 - 1.0,
        default,
        curve: Curve::Stepped,
        labels,
    }
}
use Curve::*;
use Unit::*;

/// Tempo divisions shared by synced LFOs and delays, longest last.
pub const DIVISIONS: [(&str, u32); 12] = [
    ("1/32", 120),
    ("1/16T", 160),
    ("1/16", 240),
    ("1/8T", 320),
    ("1/16D", 360),
    ("1/8", 480),
    ("1/4T", 640),
    ("1/8D", 720),
    ("1/4", 960),
    ("1/4D", 1440),
    ("1/2", 1920),
    ("1/1", 3840),
];
const DIV_LABELS: &[&str] =
    &["1/32", "1/16T", "1/16", "1/8T", "1/16D", "1/8", "1/4T", "1/8D", "1/4", "1/4D", "1/2", "1/1"];
const ON_OFF: &[&str] = &["Off", "On"];
const WAVES: &[&str] = &["Saw", "Pulse", "Triangle", "Sine"];
const LFO_WAVES: &[&str] = &["Sine", "Triangle", "Square", "Saw", "S&H"];
pub const FILTERS: &[&str] = &["Low-pass 24", "Low-pass 12", "High-pass", "Band-pass", "Notch"];

/// Per-lane drum parameters. The id of lane `l`, parameter `i` is `l * 16 + i`.
pub static DRUM: &[ParamSpec] = &[
    p("tune", "Tune", Semitones, -24.0, 24.0, 0.0, Linear),
    p("decay", "Decay", Seconds, 0.01, 4.0, 0.3, Log),
    p("tone", "Tone", Percent, 0.0, 1.0, 0.5, Linear),
    p("level", "Level", Decibels, -60.0, 6.0, 0.0, Linear),
    p("pan", "Pan", Pan, -1.0, 1.0, 0.0, Linear),
    p("sweep", "Pitch sweep", Percent, 0.0, 1.0, 0.5, Linear),
    p("sweep_time", "Sweep time", Seconds, 0.003, 0.3, 0.04, Log),
    p("snap", "Snap / noise", Percent, 0.0, 1.0, 0.5, Linear),
    p("drive", "Drive", Percent, 0.0, 1.0, 0.0, Linear),
    p("sample_mix", "Sample mix", Percent, 0.0, 1.0, 0.0, Linear),
];
pub const DRUM_STRIDE: u16 = 16;

pub mod drum {
    pub const TUNE: usize = 0;
    pub const DECAY: usize = 1;
    pub const TONE: usize = 2;
    pub const LEVEL: usize = 3;
    pub const PAN: usize = 4;
    pub const SWEEP: usize = 5;
    pub const SWEEP_TIME: usize = 6;
    pub const SNAP: usize = 7;
    pub const DRIVE: usize = 8;
    pub const SAMPLE_MIX: usize = 9;
    pub const COUNT: usize = 10;
}

/// Join two tables at compile time.
const fn join<const A: usize, const B: usize, const N: usize>(a: [ParamSpec; A], b: [ParamSpec; B]) -> [ParamSpec; N] {
    assert!(A + B == N);
    let mut out = [a[0]; N];
    let mut i = 0;
    while i < N {
        out[i] = if i < A { a[i] } else { b[i - A] };
        i += 1;
    }
    out
}

/// One route of the modulation matrix. The target is an index into the table of
/// the instrument itself.
macro_rules! slot {
    ($n:literal) => {
        [
            ch(concat!("mod", $n, "_source"), concat!("Route ", $n, " source"), modulation::SOURCES, 0.0),
            p(concat!("mod", $n, "_target"), concat!("Route ", $n, " target"), None, 0.0, 255.0, 0.0, Stepped),
            p(concat!("mod", $n, "_amount"), concat!("Route ", $n, " amount"), Percent, -1.0, 1.0, 0.0, Linear),
            ch(concat!("mod", $n, "_range"), concat!("Route ", $n, " range"), &["One way", "Both ways"], 0.0),
        ]
    };
}

/// Macros, the extra LFO and envelope, and the matrix. Every melodic instrument
/// carries this block at [`InstrumentKind::mod_base`](crate::InstrumentKind::mod_base).
const MODULATION: [ParamSpec; modulation::COUNT] = {
    let own = [
        p("macro1", "Macro 1", Percent, 0.0, 1.0, 0.0, Linear),
        p("macro2", "Macro 2", Percent, 0.0, 1.0, 0.0, Linear),
        p("macro3", "Macro 3", Percent, 0.0, 1.0, 0.0, Linear),
        p("macro4", "Macro 4", Percent, 0.0, 1.0, 0.0, Linear),
        ch("mod_lfo_wave", "Mod LFO wave", LFO_WAVES, 0.0),
        p("mod_lfo_rate", "Mod LFO rate", Hz, 0.02, 30.0, 1.0, Log),
        ch("mod_lfo_sync", "Mod LFO sync", ON_OFF, 0.0),
        ch("mod_lfo_div", "Mod LFO division", DIV_LABELS, 8.0),
        ch("mod_lfo_scope", "Mod LFO scope", &["Track", "Note"], 0.0),
        p("mod_env_attack", "Mod attack", Seconds, 0.001, 8.0, 0.003, Log),
        p("mod_env_decay", "Mod decay", Seconds, 0.005, 8.0, 0.4, Log),
        p("mod_env_sustain", "Mod sustain", Percent, 0.0, 1.0, 0.0, Linear),
        p("mod_env_release", "Mod release", Seconds, 0.005, 8.0, 0.2, Log),
    ];
    let a = join::<13, 4, 17>(own, slot!(1));
    let a = join::<17, 4, 21>(a, slot!(2));
    let a = join::<21, 4, 25>(a, slot!(3));
    let a = join::<25, 4, 29>(a, slot!(4));
    let a = join::<29, 4, 33>(a, slot!(5));
    join::<33, 4, { modulation::COUNT }>(a, slot!(6))
};

/// Positions inside the modulation block, and the numbers of the sources.
pub mod modulation {
    pub const MACRO1: usize = 0;
    pub const LFO_WAVE: usize = 4;
    pub const LFO_RATE: usize = 5;
    pub const LFO_SYNC: usize = 6;
    pub const LFO_DIV: usize = 7;
    pub const LFO_SCOPE: usize = 8;
    pub const ENV_ATTACK: usize = 9;
    pub const ENV_DECAY: usize = 10;
    pub const ENV_SUSTAIN: usize = 11;
    pub const ENV_RELEASE: usize = 12;
    /// First of [`SLOTS`] routes of [`STRIDE`] parameters each.
    pub const ROUTES: usize = 13;
    pub const SLOTS: usize = 6;
    pub const STRIDE: usize = 4;
    pub const SOURCE: usize = 0;
    pub const TARGET: usize = 1;
    pub const AMOUNT: usize = 2;
    pub const RANGE: usize = 3;
    pub const COUNT: usize = ROUTES + SLOTS * STRIDE;

    /// Macros and an LFO of track scope act on all notes alike; the others
    /// belong to each note.
    pub const SOURCES: &[&str] = &[
        "Off",
        "Mod LFO",
        "Mod envelope",
        "Velocity",
        "Key",
        "Random",
        "Accent",
        "Amp envelope",
        "Filter envelope",
        "LFO",
        "Macro 1",
        "Macro 2",
        "Macro 3",
        "Macro 4",
    ];
    pub mod source {
        pub const OFF: usize = 0;
        pub const LFO: usize = 1;
        pub const ENV: usize = 2;
        pub const VELOCITY: usize = 3;
        pub const KEY: usize = 4;
        pub const RANDOM: usize = 5;
        pub const ACCENT: usize = 6;
        pub const AMP_ENV: usize = 7;
        pub const FILTER_ENV: usize = 8;
        pub const SYNTH_LFO: usize = 9;
        pub const MACRO1: usize = 10;
        pub const MACRO2: usize = 11;
        pub const MACRO3: usize = 12;
        pub const MACRO4: usize = 13;
        pub const COUNT: usize = 14;
    }
}

/// Shared by the mono bass and the polyphonic synth.
pub static SYNTH: &[ParamSpec] =
    &join::<{ synth::MOD }, { modulation::COUNT }, { synth::COUNT }>(SYNTH_OWN, MODULATION);
const SYNTH_OWN: [ParamSpec; synth::MOD] = [
    ch("osc1_wave", "Osc 1 wave", WAVES, 0.0),
    ch("osc2_wave", "Osc 2 wave", WAVES, 0.0),
    p("osc_mix", "Osc mix", Percent, 0.0, 1.0, 0.3, Linear),
    p("osc2_semi", "Osc 2 pitch", Semitones, -24.0, 24.0, 0.0, Stepped),
    p("osc2_fine", "Osc 2 detune", Cents, -50.0, 50.0, 7.0, Linear),
    p("pulse_width", "Pulse width", Percent, 0.05, 0.95, 0.5, Linear),
    p("pwm", "PWM depth", Percent, 0.0, 1.0, 0.0, Linear),
    p("sub", "Sub level", Percent, 0.0, 1.0, 0.0, Linear),
    p("noise", "Noise level", Percent, 0.0, 1.0, 0.0, Linear),
    p("tune", "Tune", Semitones, -24.0, 24.0, 0.0, Linear),
    p("unison", "Unison voices", None, 1.0, 5.0, 1.0, Stepped),
    p("spread", "Unison spread", Percent, 0.0, 1.0, 0.3, Linear),
    ch("filter_type", "Filter type", FILTERS, 0.0),
    p("cutoff", "Cutoff", Hz, 20.0, 18000.0, 2500.0, Log),
    p("resonance", "Resonance", Percent, 0.0, 1.0, 0.2, Linear),
    p("filter_env", "Filter env", Percent, -1.0, 1.0, 0.4, Linear),
    p("key_track", "Key tracking", Percent, 0.0, 1.0, 0.3, Linear),
    p("filter_drive", "Filter drive", Percent, 0.0, 1.0, 0.1, Linear),
    p("f_attack", "Filter attack", Seconds, 0.001, 8.0, 0.003, Log),
    p("f_decay", "Filter decay", Seconds, 0.005, 8.0, 0.25, Log),
    p("f_sustain", "Filter sustain", Percent, 0.0, 1.0, 0.2, Linear),
    p("f_release", "Filter release", Seconds, 0.005, 8.0, 0.2, Log),
    p("a_attack", "Amp attack", Seconds, 0.001, 8.0, 0.003, Log),
    p("a_decay", "Amp decay", Seconds, 0.005, 8.0, 0.3, Log),
    p("a_sustain", "Amp sustain", Percent, 0.0, 1.0, 0.7, Linear),
    p("a_release", "Amp release", Seconds, 0.005, 8.0, 0.15, Log),
    ch("lfo_wave", "LFO wave", LFO_WAVES, 0.0),
    p("lfo_rate", "LFO rate", Hz, 0.02, 30.0, 2.0, Log),
    ch("lfo_sync", "LFO sync", ON_OFF, 0.0),
    ch("lfo_div", "LFO division", DIV_LABELS, 5.0),
    p("lfo_depth", "LFO depth", Percent, 0.0, 1.0, 0.0, Linear),
    ch("lfo_dest", "LFO target", &["Cutoff", "Pitch", "Amp", "Pulse width", "Pan"], 0.0),
    ch("lfo_retrig", "LFO retrigger", ON_OFF, 0.0),
    p("velocity", "Velocity amount", Percent, 0.0, 1.0, 0.5, Linear),
    p("accent", "Accent amount", Percent, 0.0, 1.0, 0.5, Linear),
    p("glide", "Glide time", Seconds, 0.001, 2.0, 0.06, Log),
    p("width", "Stereo width", Percent, 0.0, 1.0, 0.3, Linear),
    p("level", "Level", Decibels, -60.0, 6.0, -6.0, Linear),
];

pub mod synth {
    pub const OSC1_WAVE: usize = 0;
    pub const OSC2_WAVE: usize = 1;
    pub const OSC_MIX: usize = 2;
    pub const OSC2_SEMI: usize = 3;
    pub const OSC2_FINE: usize = 4;
    pub const PULSE_WIDTH: usize = 5;
    pub const PWM: usize = 6;
    pub const SUB: usize = 7;
    pub const NOISE: usize = 8;
    pub const TUNE: usize = 9;
    pub const UNISON: usize = 10;
    pub const SPREAD: usize = 11;
    pub const FILTER_TYPE: usize = 12;
    pub const CUTOFF: usize = 13;
    pub const RESONANCE: usize = 14;
    pub const FILTER_ENV: usize = 15;
    pub const KEY_TRACK: usize = 16;
    pub const FILTER_DRIVE: usize = 17;
    pub const F_ATTACK: usize = 18;
    pub const F_DECAY: usize = 19;
    pub const F_SUSTAIN: usize = 20;
    pub const F_RELEASE: usize = 21;
    pub const A_ATTACK: usize = 22;
    pub const A_DECAY: usize = 23;
    pub const A_SUSTAIN: usize = 24;
    pub const A_RELEASE: usize = 25;
    pub const LFO_WAVE: usize = 26;
    pub const LFO_RATE: usize = 27;
    pub const LFO_SYNC: usize = 28;
    pub const LFO_DIV: usize = 29;
    pub const LFO_DEPTH: usize = 30;
    pub const LFO_DEST: usize = 31;
    pub const LFO_RETRIG: usize = 32;
    pub const VELOCITY: usize = 33;
    pub const ACCENT: usize = 34;
    pub const GLIDE: usize = 35;
    pub const WIDTH: usize = 36;
    pub const LEVEL: usize = 37;
    /// Start of the modulation block.
    pub const MOD: usize = 38;
    pub const COUNT: usize = MOD + super::modulation::COUNT;
}

pub static SAMPLER: &[ParamSpec] =
    &join::<{ sampler::MOD }, { modulation::COUNT }, { sampler::COUNT }>(SAMPLER_OWN, MODULATION);
const SAMPLER_OWN: [ParamSpec; sampler::MOD] = [
    p("start", "Start", Percent, 0.0, 1.0, 0.0, Linear),
    p("end", "End", Percent, 0.0, 1.0, 1.0, Linear),
    p("root", "Root note", None, 0.0, 127.0, 60.0, Stepped),
    p("tune", "Tune", Semitones, -24.0, 24.0, 0.0, Linear),
    p("gain", "Gain", Decibels, -60.0, 12.0, 0.0, Linear),
    ch("reverse", "Reverse", ON_OFF, 0.0),
    ch("mode", "Trigger", &["One-shot", "Gated"], 0.0),
    ch("poly", "Voices", &["Mono", "Poly"], 1.0),
    ch("loop", "Loop", ON_OFF, 0.0),
    p("loop_start", "Loop start", Percent, 0.0, 1.0, 0.0, Linear),
    p("loop_fade", "Loop crossfade", Seconds, 0.001, 0.25, 0.01, Log),
    p("attack", "Attack", Seconds, 0.001, 8.0, 0.001, Log),
    p("decay", "Decay", Seconds, 0.005, 8.0, 0.3, Log),
    p("sustain", "Sustain", Percent, 0.0, 1.0, 1.0, Linear),
    p("release", "Release", Seconds, 0.005, 8.0, 0.05, Log),
    ch("filter_type", "Filter type", FILTERS, 1.0),
    p("cutoff", "Cutoff", Hz, 20.0, 18000.0, 18000.0, Log),
    p("resonance", "Resonance", Percent, 0.0, 1.0, 0.0, Linear),
    p("velocity", "Velocity amount", Percent, 0.0, 1.0, 0.7, Linear),
    p("pan", "Pan", Pan, -1.0, 1.0, 0.0, Linear),
    p("offset", "Sample offset", Percent, 0.0, 1.0, 0.0, Linear),
];

pub mod sampler {
    pub const START: usize = 0;
    pub const END: usize = 1;
    pub const ROOT: usize = 2;
    pub const TUNE: usize = 3;
    pub const GAIN: usize = 4;
    pub const REVERSE: usize = 5;
    pub const MODE: usize = 6;
    pub const POLY: usize = 7;
    pub const LOOP: usize = 8;
    pub const LOOP_START: usize = 9;
    pub const LOOP_FADE: usize = 10;
    pub const ATTACK: usize = 11;
    pub const DECAY: usize = 12;
    pub const SUSTAIN: usize = 13;
    pub const RELEASE: usize = 14;
    pub const FILTER_TYPE: usize = 15;
    pub const CUTOFF: usize = 16;
    pub const RESONANCE: usize = 17;
    pub const VELOCITY: usize = 18;
    pub const PAN: usize = 19;
    pub const OFFSET: usize = 20;
    pub const MOD: usize = 21;
    pub const COUNT: usize = MOD + super::modulation::COUNT;
}

/// What the FM, wavetable and granular synths have in common. It comes first in
/// their tables, followed by the modulation block and then their own part.
const VOICE: [ParamSpec; voice::MOD] = [
    p("tune", "Tune", Semitones, -24.0, 24.0, 0.0, Linear),
    ch("voices", "Voices", &["Mono", "Poly"], 1.0),
    p("glide", "Glide time", Seconds, 0.001, 2.0, 0.06, Log),
    p("velocity", "Velocity amount", Percent, 0.0, 1.0, 0.5, Linear),
    p("accent", "Accent amount", Percent, 0.0, 1.0, 0.5, Linear),
    p("width", "Stereo width", Percent, 0.0, 1.0, 0.4, Linear),
    p("level", "Level", Decibels, -60.0, 6.0, -6.0, Linear),
    p("a_attack", "Amp attack", Seconds, 0.001, 8.0, 0.002, Log),
    p("a_decay", "Amp decay", Seconds, 0.005, 8.0, 0.5, Log),
    p("a_sustain", "Amp sustain", Percent, 0.0, 1.0, 1.0, Linear),
    p("a_release", "Amp release", Seconds, 0.005, 8.0, 0.25, Log),
    ch("filter_type", "Filter type", FILTERS, 1.0),
    p("cutoff", "Cutoff", Hz, 20.0, 18000.0, 18000.0, Log),
    p("resonance", "Resonance", Percent, 0.0, 1.0, 0.0, Linear),
    p("filter_env", "Filter env", Percent, -1.0, 1.0, 0.0, Linear),
    p("key_track", "Key tracking", Percent, 0.0, 1.0, 0.0, Linear),
    p("filter_drive", "Filter drive", Percent, 0.0, 1.0, 0.0, Linear),
    p("f_attack", "Filter attack", Seconds, 0.001, 8.0, 0.003, Log),
    p("f_decay", "Filter decay", Seconds, 0.005, 8.0, 0.3, Log),
    p("f_sustain", "Filter sustain", Percent, 0.0, 1.0, 0.2, Linear),
    p("f_release", "Filter release", Seconds, 0.005, 8.0, 0.25, Log),
];
const VOICE_AND_MOD: [ParamSpec; voice::OWN] =
    join::<{ voice::MOD }, { modulation::COUNT }, { voice::OWN }>(VOICE, MODULATION);

pub mod voice {
    pub const TUNE: usize = 0;
    pub const VOICES: usize = 1;
    pub const GLIDE: usize = 2;
    pub const VELOCITY: usize = 3;
    pub const ACCENT: usize = 4;
    pub const WIDTH: usize = 5;
    pub const LEVEL: usize = 6;
    pub const A_ATTACK: usize = 7;
    pub const A_DECAY: usize = 8;
    pub const A_SUSTAIN: usize = 9;
    pub const A_RELEASE: usize = 10;
    pub const FILTER_TYPE: usize = 11;
    pub const CUTOFF: usize = 12;
    pub const RESONANCE: usize = 13;
    pub const FILTER_ENV: usize = 14;
    pub const KEY_TRACK: usize = 15;
    pub const FILTER_DRIVE: usize = 16;
    pub const F_ATTACK: usize = 17;
    pub const F_DECAY: usize = 18;
    pub const F_SUSTAIN: usize = 19;
    pub const F_RELEASE: usize = 20;
    pub const MOD: usize = 21;
    /// Where an instrument's own parameters begin.
    pub const OWN: usize = MOD + super::modulation::COUNT;
}

/// Frequency ratios an FM operator can take. The uneven ones are for bells and metal.
pub const RATIOS: [(&str, f32); 28] = [
    ("0.25", 0.25),
    ("0.5", 0.5),
    ("0.75", 0.75),
    ("1", 1.0),
    ("1.25", 1.25),
    ("1.41", std::f32::consts::SQRT_2),
    ("1.5", 1.5),
    ("1.73", 1.732_050_8),
    ("2", 2.0),
    ("2.41", 2.414_213_6),
    ("2.5", 2.5),
    ("2.76", 2.756),
    ("3", 3.0),
    ("3.5", 3.5),
    ("4", 4.0),
    ("4.2", 4.236),
    ("5", 5.0),
    ("5.4", 5.404),
    ("6", 6.0),
    ("7", 7.0),
    ("8", 8.0),
    ("8.9", 8.933),
    ("9", 9.0),
    ("10", 10.0),
    ("11", 11.0),
    ("12", 12.0),
    ("14", 14.0),
    ("16", 16.0),
];
const RATIO_LABELS: &[&str] = &[
    "0.25", "0.5", "0.75", "1", "1.25", "1.41", "1.5", "1.73", "2", "2.41", "2.5", "2.76", "3", "3.5", "4", "4.2", "5",
    "5.4", "6", "7", "8", "8.9", "9", "10", "11", "12", "14", "16",
];

/// Operator 1 is always heard. An arrow means "modulates".
pub const ALGORITHMS: &[&str] = &[
    "4 > 3 > 2 > 1",
    "(3 + 4) > 2 > 1",
    "(2 + (4 > 3)) > 1",
    "2 > 1, 4 > 3",
    "4 > 3 > (1 + 2)",
    "4 > (1 + 2 + 3)",
    "4 > 3, 2, 1",
    "1, 2, 3, 4",
];

macro_rules! operator {
    ($n:literal, $level:expr) => {
        [
            ch(concat!("op", $n, "_ratio"), concat!("Op ", $n, " ratio"), RATIO_LABELS, 3.0),
            p(concat!("op", $n, "_fine"), concat!("Op ", $n, " fine"), Cents, -100.0, 100.0, 0.0, Linear),
            p(concat!("op", $n, "_level"), concat!("Op ", $n, " level"), Percent, 0.0, 1.0, $level, Linear),
            p(concat!("op", $n, "_attack"), concat!("Op ", $n, " attack"), Seconds, 0.001, 8.0, 0.001, Log),
            p(concat!("op", $n, "_decay"), concat!("Op ", $n, " decay"), Seconds, 0.005, 12.0, 0.6, Log),
            p(concat!("op", $n, "_sustain"), concat!("Op ", $n, " sustain"), Percent, 0.0, 1.0, 1.0, Linear),
            p(concat!("op", $n, "_release"), concat!("Op ", $n, " release"), Seconds, 0.005, 8.0, 0.3, Log),
            p(concat!("op", $n, "_velocity"), concat!("Op ", $n, " velocity"), Percent, 0.0, 1.0, 0.0, Linear),
        ]
    };
}

pub static FM: &[ParamSpec] = {
    const OWN: [ParamSpec; 3] = [
        ch("algorithm", "Algorithm", ALGORITHMS, 0.0),
        p("feedback", "Op 4 feedback", Percent, 0.0, 1.0, 0.0, Linear),
        p("index", "Modulation", Percent, 0.0, 2.0, 1.0, Linear),
    ];
    const HEAD: [ParamSpec; fm::OPS] = join::<{ voice::OWN }, 3, { fm::OPS }>(VOICE_AND_MOD, OWN);
    const A: [ParamSpec; 16] = join::<8, 8, 16>(operator!(1, 1.0), operator!(2, 0.35));
    const B: [ParamSpec; 16] = join::<8, 8, 16>(operator!(3, 0.0), operator!(4, 0.0));
    &join::<{ fm::OPS }, 32, { fm::COUNT }>(HEAD, join::<16, 16, 32>(A, B))
};

pub mod fm {
    use super::voice::OWN;
    pub const ALGORITHM: usize = OWN;
    pub const FEEDBACK: usize = OWN + 1;
    pub const INDEX: usize = OWN + 2;
    /// First of four operators of [`STRIDE`] parameters each.
    pub const OPS: usize = OWN + 3;
    pub const STRIDE: usize = 8;
    pub const RATIO: usize = 0;
    pub const FINE: usize = 1;
    pub const LEVEL: usize = 2;
    pub const ATTACK: usize = 3;
    pub const DECAY: usize = 4;
    pub const SUSTAIN: usize = 5;
    pub const RELEASE: usize = 6;
    pub const VELOCITY: usize = 7;
    pub const COUNT: usize = OPS + 4 * STRIDE;
}

/// The wavetable library, in the order `pf-instruments` computes it.
pub const TABLES: &[&str] = &[
    "Sine to saw",
    "Pulse sweep",
    "Vowels",
    "Comb drift",
    "Bell metal",
    "Harmonic stairs",
    "Folded sine",
    "Torn paper",
];

pub static WAVETABLE: &[ParamSpec] = {
    const OWN: [ParamSpec; 12] = [
        ch("table_a", "Table A", TABLES, 0.0),
        p("pos_a", "Position A", Percent, 0.0, 1.0, 0.3, Linear),
        ch("table_b", "Table B", TABLES, 1.0),
        p("pos_b", "Position B", Percent, 0.0, 1.0, 0.3, Linear),
        p("table_mix", "Table mix", Percent, 0.0, 1.0, 0.0, Linear),
        p("b_semi", "B pitch", Semitones, -24.0, 24.0, 0.0, Stepped),
        p("b_fine", "B detune", Cents, -50.0, 50.0, 6.0, Linear),
        p("unison", "Unison voices", None, 1.0, 5.0, 1.0, Stepped),
        p("spread", "Unison spread", Percent, 0.0, 1.0, 0.3, Linear),
        p("sub", "Sub level", Percent, 0.0, 1.0, 0.0, Linear),
        p("noise", "Noise level", Percent, 0.0, 1.0, 0.0, Linear),
        ch("phase", "Start phase", &["Fixed", "Random"], 0.0),
    ];
    &join::<{ voice::OWN }, 12, { wavetable::COUNT }>(VOICE_AND_MOD, OWN)
};

pub mod wavetable {
    use super::voice::OWN;
    pub const TABLE_A: usize = OWN;
    pub const POS_A: usize = OWN + 1;
    pub const TABLE_B: usize = OWN + 2;
    pub const POS_B: usize = OWN + 3;
    pub const MIX: usize = OWN + 4;
    pub const B_SEMI: usize = OWN + 5;
    pub const B_FINE: usize = OWN + 6;
    pub const UNISON: usize = OWN + 7;
    pub const SPREAD: usize = OWN + 8;
    pub const SUB: usize = OWN + 9;
    pub const NOISE: usize = OWN + 10;
    pub const PHASE: usize = OWN + 11;
    pub const COUNT: usize = OWN + 12;
}

pub static GRANULAR: &[ParamSpec] = {
    const OWN: [ParamSpec; 13] = [
        p("root", "Root note", None, 0.0, 127.0, 60.0, Stepped),
        p("position", "Position", Percent, 0.0, 1.0, 0.2, Linear),
        p("scan", "Scan speed", Percent, -2.0, 2.0, 0.0, Linear),
        p("size", "Grain size", Seconds, 0.005, 0.5, 0.09, Log),
        p("density", "Density", Hz, 1.0, 200.0, 25.0, Log),
        p("jitter", "Position jitter", Percent, 0.0, 1.0, 0.1, Linear),
        p("timing", "Timing jitter", Percent, 0.0, 1.0, 0.3, Linear),
        p("pitch_spread", "Pitch spread", Semitones, 0.0, 24.0, 0.05, Linear),
        p("pan_spread", "Pan spread", Percent, 0.0, 1.0, 0.6, Linear),
        p("reverse", "Reversed grains", Percent, 0.0, 1.0, 0.0, Linear),
        ch("window", "Grain shape", &["Smooth", "Plucked", "Swelling", "Flat"], 0.0),
        p("seed", "Seed", None, 0.0, 999.0, 1.0, Stepped),
        ch("repeat", "Every note", &["Differs", "Repeats"], 0.0),
    ];
    &join::<{ voice::OWN }, 13, { granular::COUNT }>(VOICE_AND_MOD, OWN)
};

pub mod granular {
    use super::voice::OWN;
    pub const ROOT: usize = OWN;
    pub const POSITION: usize = OWN + 1;
    pub const SCAN: usize = OWN + 2;
    pub const SIZE: usize = OWN + 3;
    pub const DENSITY: usize = OWN + 4;
    pub const JITTER: usize = OWN + 5;
    pub const TIMING: usize = OWN + 6;
    pub const PITCH_SPREAD: usize = OWN + 7;
    pub const PAN_SPREAD: usize = OWN + 8;
    pub const REVERSE: usize = OWN + 9;
    pub const WINDOW: usize = OWN + 10;
    pub const SEED: usize = OWN + 11;
    pub const REPEAT: usize = OWN + 12;
    pub const COUNT: usize = OWN + 13;
}

/// Channel strip, identical for tracks, returns and (where relevant) the master.
pub static STRIP: &[ParamSpec] = &[
    p("volume", "Volume", Decibels, -60.0, 6.0, 0.0, Linear),
    p("pan", "Pan", Pan, -1.0, 1.0, 0.0, Linear),
    p("send_a", "Send A", Percent, 0.0, 1.0, 0.0, Linear),
    p("send_b", "Send B", Percent, 0.0, 1.0, 0.0, Linear),
    p("eq_low", "EQ low", Decibels, -18.0, 18.0, 0.0, Linear),
    p("eq_mid", "EQ mid", Decibels, -18.0, 18.0, 0.0, Linear),
    p("eq_mid_freq", "EQ mid freq", Hz, 150.0, 8000.0, 1000.0, Log),
    p("eq_high", "EQ high", Decibels, -18.0, 18.0, 0.0, Linear),
];

pub mod strip {
    pub const VOLUME: usize = 0;
    pub const PAN: usize = 1;
    pub const SEND_A: usize = 2;
    pub const SEND_B: usize = 3;
    pub const EQ_LOW: usize = 4;
    pub const EQ_MID: usize = 5;
    pub const EQ_MID_FREQ: usize = 6;
    pub const EQ_HIGH: usize = 7;
    pub const COUNT: usize = 8;
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum EffectKind {
    Eq,
    Filter,
    Distortion,
    Chorus,
    Delay,
    Reverb,
    Compressor,
    Limiter,
    Phaser,
    Flanger,
    Crusher,
    Width,
    Sidechain,
    Repeat,
}

impl EffectKind {
    pub const ALL: [EffectKind; 14] = [
        EffectKind::Eq,
        EffectKind::Filter,
        EffectKind::Distortion,
        EffectKind::Chorus,
        EffectKind::Delay,
        EffectKind::Reverb,
        EffectKind::Compressor,
        EffectKind::Limiter,
        EffectKind::Phaser,
        EffectKind::Flanger,
        EffectKind::Crusher,
        EffectKind::Width,
        EffectKind::Sidechain,
        EffectKind::Repeat,
    ];
    pub fn name(self) -> &'static str {
        match self {
            EffectKind::Eq => "Three-band EQ",
            EffectKind::Filter => "Filter",
            EffectKind::Distortion => "Distortion",
            EffectKind::Chorus => "Chorus",
            EffectKind::Delay => "Delay",
            EffectKind::Reverb => "Reverb",
            EffectKind::Compressor => "Compressor",
            EffectKind::Limiter => "Limiter",
            EffectKind::Phaser => "Phaser",
            EffectKind::Flanger => "Flanger",
            EffectKind::Crusher => "Bitcrusher",
            EffectKind::Width => "Stereo width",
            EffectKind::Sidechain => "Sidechain compressor",
            EffectKind::Repeat => "Beat repeat",
        }
    }
    pub fn specs(self) -> &'static [ParamSpec] {
        static EQ: &[ParamSpec] = &[
            p("low", "Low", Decibels, -18.0, 18.0, 0.0, Linear),
            p("low_freq", "Low freq", Hz, 40.0, 600.0, 120.0, Log),
            p("mid", "Mid", Decibels, -18.0, 18.0, 0.0, Linear),
            p("mid_freq", "Mid freq", Hz, 150.0, 8000.0, 1000.0, Log),
            p("high", "High", Decibels, -18.0, 18.0, 0.0, Linear),
            p("high_freq", "High freq", Hz, 1500.0, 16000.0, 6000.0, Log),
        ];
        static FILTER: &[ParamSpec] = &[
            ch("type", "Type", FILTERS, 0.0),
            p("cutoff", "Cutoff", Hz, 20.0, 18000.0, 2000.0, Log),
            p("resonance", "Resonance", Percent, 0.0, 1.0, 0.2, Linear),
            p("lfo_depth", "LFO depth", Percent, 0.0, 1.0, 0.0, Linear),
            ch("lfo_div", "LFO division", DIV_LABELS, 11.0),
            p("mix", "Mix", Percent, 0.0, 1.0, 1.0, Linear),
        ];
        static DISTORTION: &[ParamSpec] = &[
            p("drive", "Drive", Decibels, 0.0, 40.0, 12.0, Linear),
            ch("shape", "Shape", &["Warm", "Hard", "Fold"], 0.0),
            p("tone", "Tone", Hz, 500.0, 18000.0, 9000.0, Log),
            p("output", "Output", Decibels, -30.0, 6.0, -6.0, Linear),
            p("mix", "Mix", Percent, 0.0, 1.0, 1.0, Linear),
        ];
        static CHORUS: &[ParamSpec] = &[
            p("rate", "Rate", Hz, 0.05, 8.0, 0.6, Log),
            p("depth", "Depth", Percent, 0.0, 1.0, 0.4, Linear),
            p("delay", "Delay", Seconds, 0.003, 0.03, 0.012, Log),
            p("mix", "Mix", Percent, 0.0, 1.0, 0.4, Linear),
        ];
        static DELAY: &[ParamSpec] = &[
            ch("div", "Division", DIV_LABELS, 7.0),
            p("feedback", "Feedback", Percent, 0.0, 0.95, 0.4, Linear),
            p("tone", "Tone", Hz, 300.0, 16000.0, 4500.0, Log),
            ch("ping_pong", "Ping-pong", ON_OFF, 1.0),
            p("mix", "Mix", Percent, 0.0, 1.0, 0.3, Linear),
        ];
        static REVERB: &[ParamSpec] = &[
            p("size", "Size", Percent, 0.0, 1.0, 0.6, Linear),
            p("decay", "Decay", Seconds, 0.2, 20.0, 2.2, Log),
            p("damp", "Damping", Hz, 500.0, 16000.0, 5500.0, Log),
            p("pre_delay", "Pre-delay", Seconds, 0.001, 0.2, 0.012, Log),
            p("low_cut", "Low cut", Hz, 20.0, 800.0, 160.0, Log),
            p("mix", "Mix", Percent, 0.0, 1.0, 0.25, Linear),
        ];
        static COMPRESSOR: &[ParamSpec] = &[
            p("threshold", "Threshold", Decibels, -50.0, 0.0, -18.0, Linear),
            p("ratio", "Ratio", Ratio, 1.0, 20.0, 4.0, Log),
            p("attack", "Attack", Seconds, 0.0002, 0.2, 0.01, Log),
            p("release", "Release", Seconds, 0.01, 2.0, 0.12, Log),
            p("makeup", "Make-up", Decibels, 0.0, 24.0, 0.0, Linear),
            p("mix", "Mix", Percent, 0.0, 1.0, 1.0, Linear),
        ];
        static LIMITER: &[ParamSpec] = &[
            p("gain", "Input gain", Decibels, -12.0, 24.0, 0.0, Linear),
            p("ceiling", "Ceiling", Decibels, -12.0, 0.0, -0.3, Linear),
            p("release", "Release", Seconds, 0.01, 1.0, 0.1, Log),
        ];
        static PHASER: &[ParamSpec] = &[
            p("rate", "Rate", Hz, 0.02, 8.0, 0.3, Log),
            p("depth", "Depth", Percent, 0.0, 1.0, 0.7, Linear),
            p("center", "Center", Hz, 100.0, 6000.0, 800.0, Log),
            p("feedback", "Feedback", Percent, 0.0, 0.95, 0.4, Linear),
            ch("stages", "Stages", &["4", "6", "8"], 1.0),
            p("offset", "Stereo offset", Percent, 0.0, 1.0, 0.5, Linear),
            p("mix", "Mix", Percent, 0.0, 1.0, 0.5, Linear),
        ];
        static FLANGER: &[ParamSpec] = &[
            p("rate", "Rate", Hz, 0.02, 5.0, 0.2, Log),
            p("depth", "Depth", Percent, 0.0, 1.0, 0.7, Linear),
            p("delay", "Delay", Seconds, 0.0005, 0.01, 0.003, Log),
            p("feedback", "Feedback", Percent, -0.95, 0.95, 0.5, Linear),
            p("offset", "Stereo offset", Percent, 0.0, 1.0, 0.5, Linear),
            p("mix", "Mix", Percent, 0.0, 1.0, 0.5, Linear),
        ];
        static CRUSHER: &[ParamSpec] = &[
            p("bits", "Bits", None, 1.0, 16.0, 8.0, Linear),
            p("rate", "Sample rate", Hz, 200.0, 48000.0, 12000.0, Log),
            p("jitter", "Clock jitter", Percent, 0.0, 1.0, 0.0, Linear),
            p("tone", "Tone", Hz, 500.0, 18000.0, 18000.0, Log),
            p("mix", "Mix", Percent, 0.0, 1.0, 1.0, Linear),
        ];
        static WIDTH: &[ParamSpec] = &[
            p("width", "Width", Percent, 0.0, 2.0, 1.3, Linear),
            p("mono_below", "Mono below", Hz, 20.0, 500.0, 120.0, Log),
            p("output", "Output", Decibels, -12.0, 6.0, 0.0, Linear),
        ];
        static SIDECHAIN: &[ParamSpec] = &[
            p("threshold", "Threshold", Decibels, -50.0, 0.0, -30.0, Linear),
            p("ratio", "Ratio", Ratio, 1.0, 20.0, 6.0, Log),
            p("attack", "Attack", Seconds, 0.0002, 0.2, 0.002, Log),
            p("release", "Release", Seconds, 0.01, 2.0, 0.16, Log),
            p("listen_below", "Listen below", Hz, 60.0, 18000.0, 150.0, Log),
            p("makeup", "Make-up", Decibels, 0.0, 24.0, 0.0, Linear),
            p("mix", "Mix", Percent, 0.0, 1.0, 1.0, Linear),
        ];
        static REPEAT: &[ParamSpec] = &[
            ch("on", "Repeat", ON_OFF, 0.0),
            ch("div", "Division", DIV_LABELS, 2.0),
            p("gate", "Gate", Percent, 0.05, 1.0, 1.0, Linear),
            p("fade", "Fade", Percent, 0.0, 1.0, 0.0, Linear),
            p("mix", "Mix", Percent, 0.0, 1.0, 1.0, Linear),
        ];
        match self {
            EffectKind::Repeat => REPEAT,
            EffectKind::Phaser => PHASER,
            EffectKind::Flanger => FLANGER,
            EffectKind::Crusher => CRUSHER,
            EffectKind::Width => WIDTH,
            EffectKind::Sidechain => SIDECHAIN,
            EffectKind::Eq => EQ,
            EffectKind::Filter => FILTER,
            EffectKind::Distortion => DISTORTION,
            EffectKind::Chorus => CHORUS,
            EffectKind::Delay => DELAY,
            EffectKind::Reverb => REVERB,
            EffectKind::Compressor => COMPRESSOR,
            EffectKind::Limiter => LIMITER,
        }
    }
}

/// Largest parameter count of any effect.
pub const MAX_FX_PARAMS: usize = 8;

/// Something a step lock or automation lane can address on its own track.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Target {
    /// Instrument parameter; for drums `lane * 16 + parameter`.
    Inst(u16),
    /// Channel strip parameter.
    Strip(u8),
    /// Insert effect parameter, by insert position.
    Fx { slot: u8, param: u8 },
}

#[cfg(test)]
mod tests {
    use super::*;

    fn all() -> impl Iterator<Item = &'static ParamSpec> {
        let new = FM.iter().chain(WAVETABLE).chain(GRANULAR);
        DRUM.iter()
            .chain(SYNTH)
            .chain(SAMPLER)
            .chain(new)
            .chain(STRIP)
            .chain(EffectKind::ALL.iter().flat_map(|k| k.specs()))
    }

    #[test]
    fn tables_are_consistent() {
        assert_eq!(DRUM.len(), drum::COUNT);
        assert_eq!(SYNTH.len(), synth::COUNT);
        assert_eq!(SAMPLER.len(), sampler::COUNT);
        assert_eq!(STRIP.len(), strip::COUNT);
        assert_eq!(SYNTH[synth::LEVEL].key, "level");
        assert_eq!(SYNTH[synth::LFO_DEST].key, "lfo_dest");
        assert_eq!(SAMPLER[sampler::OFFSET].key, "offset");
        assert_eq!((FM.len(), WAVETABLE.len(), GRANULAR.len()), (fm::COUNT, wavetable::COUNT, granular::COUNT));
        assert_eq!(FM[fm::OPS + 3 * fm::STRIDE + fm::VELOCITY].key, "op4_velocity");
        assert_eq!(WAVETABLE[wavetable::PHASE].key, "phase");
        assert_eq!(GRANULAR[granular::REPEAT].key, "repeat");
        assert_eq!(FM[voice::F_RELEASE].key, "f_release");
        assert_eq!(modulation::SOURCES.len(), modulation::source::COUNT);
        for (i, (label, _)) in RATIOS.iter().enumerate() {
            assert_eq!(*label, RATIO_LABELS[i]);
        }
        for kind in crate::InstrumentKind::ALL {
            let specs = kind.specs();
            let keys: std::collections::HashSet<_> = specs.iter().map(|s| s.key).collect();
            assert_eq!(keys.len(), specs.len(), "{kind:?} repeats a key");
            assert!(specs.len() <= 256, "a route's target must be able to name every parameter");
            if let Some(b) = kind.mod_base() {
                assert_eq!(specs[b].key, "macro1");
                assert_eq!(
                    specs[b + modulation::ROUTES + 5 * modulation::STRIDE + modulation::RANGE].key,
                    "mod6_range"
                );
                assert!((0..specs.len()).filter(|i| kind.can_modulate(*i)).count() > 8);
                assert!(!kind.can_modulate(b) && !kind.can_modulate(255));
            }
        }
        for (i, k) in EffectKind::ALL.iter().enumerate() {
            assert!(k.specs().len() <= MAX_FX_PARAMS, "{i}");
        }
        for s in all() {
            assert!(s.min < s.max && s.default >= s.min && s.default <= s.max, "{}", s.key);
            assert!(s.curve != Log || s.min > 0.0, "{}", s.key);
        }
    }

    #[test]
    fn normalised_round_trip_and_bad_input() {
        for s in all() {
            for n in [0.0, 0.25, 0.5, 1.0] {
                let v = s.from_norm(n);
                assert!((s.from_norm(s.to_norm(v)) - v).abs() <= (s.max - s.min) * 1e-3, "{}", s.key);
            }
            for bad in [f32::NAN, f32::INFINITY, -1e30, 1e30] {
                let v = s.sanitize(bad);
                assert!(v >= s.min && v <= s.max);
            }
        }
    }
}
