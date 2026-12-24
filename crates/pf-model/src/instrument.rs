use crate::*;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

pub const MAX_LANES: usize = 16;

type KeyedValues = BTreeMap<String, f32>;

fn to_keys(specs: &[ParamSpec], v: &[f32]) -> KeyedValues {
    specs.iter().zip(v).map(|(s, v)| (s.key.to_string(), *v)).collect()
}
/// Values as stored. The modulation block is mostly unused, so its parameters
/// are written only where they differ from their defaults.
fn to_file(kind: InstrumentKind, v: &[f32]) -> KeyedValues {
    let mut m = to_keys(kind.specs(), v);
    if let Some(b) = kind.mod_base() {
        for (s, v) in kind.specs().iter().zip(v).skip(b).take(modulation::COUNT) {
            if *v == s.default {
                m.remove(s.key);
            }
        }
    }
    m
}
/// Missing keys take defaults and unknown keys are ignored, which is what lets
/// older and newer files load after parameters are appended.
fn from_keys(specs: &[ParamSpec], m: &KeyedValues) -> Vec<f32> {
    specs.iter().map(|s| m.get(s.key).map_or(s.default, |v| s.sanitize(*v))).collect()
}
pub fn defaults(specs: &[ParamSpec]) -> Vec<f32> {
    specs.iter().map(|s| s.default).collect()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum InstrumentKind {
    Drum,
    Bass,
    Poly,
    Sampler,
    Fm,
    Wavetable,
    Granular,
}

impl InstrumentKind {
    pub const ALL: [InstrumentKind; 7] = [
        InstrumentKind::Drum,
        InstrumentKind::Bass,
        InstrumentKind::Poly,
        InstrumentKind::Sampler,
        InstrumentKind::Fm,
        InstrumentKind::Wavetable,
        InstrumentKind::Granular,
    ];
    pub fn name(self) -> &'static str {
        match self {
            InstrumentKind::Drum => "Drum machine",
            InstrumentKind::Bass => "Mono bass",
            InstrumentKind::Poly => "Poly synth",
            InstrumentKind::Sampler => "Sampler",
            InstrumentKind::Fm => "FM synth",
            InstrumentKind::Wavetable => "Wavetable synth",
            InstrumentKind::Granular => "Granular synth",
        }
    }
    /// Parameter table for one lane (drums) or the whole instrument.
    pub fn specs(self) -> &'static [ParamSpec] {
        match self {
            InstrumentKind::Drum => DRUM,
            InstrumentKind::Bass | InstrumentKind::Poly => SYNTH,
            InstrumentKind::Sampler => SAMPLER,
            InstrumentKind::Fm => FM,
            InstrumentKind::Wavetable => WAVETABLE,
            InstrumentKind::Granular => GRANULAR,
        }
    }
    /// Whether the instrument plays an audio file of the project.
    pub fn uses_sample(self) -> bool {
        matches!(self, InstrumentKind::Sampler | InstrumentKind::Granular)
    }
    /// Parameter that sets the overall level.
    pub fn level_param(self) -> usize {
        match self {
            InstrumentKind::Drum => drum::LEVEL,
            InstrumentKind::Bass | InstrumentKind::Poly => synth::LEVEL,
            InstrumentKind::Sampler => sampler::GAIN,
            _ => voice::LEVEL,
        }
    }
    /// Parameter that opens the filter, or the volume where there is none.
    pub fn cutoff_param(self) -> Option<usize> {
        match self {
            InstrumentKind::Drum => None,
            InstrumentKind::Bass | InstrumentKind::Poly => Some(synth::CUTOFF),
            InstrumentKind::Sampler => Some(sampler::CUTOFF),
            _ => Some(voice::CUTOFF),
        }
    }
    /// Where the modulation block starts. Drums have none.
    pub fn mod_base(self) -> Option<usize> {
        match self {
            InstrumentKind::Drum => None,
            InstrumentKind::Bass | InstrumentKind::Poly => Some(synth::MOD),
            InstrumentKind::Sampler => Some(sampler::MOD),
            _ => Some(voice::MOD),
        }
    }
    /// Whether a route may target parameter `i`. Choices cannot be modulated,
    /// and neither can the modulation block, so routes cannot change routes.
    /// A route may still reach the amplifier or filter envelope or the synth
    /// LFO that drives it; that loop is one control step late and every value
    /// is clamped to its range, so it stays bounded.
    pub fn can_modulate(self, i: usize) -> bool {
        self.mod_base().is_some_and(|b| {
            !(b..b + modulation::COUNT).contains(&i) && self.specs().get(i).is_some_and(ParamSpec::smoothed)
        })
    }
    /// Sources that exist in this instrument, `Off` first.
    pub fn mod_sources(self) -> impl Iterator<Item = usize> {
        use modulation::source::*;
        (0..COUNT).filter(move |s| match *s {
            SYNTH_LFO => matches!(self, InstrumentKind::Bass | InstrumentKind::Poly),
            FILTER_ENV => self != InstrumentKind::Sampler,
            _ => true,
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum DrumModel {
    Kick,
    Snare,
    Clap,
    ClosedHat,
    OpenHat,
    Rim,
    Tom,
    Cymbal,
    Cowbell,
    Shaker,
    Zap,
}

impl DrumModel {
    pub const ALL: [DrumModel; 11] = [
        DrumModel::Kick,
        DrumModel::Snare,
        DrumModel::Clap,
        DrumModel::ClosedHat,
        DrumModel::OpenHat,
        DrumModel::Rim,
        DrumModel::Tom,
        DrumModel::Cymbal,
        DrumModel::Cowbell,
        DrumModel::Shaker,
        DrumModel::Zap,
    ];
    pub fn name(self) -> &'static str {
        match self {
            DrumModel::Kick => "Kick",
            DrumModel::Snare => "Snare",
            DrumModel::Clap => "Clap",
            DrumModel::ClosedHat => "Closed hat",
            DrumModel::OpenHat => "Open hat",
            DrumModel::Rim => "Rimshot",
            DrumModel::Tom => "Tom",
            DrumModel::Cymbal => "Cymbal",
            DrumModel::Cowbell => "Cowbell",
            DrumModel::Shaker => "Shaker",
            DrumModel::Zap => "Zap",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(from = "LaneRepr", into = "LaneRepr")]
pub struct DrumLane {
    pub name: String,
    pub model: DrumModel,
    /// Lanes sharing a non-zero group cut each other off.
    pub choke: u8,
    /// Optional sample layered over, or replacing, the synthesized voice.
    pub sample: Option<AssetId>,
    pub params: Vec<f32>,
}

#[derive(Serialize, Deserialize)]
struct LaneRepr {
    name: String,
    model: DrumModel,
    choke: u8,
    sample: Option<AssetId>,
    params: KeyedValues,
}
impl From<LaneRepr> for DrumLane {
    fn from(r: LaneRepr) -> Self {
        Self { params: from_keys(DRUM, &r.params), name: r.name, model: r.model, choke: r.choke, sample: r.sample }
    }
}
impl From<DrumLane> for LaneRepr {
    fn from(l: DrumLane) -> Self {
        Self { params: to_keys(DRUM, &l.params), name: l.name, model: l.model, choke: l.choke, sample: l.sample }
    }
}

impl DrumLane {
    pub fn new(name: &str, model: DrumModel, set: &[(usize, f32)]) -> Self {
        let mut params = defaults(DRUM);
        for &(i, v) in set {
            params[i] = DRUM[i].sanitize(v);
        }
        let choke = u8::from(matches!(model, DrumModel::ClosedHat | DrumModel::OpenHat));
        Self { name: name.into(), model, choke, sample: None, params }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(from = "InstrumentRepr", into = "InstrumentRepr")]
pub struct Instrument {
    pub kind: InstrumentKind,
    pub preset: String,
    /// Empty for drums, whose parameters live on the lanes.
    pub params: Vec<f32>,
    pub lanes: Vec<DrumLane>,
    pub sample: Option<AssetId>,
}

#[derive(Serialize, Deserialize)]
struct InstrumentRepr {
    kind: InstrumentKind,
    preset: String,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    params: KeyedValues,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    lanes: Vec<DrumLane>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    sample: Option<AssetId>,
}
impl From<InstrumentRepr> for Instrument {
    fn from(r: InstrumentRepr) -> Self {
        let params = if r.kind == InstrumentKind::Drum { vec![] } else { from_keys(r.kind.specs(), &r.params) };
        Self { kind: r.kind, preset: r.preset, params, lanes: r.lanes, sample: r.sample }
    }
}
impl From<Instrument> for InstrumentRepr {
    fn from(i: Instrument) -> Self {
        Self {
            params: if i.kind == InstrumentKind::Drum { BTreeMap::new() } else { to_file(i.kind, &i.params) },
            kind: i.kind,
            preset: i.preset,
            lanes: i.lanes,
            sample: i.sample,
        }
    }
}

impl Instrument {
    pub fn new(kind: InstrumentKind) -> Self {
        let mut i = Self { kind, preset: "Init".into(), params: vec![], lanes: vec![], sample: None };
        match kind {
            InstrumentKind::Drum => i.lanes = Self::default_kit(),
            InstrumentKind::Bass => {
                i.params = defaults(SYNTH);
                i.params[synth::CUTOFF] = 600.0;
                i.params[synth::WIDTH] = 0.0;
                i.params[synth::OSC_MIX] = 0.0;
            }
            _ => i.params = defaults(kind.specs()),
        }
        i
    }
    fn default_kit() -> Vec<DrumLane> {
        use DrumModel::*;
        use drum::*;
        vec![
            DrumLane::new("Kick", Kick, &[(DECAY, 0.42), (SWEEP, 0.55), (SNAP, 0.35)]),
            DrumLane::new("Snare", Snare, &[(DECAY, 0.2), (LEVEL, -3.0)]),
            DrumLane::new("Clap", Clap, &[(DECAY, 0.22), (LEVEL, -4.0)]),
            DrumLane::new("Closed hat", ClosedHat, &[(DECAY, 0.05), (LEVEL, -9.0)]),
            DrumLane::new("Open hat", OpenHat, &[(DECAY, 0.35), (LEVEL, -10.0)]),
            DrumLane::new("Rimshot", Rim, &[(DECAY, 0.05), (LEVEL, -6.0)]),
            DrumLane::new("Low tom", Tom, &[(TUNE, -5.0), (DECAY, 0.35), (LEVEL, -5.0), (PAN, -0.25)]),
            DrumLane::new("High tom", Tom, &[(TUNE, 4.0), (DECAY, 0.25), (LEVEL, -5.0), (PAN, 0.25)]),
            DrumLane::new("Cymbal", Cymbal, &[(DECAY, 1.6), (LEVEL, -11.0), (PAN, 0.15)]),
            DrumLane::new("Cowbell", Cowbell, &[(DECAY, 0.18), (LEVEL, -10.0), (PAN, -0.15)]),
            DrumLane::new("Shaker", Shaker, &[(DECAY, 0.08), (LEVEL, -11.0), (PAN, 0.3)]),
            DrumLane::new("Zap", Zap, &[(DECAY, 0.15), (LEVEL, -9.0)]),
        ]
    }
    pub fn is_drum(&self) -> bool {
        self.kind == InstrumentKind::Drum
    }
    fn locate(&self, id: u16) -> Option<(&'static ParamSpec, &Vec<f32>, usize)> {
        let (vals, i) = if self.is_drum() {
            (&self.lanes.get((id / DRUM_STRIDE) as usize)?.params, (id % DRUM_STRIDE) as usize)
        } else {
            (&self.params, id as usize)
        };
        Some((self.kind.specs().get(i)?, vals, i))
    }
    pub fn spec(&self, id: u16) -> Option<&'static ParamSpec> {
        self.locate(id).map(|l| l.0)
    }
    pub fn param(&self, id: u16) -> Option<f32> {
        self.locate(id).and_then(|(_, v, i)| v.get(i).copied())
    }
    pub fn set_param(&mut self, id: u16, v: f32) {
        let Some((spec, _, i)) = self.locate(id) else {
            return;
        };
        let v = spec.sanitize(v);
        let vals = if self.is_drum() { &mut self.lanes[(id / DRUM_STRIDE) as usize].params } else { &mut self.params };
        if let Some(x) = vals.get_mut(i) {
            *x = v;
        }
    }
    /// Set one route of the modulation matrix; used by factory content.
    pub fn route(&mut self, slot: usize, source: usize, target: usize, amount: f32, both_ways: bool) {
        use modulation::*;
        let Some(b) = self.kind.mod_base().filter(|_| slot < SLOTS) else { return };
        let at = b + ROUTES + slot * STRIDE;
        for (i, v) in [(SOURCE, source as f32), (TARGET, target as f32), (AMOUNT, amount)] {
            self.set_param((at + i) as u16, v);
        }
        self.set_param((at + RANGE) as u16, f32::from(both_ways));
    }
    pub fn assets(&self) -> impl Iterator<Item = AssetId> + '_ {
        self.sample.into_iter().chain(self.lanes.iter().filter_map(|l| l.sample))
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(from = "EffectRepr", into = "EffectRepr")]
pub struct Effect {
    pub id: SlotId,
    pub kind: EffectKind,
    pub bypass: bool,
    pub params: Vec<f32>,
    /// The track a sidechain listens to.
    pub key: Option<TrackId>,
}

#[derive(Serialize, Deserialize)]
struct EffectRepr {
    id: SlotId,
    kind: EffectKind,
    bypass: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    key: Option<TrackId>,
    params: KeyedValues,
}
impl From<EffectRepr> for Effect {
    fn from(r: EffectRepr) -> Self {
        Self { id: r.id, kind: r.kind, bypass: r.bypass, params: from_keys(r.kind.specs(), &r.params), key: r.key }
    }
}
impl From<Effect> for EffectRepr {
    fn from(e: Effect) -> Self {
        Self { id: e.id, kind: e.kind, bypass: e.bypass, params: to_keys(e.kind.specs(), &e.params), key: e.key }
    }
}

impl Effect {
    pub fn new(id: SlotId, kind: EffectKind) -> Self {
        Self { id, kind, bypass: false, params: defaults(kind.specs()), key: None }
    }
    /// Builder used by factory content; `key` must exist.
    pub fn with(mut self, key: &str, v: f32) -> Self {
        let i = self.kind.specs().iter().position(|s| s.key == key);
        debug_assert!(i.is_some(), "unknown effect parameter {key}");
        if let Some(i) = i {
            self.params[i] = self.kind.specs()[i].sanitize(v);
        }
        self
    }
}
