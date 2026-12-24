//! Factory samples, computed from scratch with this repository's own DSP.
use pf_dsp::{Block, Ctx, FxUnit, QUANTUM, Svf, SvfCoef};
use pf_instruments::{DrumMachine, Trigger};
use pf_model::*;
use std::f32::consts::TAU;
use std::sync::{Arc, OnceLock};

const RATE: u32 = 48_000;

type Frames = Vec<[f32; 2]>;
type Generator = fn() -> Frames;

/// Name and generator of every sample.
static TABLE: [(&str, Generator); 10] = [
    ("Break Cellar 165", cellar),
    ("Break Porch 90", porch),
    ("Break Kiln 135", kiln),
    ("Vinyl Dust", vinyl),
    ("Minor Stab", stab),
    ("Glass Pluck", glass),
    ("Anvil", anvil),
    ("Choir Breath", choir),
    ("Bowed Tin", bowed),
    ("Rain Garden", rain),
];

/// Original samples, generated deterministically. The breaks are two bars long
/// at the tempo in their name; tonal samples are rooted on C4.
pub fn samples() -> Vec<(&'static str, SampleData)> {
    TABLE.iter().map(|(name, make)| (*name, SampleData { rate: RATE, frames: normalized(make()) })).collect()
}

/// The rhythm inside a factory break: its tempo, and its kick, snare, hat and
/// extra rows with one character per sixteenth. Digits are velocities in tenths.
pub struct BreakRhythm {
    pub bpm: f64,
    pub rows: [&'static str; 4],
}

/// What a factory break plays, or `None` for any other sample.
pub fn break_rhythm(sample: &str) -> Option<BreakRhythm> {
    let (bpm, rows) = match sample {
        "Break Cellar 165" => (165.0, CELLAR),
        "Break Porch 90" => (90.0, PORCH),
        "Break Kiln 135" => (135.0, KILN),
        _ => return None,
    };
    Some(BreakRhythm { bpm, rows })
}

impl BreakRhythm {
    /// Velocity of `row` at a sixteenth, 0 where it rests.
    pub fn at(&self, row: usize, step: usize) -> u32 {
        let c = self.rows[row].chars().filter(|c| *c != ' ').nth(step);
        c.and_then(|c| c.to_digit(10)).unwrap_or(0)
    }
}

/// Reuse or add the factory sample `name` as a project asset.
pub fn add_sample(p: &mut Project, name: &str) -> Option<AssetId> {
    static CACHE: OnceLock<Vec<(&'static str, Arc<SampleData>)>> = OnceLock::new();
    let all = CACHE.get_or_init(|| samples().into_iter().map(|(n, d)| (n, Arc::new(d))).collect());
    let data = &all.iter().find(|s| s.0 == name)?.1;
    if let Some(a) = p.assets.iter().find(|a| a.data.as_ref().is_some_and(|d| Arc::ptr_eq(d, data))) {
        return Some(a.id);
    }
    let id = AssetId(p.fresh());
    p.assets.push(Asset {
        id,
        name: name.into(),
        source: "Synthesized by Pulsefern (MIT OR Apache-2.0)".into(),
        hash: String::new(),
        data: Some(data.clone()),
    });
    Some(id)
}

fn normalized(mut f: Frames) -> Frames {
    let peak = f.iter().flatten().fold(1e-6f32, |a, x| a.max(x.abs()));
    f.iter_mut().flatten().for_each(|x| *x *= 0.89 / peak);
    f
}

fn seconds(s: f32) -> usize {
    (s * RATE as f32) as usize
}

fn effects(f: &mut Frames, bpm: f64, chain: &[Effect]) {
    let ctx = Ctx::new(RATE, bpm);
    let mut units: Vec<_> = chain.iter().map(|e| FxUnit::new(e.kind, &e.params, false, RATE as f32)).collect();
    f.resize(f.len().next_multiple_of(QUANTUM), [0.0; 2]);
    for b in f.chunks_mut(QUANTUM) {
        let mut l: Block = std::array::from_fn(|i| b[i][0]);
        let mut r: Block = std::array::from_fn(|i| b[i][1]);
        units.iter_mut().for_each(|u| u.process(&mut l, &mut r, &ctx));
        for (i, x) in b.iter_mut().enumerate() {
            *x = [l[i], r[i]];
        }
    }
}

fn effect(kind: EffectKind, set: &[(&str, f32)]) -> Effect {
    set.iter().fold(Effect::new(SlotId(0), kind), |e, (k, v)| e.with(k, *v))
}

/// Play a two-bar rhythm on a drum machine and keep its second pass, whose
/// start already contains the tail of its end. Digits are velocities in tenths;
/// `drag` is how late, in seconds, the quieter hits fall.
fn break_loop(bpm: f64, kit: Vec<DrumLane>, rows: &[&str], drag: f32, chain: &[Effect]) -> Frames {
    let mut instrument = Instrument::new(InstrumentKind::Drum);
    instrument.lanes = kit;
    let mut drums = DrumMachine::new(&instrument, &|_| None, RATE as f32);
    let step = RATE as f64 * 15.0 / bpm;
    let len = (step * 32.0).round() as usize;
    let mut rng = Rng::new(bpm as u64);
    let mut hits: Vec<(usize, u8, u8)> = vec![];
    for (lane, row) in rows.iter().enumerate() {
        for (i, c) in row.chars().filter(|c| *c != ' ').enumerate() {
            let Some(v) = c.to_digit(10) else { continue };
            // Only ever late: an early hit would be cut off by slicing.
            let late = seconds(drag * (1.0 - v as f32 / 9.0) + 0.002 * rng.unit());
            let vel = (v as i32 * 14 + rng.range(-4, 1)).clamp(1, 127) as u8;
            hits.extend([0, len].map(|pass| (pass + (i as f64 * step) as usize + late, lane as u8, vel)));
        }
    }
    hits.sort_unstable();
    let mut out = Vec::with_capacity(len * 2 + QUANTUM);
    let mut next = hits.iter().peekable();
    while out.len() < len * 2 {
        let (mut l, mut r): (Block, Block) = ([0.0; QUANTUM], [0.0; QUANTUM]);
        let mut from = 0;
        while let Some(&(t, pitch, vel)) = next.next_if(|h| h.0 < out.len() + QUANTUM) {
            let to = t - out.len();
            drums.render(&mut l, &mut r, from, to);
            from = to;
            let t = Trigger { id: 0, pitch, vel, accent: false, glide: false, slide: 0, len_samples: 1.0, locks: &[] };
            drums.note_on(&t);
        }
        drums.render(&mut l, &mut r, from, QUANTUM);
        out.extend((0..QUANTUM).map(|i| [l[i], r[i]]));
    }
    effects(&mut out, bpm, chain);
    out.drain(..len);
    out.truncate(len);
    out
}

const CELLAR: [&str; 4] = [
    "9... ..7. ..9. .... 8..8 .... ..9. ....",
    ".... 9..3 .3.. 9..4 .... 9.3. ...3 9.47",
    "7.4. 7.4. 7.4. 7.4. 7.4. 7.44 7.4. 7.4.",
    "8... 5... 7... 5... 7... 5... 7... 5.5.",
];

/// Fast, dry and bright, with a busy snare hand.
fn cellar() -> Frames {
    use drum::*;
    let kit = vec![
        DrumLane::new("Kick", DrumModel::Kick, &[(TUNE, 6.0), (DECAY, 0.2), (SWEEP, 0.35), (SNAP, 0.5), (DRIVE, 0.4)]),
        DrumLane::new("Snare", DrumModel::Snare, &[(TUNE, 4.0), (DECAY, 0.2), (SNAP, 0.45), (DRIVE, 0.3)]),
        DrumLane::new("Hat", DrumModel::ClosedHat, &[(DECAY, 0.07), (SNAP, 0.8), (LEVEL, -10.0), (PAN, 0.2)]),
        DrumLane::new("Ride", DrumModel::Cymbal, &[(DECAY, 0.5), (SNAP, 0.5), (LEVEL, -15.0), (PAN, -0.2)]),
    ];
    let chain = [
        effect(EffectKind::Compressor, &[("threshold", -20.0), ("ratio", 5.0), ("attack", 0.006), ("release", 0.07)]),
        effect(EffectKind::Distortion, &[("drive", 9.0), ("tone", 9_500.0)]),
        effect(EffectKind::Reverb, &[("size", 0.12), ("decay", 0.35), ("mix", 0.14)]),
    ];
    break_loop(165.0, kit, &CELLAR, 0.006, &chain)
}

const PORCH: [&str; 4] = [
    "9... ...6 ..8. .... 9.6. .... .8.. 7...",
    ".... 9... .3.. 9..3 .... 9..3 .... 9...",
    "7.5. 7.5. 7.5. 7.3. 7.5. 7.55 7.5. 7...",
    ".... .... .... .... .... .... .... ..6.",
];

/// Slow, dull and behind the beat.
fn porch() -> Frames {
    use drum::*;
    let kit = vec![
        DrumLane::new("Kick", DrumModel::Kick, &[(TUNE, 2.0), (DECAY, 0.34), (SWEEP, 0.3), (SNAP, 0.35), (DRIVE, 0.5)]),
        DrumLane::new(
            "Snare",
            DrumModel::Snare,
            &[(TUNE, -3.0), (DECAY, 0.26), (TONE, 0.2), (SNAP, 0.5), (DRIVE, 0.5)],
        ),
        DrumLane::new("Hat", DrumModel::ClosedHat, &[(TUNE, -5.0), (DECAY, 0.06), (SNAP, 0.8), (LEVEL, -10.0)]),
        DrumLane::new("Open", DrumModel::OpenHat, &[(TUNE, -5.0), (DECAY, 0.4), (SNAP, 0.7), (LEVEL, -13.0)]),
    ];
    let chain = [
        effect(EffectKind::Compressor, &[("threshold", -22.0), ("ratio", 4.0), ("attack", 0.012), ("release", 0.16)]),
        effect(EffectKind::Distortion, &[("drive", 12.0), ("tone", 5_200.0)]),
        effect(EffectKind::Eq, &[("low", 3.0), ("mid", 2.0), ("mid_freq", 420.0), ("high", -5.0)]),
        effect(EffectKind::Reverb, &[("size", 0.2), ("decay", 0.5), ("damp", 3_000.0), ("mix", 0.16)]),
    ];
    break_loop(90.0, kit, &PORCH, 0.022, &chain)
}

const KILN: [&str; 4] = [
    "9..7 .... 8.6. .... 9... ..7. .7.. ....",
    ".... 9..3 .... 9... .3.. 9... 3..5 9...",
    "7.7. 7.7. 7.7. 7.74 7.7. 7.7. 7.7. 7...",
    ".... .... .... .... .... .... .... ..67",
];

/// Syncopated and heavily pressed together.
fn kiln() -> Frames {
    use drum::*;
    let kit = vec![
        DrumLane::new("Kick", DrumModel::Kick, &[(TUNE, 4.0), (DECAY, 0.28), (SWEEP, 0.5), (SNAP, 0.6), (DRIVE, 0.6)]),
        DrumLane::new("Snare", DrumModel::Snare, &[(TUNE, 1.0), (DECAY, 0.24), (TONE, 0.6), (SNAP, 0.6), (DRIVE, 0.5)]),
        DrumLane::new("Hat", DrumModel::ClosedHat, &[(TUNE, -2.0), (DECAY, 0.09), (SNAP, 0.6), (LEVEL, -9.0)]),
        DrumLane::new("Tom", DrumModel::Tom, &[(TUNE, 2.0), (DECAY, 0.24), (LEVEL, -5.0), (PAN, 0.2)]),
    ];
    let chain = [
        effect(EffectKind::Compressor, &[("threshold", -26.0), ("ratio", 8.0), ("attack", 0.004), ("release", 0.09)]),
        effect(EffectKind::Distortion, &[("drive", 14.0), ("shape", 1.0), ("tone", 8_000.0)]),
        effect(EffectKind::Reverb, &[("size", 0.25), ("decay", 0.4), ("mix", 0.12)]),
    ];
    break_loop(135.0, kit, &KILN, 0.008, &chain)
}

/// Four seconds of surface noise with irregular crackle.
fn vinyl() -> Frames {
    let mut rng = Rng::new(33);
    let mut noise = || rng.unit() * 2.0 - 1.0;
    let mut f: Frames = (0..seconds(4.0)).map(|_| [noise() * 0.035, noise() * 0.035]).collect();
    for _ in 0..150 {
        let at = rng.below(f.len());
        let size = 0.12 + rng.unit().powi(5) * 0.9;
        let pan = rng.unit();
        let hz = 1_200.0 + 3_500.0 * rng.unit();
        for i in 0..seconds(0.004).min(f.len() - at) {
            let t = i as f32 / RATE as f32;
            let y = size * (TAU * hz * t).sin() * (-t * 1_400.0).exp();
            f[at + i][0] += y * (1.0 - pan);
            f[at + i][1] += y * pan;
        }
    }
    let chain =
        [effect(EffectKind::Eq, &[("low", -14.0), ("low_freq", 250.0), ("high", -8.0), ("high_freq", 5_000.0)])];
    effects(&mut f, 120.0, &chain);
    f
}

/// A minor seventh chord as if lifted from a worn record.
fn stab() -> Frames {
    let mut f = vec![[0.0f32; 2]; seconds(1.4)];
    for (k, semis) in [0.0, 3.0, 7.0, 10.0, 12.0].into_iter().enumerate() {
        for (side, cents) in [(0, -6.0f32), (1, 7.0)] {
            let hz = pitch_hz(60.0 + semis + cents * 0.01);
            // Harmonics up to 5 kHz with a brightness that dies away first.
            for h in 1..=(5_000.0 / hz) as usize {
                let (w, h) = (TAU * hz * h as f32 / RATE as f32, h as f32);
                for (i, x) in f.iter_mut().enumerate() {
                    let t = i as f32 / RATE as f32;
                    let env = (t * 400.0).min(1.0) * (-t * (4.0 + h * 1.6)).exp();
                    x[side] += (w * i as f32 + k as f32).sin() * env / h;
                }
            }
        }
    }
    let chain = [
        effect(EffectKind::Distortion, &[("drive", 4.0), ("tone", 6_000.0)]),
        effect(EffectKind::Reverb, &[("size", 0.5), ("decay", 1.2), ("mix", 0.25)]),
    ];
    effects(&mut f, 120.0, &chain);
    fade_out(&mut f, 0.2);
    f
}

/// Struck resonator: each mode is (frequency ratio, level, decay per second).
fn modes(hz: f32, length: f32, modes: &[(f32, f32, f32)]) -> Frames {
    let mut f = vec![[0.0f32; 2]; seconds(length)];
    for (k, &(ratio, level, decay)) in modes.iter().enumerate() {
        let w = TAU * hz * ratio / RATE as f32;
        let pan = 0.5 + 0.3 * if k % 2 == 0 { k as f32 } else { -(k as f32) } / modes.len() as f32;
        for (i, x) in f.iter_mut().enumerate() {
            let t = i as f32 / RATE as f32;
            let y = (w * i as f32).sin() * level * (-t * decay).exp() * (t * 1_500.0).min(1.0);
            x[0] += y * (1.0 - pan);
            x[1] += y * pan;
        }
    }
    fade_out(&mut f, 0.1);
    f
}

fn glass() -> Frames {
    let set = [(1.0, 1.0, 3.2), (2.0, 0.35, 5.0), (3.0, 0.22, 9.0), (5.4, 0.12, 16.0), (8.9, 0.06, 30.0)];
    modes(pitch_hz(60.0), 1.6, &set)
}

fn anvil() -> Frames {
    let set = [
        (1.0, 0.8, 4.0),
        (1.47, 0.7, 5.5),
        (2.09, 0.6, 5.0),
        (2.83, 0.5, 8.0),
        (3.91, 0.45, 9.0),
        (5.23, 0.35, 14.0),
        (7.1, 0.3, 22.0),
        (11.3, 0.25, 60.0),
    ];
    let mut f = modes(410.0, 1.5, &set);
    effects(&mut f, 120.0, &[effect(EffectKind::Distortion, &[("drive", 10.0), ("tone", 12_000.0)])]);
    f
}

/// Voices holding C4 for five seconds while their mouths move from "oo" over
/// "ah" to "ee", with breath in the same formants. Made for the granular synth.
fn choir() -> Frames {
    const VOWELS: [[f32; 3]; 4] =
        [[320.0, 800.0, 2_300.0], [560.0, 950.0, 2_500.0], [760.0, 1_250.0, 2_700.0], [330.0, 2_200.0, 3_000.0]];
    const WIDTHS: [f32; 3] = [90.0, 130.0, 260.0];
    const LEVELS: [f32; 3] = [1.0, 0.55, 0.28];
    let mut f = vec![[0.0f32; 2]; seconds(5.0)];
    let len = f.len() as f32;
    let formant = |x: f32, j: usize| {
        let x = x * 2.999;
        let i = x as usize;
        VOWELS[i][j] + (VOWELS[i + 1][j] - VOWELS[i][j]) * (x - i as f32)
    };
    let mut rng = Rng::new(91);
    for voice in 0..6 {
        let detune = (voice as f32 - 2.5) * 0.045;
        let (drift, phase, pan) = (0.15 + 0.1 * rng.unit(), rng.unit() * TAU, voice as f32 / 5.0);
        for h in 1..=14 {
            let start = rng.unit() * TAU;
            let mut at = 0.0f32;
            for (i, y) in f.iter_mut().enumerate() {
                let t = i as f32 / RATE as f32;
                let sway = 0.10 * (TAU * 4.9 * t + phase).sin() * (t * 0.7).min(1.0) + 0.05 * (TAU * drift * t).sin();
                let hz = pitch_hz(60.0 + detune + sway) * h as f32;
                at = (at + hz / RATE as f32).fract();
                let x = i as f32 / len;
                let level = (0..3).map(|j| LEVELS[j] / (1.0 + ((hz - formant(x, j)) / WIDTHS[j]).powi(2))).sum::<f32>();
                let v = (at * TAU + start).sin() * level / (h as f32).sqrt();
                y[0] += v * (1.0 - pan);
                y[1] += v * pan;
            }
        }
    }
    for side in 0..2 {
        for j in 0..3 {
            let mut band = Svf::default();
            for (i, y) in f.iter_mut().enumerate() {
                let hz = formant(i as f32 / len, j);
                let n = band.tick(rng.unit() * 2.0 - 1.0, &SvfCoef::new(hz, WIDTHS[j] * 1.5 / hz, RATE as f32)).band;
                y[side] += n * LEVELS[j] * 0.05;
            }
        }
    }
    effects(&mut f, 120.0, &[effect(EffectKind::Reverb, &[("size", 0.6), ("decay", 1.8), ("mix", 0.22)])]);
    fade_in(&mut f, 0.05);
    fade_out(&mut f, 0.1);
    f
}

/// A bowed sheet of tin: partials of C3 that swell and fade out of step.
fn bowed() -> Frames {
    const PARTIALS: [(f32, f32); 11] = [
        (1.0, 1.0),
        (2.0, 0.7),
        (2.99, 0.55),
        (4.02, 0.4),
        (5.04, 0.4),
        (6.76, 0.22),
        (8.1, 0.25),
        (9.4, 0.12),
        (11.2, 0.14),
        (13.9, 0.08),
        (17.3, 0.06),
    ];
    let mut f = vec![[0.0f32; 2]; seconds(6.0)];
    let mut rng = Rng::new(17);
    for (ratio, level) in PARTIALS {
        for side in 0..2 {
            let hz = pitch_hz(48.0 + (rng.unit() - 0.5) * 0.08) * ratio;
            let (r1, r2, p1, p2) = (0.2 + rng.unit(), 1.5 + 4.0 * rng.unit(), rng.unit() * TAU, rng.unit() * TAU);
            for (i, y) in f.iter_mut().enumerate() {
                let t = i as f32 / RATE as f32;
                let swell = (0.55 + 0.45 * (TAU * r1 * t + p1).sin()) * (0.85 + 0.15 * (TAU * r2 * t + p2).sin());
                y[side] += (TAU * (hz * t).fract() + p1).sin() * level * swell;
            }
        }
    }
    effects(
        &mut f,
        120.0,
        &[
            effect(EffectKind::Distortion, &[("drive", 3.0), ("tone", 9_000.0)]),
            effect(EffectKind::Reverb, &[("size", 0.4), ("decay", 1.2), ("mix", 0.2)]),
        ],
    );
    fade_in(&mut f, 0.05);
    fade_out(&mut f, 0.1);
    f
}

/// Drops falling on tuned glass and wood, all from one pentatonic scale on C.
fn rain() -> Frames {
    let mut f = vec![[0.0f32; 2]; seconds(6.0)];
    let mut rng = Rng::new(204);
    for _ in 0..70 {
        let at = rng.below(f.len() - seconds(0.3));
        let semis = [0.0, 2.0, 4.0, 7.0, 9.0][rng.below(5)] + 12.0 * rng.below(3) as f32;
        let hz = pitch_hz(60.0 + semis);
        let (level, pan, decay) = (0.2 + 0.8 * rng.unit().powi(2), rng.unit(), 5.0 + 14.0 * rng.unit());
        let hard = rng.unit() * 0.4;
        let n = f.len().min(at + seconds(1.2));
        for (i, y) in f[at..n].iter_mut().enumerate() {
            let t = i as f32 / RATE as f32;
            let body = (TAU * (hz * t).fract()).sin() * (-t * decay).exp();
            let knock = (TAU * (hz * 2.76 * t).fract()).sin() * (-t * decay * 6.0).exp() * hard;
            let v = (body + knock) * level * (t * 2_000.0).min(1.0);
            y[0] += v * (1.0 - pan);
            y[1] += v * pan;
        }
    }
    effects(&mut f, 120.0, &[effect(EffectKind::Reverb, &[("size", 0.7), ("decay", 2.0), ("mix", 0.25)])]);
    fade_out(&mut f, 0.3);
    f
}

fn fade_in(f: &mut Frames, time: f32) {
    let n = seconds(time).min(f.len());
    for (i, x) in f[..n].iter_mut().enumerate() {
        *x = x.map(|v| v * i as f32 / n as f32);
    }
}

fn fade_out(f: &mut Frames, time: f32) {
    let n = seconds(time).min(f.len());
    let from = f.len() - n;
    for (i, x) in f[from..].iter_mut().enumerate() {
        let g = 1.0 - i as f32 / n as f32;
        *x = x.map(|v| v * g);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn samples_are_sane_and_repeatable() {
        let (a, b) = (samples(), samples());
        assert!(a == b);
        for (name, s) in &a {
            let peak = s.frames.iter().flatten().fold(0.0f32, |a, x| a.max(x.abs()));
            assert!((0.88..0.9).contains(&peak), "{name} peak {peak}");
            assert!(s.frames.iter().flatten().all(|x| x.is_finite()), "{name}");
        }
        // Breaks hold exactly two bars, so slices land on sixteenths.
        for (i, bpm) in [(0, 165.0), (1, 90.0), (2, 135.0)] {
            let bars = a[i].1.frames.len() as f64 * bpm / 60.0 / RATE as f64 / 4.0;
            assert!((bars - 2.0).abs() < 1e-4, "{} {bars}", a[i].0);
        }
    }

    #[test]
    fn assets_are_shared_within_a_project() {
        let mut p = Project::empty();
        let a = add_sample(&mut p, "Anvil").unwrap();
        assert_eq!(add_sample(&mut p, "Anvil"), Some(a));
        assert_eq!(p.assets.len(), 1);
        assert!(add_sample(&mut p, "nope").is_none());
        p.validate().unwrap();
    }
}
