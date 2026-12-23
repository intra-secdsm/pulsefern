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
        if self.curve == Curve::Stepped {
            v.round()
        } else {
            v
        }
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
    ParamSpec {
        key,
        name,
        unit,
        min,
        max,
        default,
        curve,
        labels: &[],
    }
}
const fn ch(
    key: &'static str,
    name: &'static str,
    labels: &'static [&'static str],
    default: f32,
) -> ParamSpec {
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
const DIV_LABELS: &[&str] = &[
    "1/32", "1/16T", "1/16", "1/8T", "1/16D", "1/8", "1/4T", "1/8D", "1/4", "1/4D", "1/2", "1/1",
];
const ON_OFF: &[&str] = &["Off", "On"];
const WAVES: &[&str] = &["Saw", "Pulse", "Triangle", "Sine"];
pub const FILTERS: &[&str] = &[
    "Low-pass 24",
    "Low-pass 12",
    "High-pass",
    "Band-pass",
    "Notch",
];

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

/// Shared by the mono bass and the polyphonic synth.
pub static SYNTH: &[ParamSpec] = &[
    ch("osc1_wave", "Osc 1 wave", WAVES, 0.0),
    ch("osc2_wave", "Osc 2 wave", WAVES, 0.0),
    p("osc_mix", "Osc mix", Percent, 0.0, 1.0, 0.3, Linear),
    p(
        "osc2_semi",
        "Osc 2 pitch",
        Semitones,
        -24.0,
        24.0,
        0.0,
        Stepped,
    ),
    p("osc2_fine", "Osc 2 detune", Cents, -50.0, 50.0, 7.0, Linear),
    p(
        "pulse_width",
        "Pulse width",
        Percent,
        0.05,
        0.95,
        0.5,
        Linear,
    ),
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
    p(
        "filter_drive",
        "Filter drive",
        Percent,
        0.0,
        1.0,
        0.1,
        Linear,
    ),
    p("f_attack", "Filter attack", Seconds, 0.001, 8.0, 0.003, Log),
    p("f_decay", "Filter decay", Seconds, 0.005, 8.0, 0.25, Log),
    p(
        "f_sustain",
        "Filter sustain",
        Percent,
        0.0,
        1.0,
        0.2,
        Linear,
    ),
    p("f_release", "Filter release", Seconds, 0.005, 8.0, 0.2, Log),
    p("a_attack", "Amp attack", Seconds, 0.001, 8.0, 0.003, Log),
    p("a_decay", "Amp decay", Seconds, 0.005, 8.0, 0.3, Log),
    p("a_sustain", "Amp sustain", Percent, 0.0, 1.0, 0.7, Linear),
    p("a_release", "Amp release", Seconds, 0.005, 8.0, 0.15, Log),
    ch(
        "lfo_wave",
        "LFO wave",
        &["Sine", "Triangle", "Square", "Saw", "S&H"],
        0.0,
    ),
    p("lfo_rate", "LFO rate", Hz, 0.02, 30.0, 2.0, Log),
    ch("lfo_sync", "LFO sync", ON_OFF, 0.0),
    ch("lfo_div", "LFO division", DIV_LABELS, 5.0),
    p("lfo_depth", "LFO depth", Percent, 0.0, 1.0, 0.0, Linear),
    ch(
        "lfo_dest",
        "LFO target",
        &["Cutoff", "Pitch", "Amp", "Pulse width", "Pan"],
        0.0,
    ),
    ch("lfo_retrig", "LFO retrigger", ON_OFF, 0.0),
    p(
        "velocity",
        "Velocity amount",
        Percent,
        0.0,
        1.0,
        0.5,
        Linear,
    ),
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
    pub const COUNT: usize = 38;
}

pub static SAMPLER: &[ParamSpec] = &[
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
    p(
        "loop_fade",
        "Loop crossfade",
        Seconds,
        0.001,
        0.25,
        0.01,
        Log,
    ),
    p("attack", "Attack", Seconds, 0.001, 8.0, 0.001, Log),
    p("decay", "Decay", Seconds, 0.005, 8.0, 0.3, Log),
    p("sustain", "Sustain", Percent, 0.0, 1.0, 1.0, Linear),
    p("release", "Release", Seconds, 0.005, 8.0, 0.05, Log),
    ch("filter_type", "Filter type", FILTERS, 1.0),
    p("cutoff", "Cutoff", Hz, 20.0, 18000.0, 18000.0, Log),
    p("resonance", "Resonance", Percent, 0.0, 1.0, 0.0, Linear),
    p(
        "velocity",
        "Velocity amount",
        Percent,
        0.0,
        1.0,
        0.7,
        Linear,
    ),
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
    pub const COUNT: usize = 21;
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
}

impl EffectKind {
    pub const ALL: [EffectKind; 8] = [
        EffectKind::Eq,
        EffectKind::Filter,
        EffectKind::Distortion,
        EffectKind::Chorus,
        EffectKind::Delay,
        EffectKind::Reverb,
        EffectKind::Compressor,
        EffectKind::Limiter,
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
            p(
                "threshold",
                "Threshold",
                Decibels,
                -50.0,
                0.0,
                -18.0,
                Linear,
            ),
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
        match self {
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
        DRUM.iter()
            .chain(SYNTH)
            .chain(SAMPLER)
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
        for (i, k) in EffectKind::ALL.iter().enumerate() {
            assert!(k.specs().len() <= MAX_FX_PARAMS, "{i}");
        }
        for s in all() {
            assert!(
                s.min < s.max && s.default >= s.min && s.default <= s.max,
                "{}",
                s.key
            );
            assert!(s.curve != Log || s.min > 0.0, "{}", s.key);
        }
    }

    #[test]
    fn normalised_round_trip_and_bad_input() {
        for s in all() {
            for n in [0.0, 0.25, 0.5, 1.0] {
                let v = s.from_norm(n);
                assert!(
                    (s.from_norm(s.to_norm(v)) - v).abs() <= (s.max - s.min) * 1e-3,
                    "{}",
                    s.key
                );
            }
            for bad in [f32::NAN, f32::INFINITY, -1e30, 1e30] {
                let v = s.sanitize(bad);
                assert!(v >= s.min && v <= s.max);
            }
        }
    }
}
