//! The benchmark projects, defined in code and committed as manifests.
use pf_model::*;
use pf_project::{ProjectError, make_asset, save_folder, sha256_hex};
use serde_json::{Value, json};
use std::fs;
use std::path::{Path, PathBuf};

/// Raise whenever any fixture changes, so results are never compared across versions.
pub const VERSION: u32 = 2;
pub const INDEX: &str = "index.json";

type Fixture = (&'static str, &'static str, fn() -> Project);

pub const ALL: [Fixture; 4] = [
    (
        "reference",
        "Eight bars at 120 BPM: kick, clap, hat, bass, pad, sampled block and pluck; no master processing",
        reference,
    ),
    ("timing", "An impulse on every sixteenth for four bars at 120 BPM, for checking event times", timing),
    ("full-load", "Eight busy tracks with inserts, two sends and a master limiter, for real-time load", full_load),
    ("digital", "Dense FM, wavetable and granular chords with modulation and a sidechain, for real-time load", digital),
];

fn base(name: &str, about: &str) -> Project {
    let mut p = Project::empty();
    p.name = format!("Fixture: {name}");
    p.notes = format!("{about} (fixture version {VERSION})");
    p.tempo = Tempo::from_bpm(120.0);
    p.seed = 42;
    p
}

fn play_bars(p: &mut Project, bars: u32) {
    let id = SectionId(p.fresh());
    p.song = vec![Section { id, scene: p.scenes[0].id, kind: SectionKind::Main, bars, repeats: 1 }];
}

/// Add a track playing `(step, length in steps, pitch)` notes at velocity 100.
fn track(p: &mut Project, name: &str, i: Instrument, notes: &[(u32, u32, u8)]) -> usize {
    let at = p.tracks.len();
    let id = p.add_track(name, i).expect("fixtures stay below the track limit");
    let pattern = p.tracks[at].patterns[0].id;
    for &(step, len, pitch) in notes {
        p.add_note(id, pattern, Note::new(step * STEP, len * STEP, pitch));
    }
    at
}

fn drums(preset: &str, lanes: Vec<DrumLane>) -> Instrument {
    Instrument { preset: preset.into(), lanes, ..Instrument::new(InstrumentKind::Drum) }
}

fn patch(kind: InstrumentKind, preset: &str, set: &[(usize, f32)]) -> Instrument {
    let mut i = Instrument::new(kind);
    i.preset = preset.into();
    for &(id, v) in set {
        i.set_param(id as u16, v);
    }
    i
}

fn sampler(p: &mut Project, name: &str, frames: Vec<[f32; 2]>, set: &[(usize, f32)]) -> Instrument {
    let id = AssetId(p.fresh());
    let data = SampleData { rate: 48_000, frames };
    p.assets.push(Asset { id, ..make_asset(name, "Synthesised by render_cli make-fixtures", data) });
    Instrument { sample: Some(id), ..patch(InstrumentKind::Sampler, name, set) }
}

fn mix(p: &mut Project, track: usize, set: &[(usize, f32)]) {
    for &(id, v) in set {
        p.tracks[track].set_base(Target::Strip(id as u8), v);
    }
}

fn insert(p: &mut Project, track: usize, kind: EffectKind, set: &[(&str, f32)]) {
    let e = Effect::new(SlotId(p.fresh()), kind);
    p.tracks[track].effects.push(set.iter().fold(e, |e, (k, v)| e.with(k, *v)));
}

// The samples use nothing but addition and multiplication. Sine and exponential
// functions differ between platforms in the last bit, which would change hashes.

/// A struck wooden block: noise burst into two decaying resonances.
fn block() -> Vec<[f32; 2]> {
    // Two poles at radius r: coefficients 2 r cos(w) and r squared, at 48 kHz.
    let modes = [(1.986_059, 0.997_002, 0.09), (1.955_617, 0.994_009, 0.05)];
    let mut state = [[0.0f64; 2]; 2];
    let mut rng = Rng::new(1);
    let len = 9_600;
    (0..len)
        .map(|i| {
            let x = if i < 48 { rng.unit() as f64 * 2.0 - 1.0 } else { 0.0 };
            let mut out = [0.0; 2];
            for (k, (a, b, gain)) in modes.into_iter().enumerate() {
                let y = a * state[k][0] - b * state[k][1] + x * gain;
                state[k] = [y, state[k][0]];
                out[0] += y * [1.0, 0.7][k];
                out[1] += y * [0.8, 1.0][k];
            }
            let fade = ((len - i) as f64 / 960.0).min(1.0);
            out.map(|y| (y * fade) as f32)
        })
        .collect()
}

/// Exactly twenty cycles of a 200 Hz wave with a soft edge, for looping.
fn drone() -> Vec<[f32; 2]> {
    let tri = |i: usize| {
        let x = (i % 240) as f32 / 240.0;
        if x < 0.5 { 4.0 * x - 1.0 } else { 3.0 - 4.0 * x }
    };
    let shape = |x: f32| x * (1.5 - 0.5 * x * x);
    (0..4_800).map(|i| [0.5 * shape(tri(i)), 0.35 * shape(tri(i)) + 0.15 * tri(3 * i)]).collect()
}

fn reference() -> Project {
    use pf_model::{drum as d, strip as m, synth as s};
    let mut p = base("reference", ALL[0].1);
    let t = track(
        &mut p,
        "Kick",
        drums("Reference kick", vec![DrumLane::new("Kick", DrumModel::Kick, &[(d::DECAY, 0.35), (d::SWEEP, 0.5)])]),
        &[0, 4, 8, 12].map(|s| (s, 1, 0)),
    );
    mix(&mut p, t, &[(m::VOLUME, -8.0)]);
    let clap = DrumLane::new("Clap", DrumModel::Clap, &[(d::DECAY, 0.2)]);
    let t = track(&mut p, "Clap", drums("Reference clap", vec![clap]), &[4, 12].map(|s| (s, 1, 0)));
    mix(&mut p, t, &[(m::VOLUME, -12.0), (m::SEND_A, 0.2)]);
    let hat = DrumLane::new("Closed hat", DrumModel::ClosedHat, &[(d::DECAY, 0.05)]);
    let odd: Vec<_> = (1..16).step_by(2).map(|s| (s, 1, 0)).collect();
    let t = track(&mut p, "Closed hat", drums("Reference hat", vec![hat]), &odd);
    mix(&mut p, t, &[(m::VOLUME, -18.0), (m::PAN, 0.2)]);
    let bass = patch(
        InstrumentKind::Bass,
        "Reference bass",
        &[(s::CUTOFF, 500.0), (s::RESONANCE, 0.3), (s::FILTER_ENV, 0.5), (s::A_RELEASE, 0.08), (s::SUB, 0.3)],
    );
    let t = track(&mut p, "Bass", bass, &[(0, 1, 36), (5, 1, 43), (8, 1, 48), (13, 1, 43)]);
    mix(&mut p, t, &[(m::VOLUME, -9.0)]);
    let pad = patch(
        InstrumentKind::Poly,
        "Reference pad",
        &[(s::CUTOFF, 1_400.0), (s::A_ATTACK, 0.12), (s::A_SUSTAIN, 0.8), (s::A_RELEASE, 0.6), (s::WIDTH, 0.6)],
    );
    let t = track(&mut p, "Pad", pad, &[60, 63, 67].map(|k| (0, 16, k)));
    insert(&mut p, t, EffectKind::Chorus, &[("mix", 0.35)]);
    mix(&mut p, t, &[(m::VOLUME, -15.0), (m::SEND_A, 0.3)]);
    let i = sampler(&mut p, "Wooden block", block(), &[]);
    let t = track(&mut p, "Block", i, &[(3, 1, 60), (6, 1, 60), (11, 1, 67), (14, 1, 60)]);
    mix(&mut p, t, &[(m::VOLUME, -12.0), (m::PAN, -0.3)]);
    let pluck = patch(
        InstrumentKind::Poly,
        "Reference pluck",
        &[(s::OSC1_WAVE, 1.0), (s::CUTOFF, 1_800.0), (s::A_DECAY, 0.18), (s::A_SUSTAIN, 0.0), (s::F_DECAY, 0.12)],
    );
    let tune = [(0, 72), (3, 75), (6, 79), (8, 77), (10, 75), (14, 70)].map(|(s, k)| (s, 1, k));
    let t = track(&mut p, "Pluck", pluck, &tune);
    mix(&mut p, t, &[(m::VOLUME, -14.0), (m::PAN, 0.25), (m::SEND_B, 0.3)]);
    p.master.effects.clear();
    play_bars(&mut p, 8);
    p
}

fn timing() -> Project {
    let mut p = base("timing", ALL[1].1);
    let click = (0..32).map(|i| [1.0 - i as f32 / 32.0; 2]).collect();
    let i = sampler(&mut p, "Impulse", click, &[(sampler::VELOCITY, 0.0)]);
    let every: Vec<_> = (0..16).map(|s| (s, 1, 60)).collect();
    track(&mut p, "Impulse", i, &every);
    p.master.effects.clear();
    play_bars(&mut p, 4);
    p
}

fn full_load() -> Project {
    use pf_model::{sampler as sm, strip as m, synth as s};
    let mut p = base("full-load", ALL[2].1);
    let mut kit = vec![];
    for step in 0..16u32 {
        let mut hit = |on: bool, lane: u8| kit.extend(on.then_some((step, 1, lane)));
        hit(step % 4 == 0, 0);
        hit(step % 8 == 4, 1);
        hit(step == 12, 2);
        hit(true, 3);
        hit(step % 4 == 2, 4);
        hit(step == 0, 8);
    }
    let t = track(&mut p, "Kit", Instrument::new(InstrumentKind::Drum), &kit);
    insert(&mut p, t, EffectKind::Compressor, &[("threshold", -20.0), ("makeup", 3.0)]);
    insert(&mut p, t, EffectKind::Eq, &[("low", 2.0), ("high", 1.5)]);
    mix(&mut p, t, &[(m::VOLUME, -8.0), (m::SEND_A, 0.1)]);

    let acid = patch(InstrumentKind::Bass, "Load bass", &[(s::RESONANCE, 0.6), (s::FILTER_DRIVE, 0.4)]);
    let line: Vec<_> = (0..16).map(|i| (i, 1, [36, 36, 48, 43, 39][i as usize % 5])).collect();
    let t = track(&mut p, "Bass", acid, &line);
    for (i, n) in p.tracks[t].patterns[0].notes.iter_mut().enumerate() {
        n.glide = i % 4 == 3;
        n.set_lock(Target::Inst(s::CUTOFF as u16), Some(300.0 + 120.0 * i as f32));
    }
    insert(&mut p, t, EffectKind::Distortion, &[("drive", 10.0)]);
    insert(&mut p, t, EffectKind::Compressor, &[]);
    mix(&mut p, t, &[(m::VOLUME, -12.0)]);

    // Four held notes each, so eight synth voices sound at any time.
    let warm = patch(
        InstrumentKind::Poly,
        "Load pad",
        &[(s::UNISON, 3.0), (s::A_ATTACK, 0.05), (s::A_SUSTAIN, 0.9), (s::A_RELEASE, 0.4), (s::LFO_DEPTH, 0.2)],
    );
    let t = track(&mut p, "Pad", warm, &[60, 63, 67, 70].map(|k| (0, 16, k)));
    p.tracks[t].patterns[0].automation = vec![AutoLane {
        target: Target::Inst(s::CUTOFF as u16),
        points: vec![AutoPoint { tick: 0, value: 600.0 }, AutoPoint { tick: 16 * STEP - 1, value: 4_000.0 }],
    }];
    insert(&mut p, t, EffectKind::Chorus, &[]);
    insert(&mut p, t, EffectKind::Eq, &[("low", -3.0)]);
    mix(&mut p, t, &[(m::VOLUME, -16.0), (m::SEND_A, 0.4), (m::SEND_B, 0.1)]);

    let keys = patch(InstrumentKind::Poly, "Load keys", &[(s::OSC1_WAVE, 1.0), (s::PWM, 0.4), (s::A_SUSTAIN, 0.8)]);
    let chords: Vec<_> =
        (0..4).flat_map(|b| [48, 55, 63, 72].map(|k| (b * 4, 4, k + [0, 0, 3, 2][b as usize]))).collect();
    let t = track(&mut p, "Keys", keys, &chords);
    insert(&mut p, t, EffectKind::Filter, &[("lfo_depth", 0.3)]);
    insert(&mut p, t, EffectKind::Delay, &[]);
    mix(&mut p, t, &[(m::VOLUME, -18.0), (m::SEND_A, 0.2), (m::EQ_LOW, -4.0)]);

    let i = sampler(&mut p, "Wooden block", block(), &[]);
    let hits: Vec<_> = (0..16).filter(|s| s % 3 != 1).map(|s| (s, 1, 55 + (s * 5 % 12) as u8)).collect();
    let t = track(&mut p, "Block", i, &hits);
    insert(&mut p, t, EffectKind::Filter, &[("cutoff", 6_000.0)]);
    mix(&mut p, t, &[(m::VOLUME, -14.0), (m::PAN, -0.4), (m::SEND_B, 0.3)]);

    let looped = [(sm::MODE, 1.0), (sm::LOOP, 1.0), (sm::CUTOFF, 3_000.0), (sm::ATTACK, 0.05), (sm::RELEASE, 0.2)];
    let i = sampler(&mut p, "Drone", drone(), &looped);
    let t = track(&mut p, "Drone", i, &[(0, 16, 53), (0, 16, 60), (8, 8, 65)]);
    insert(&mut p, t, EffectKind::Chorus, &[]);
    mix(&mut p, t, &[(m::VOLUME, -20.0), (m::SEND_A, 0.3)]);

    let lead = patch(InstrumentKind::Poly, "Load arp", &[(s::A_SUSTAIN, 0.3), (s::A_RELEASE, 0.25)]);
    let t = track(&mut p, "Arp", lead, &[72, 75, 79].map(|k| (0, 16, k)));
    p.tracks[t].arp = Arp { on: true, mode: ArpMode::UpDown, octaves: 2, ..Arp::default() };
    insert(&mut p, t, EffectKind::Delay, &[("mix", 0.25)]);
    mix(&mut p, t, &[(m::VOLUME, -20.0), (m::PAN, 0.3), (m::SEND_B, 0.3)]);

    let perc: Vec<_> = (0..16).flat_map(|s| [(s, 1, 10), (s, 1, if s % 3 == 0 { 9 } else { 5 })]).collect();
    let t = track(&mut p, "Percussion", Instrument::new(InstrumentKind::Drum), &perc);
    insert(&mut p, t, EffectKind::Distortion, &[("drive", 6.0), ("mix", 0.5)]);
    mix(&mut p, t, &[(m::VOLUME, -20.0), (m::SEND_A, 0.2)]);
    play_bars(&mut p, 8);
    p
}

/// Every voice of the three newer synths at work, with six routes each.
fn digital() -> Project {
    use pf_model::{fm as f, granular as g, modulation::source as from, strip as m, voice as v, wavetable as w};
    let mut p = base("digital", ALL[3].1);
    let beat = [0, 4, 8, 12].map(|s| (s, 1, 0));
    let kick = track(&mut p, "Kick", Instrument::new(InstrumentKind::Drum), &beat);
    mix(&mut p, kick, &[(m::VOLUME, -8.0)]);
    let key = p.tracks[kick].id;
    let op = |n: usize, k: usize| f::OPS + (n - 1) * f::STRIDE + k;
    let routed = |mut i: Instrument, targets: [usize; 6]| {
        let sources = [from::LFO, from::ENV, from::VELOCITY, from::RANDOM, from::KEY, from::MACRO1];
        for (s, (a, b)) in sources.into_iter().zip(targets).enumerate() {
            i.route(s, a, b, 0.1, s % 2 == 0);
        }
        i
    };
    let slow = [(v::A_RELEASE, 1.0), (v::CUTOFF, 6_000.0), (v::RESONANCE, 0.3)];
    // Twelve notes under each other for twelve voices, eight for the grains.
    let chord = |n: u32| -> Vec<_> { (0..n).map(|k| (0, 16, 40 + 3 * k as u8)).collect() };

    let mut set = vec![(op(2, f::LEVEL), 0.5), (op(3, f::LEVEL), 0.4), (op(4, f::LEVEL), 0.4), (f::FEEDBACK, 0.5)];
    set.extend(slow);
    let i = patch(InstrumentKind::Fm, "Load operators", &set);
    let i = routed(i, [f::INDEX, op(2, f::LEVEL), op(3, f::LEVEL), v::TUNE, v::CUTOFF, f::FEEDBACK]);
    let t = track(&mut p, "FM", i, &chord(12));
    insert(&mut p, t, EffectKind::Phaser, &[]);
    insert(&mut p, t, EffectKind::Width, &[]);
    mix(&mut p, t, &[(m::VOLUME, -16.0), (m::SEND_A, 0.3)]);

    let mut set = vec![(w::UNISON, 5.0), (w::MIX, 0.5), (w::SUB, 0.3), (w::NOISE, 0.1)];
    set.extend(slow);
    let i = patch(InstrumentKind::Wavetable, "Load tables", &set);
    let i = routed(i, [w::POS_A, w::POS_B, v::CUTOFF, v::TUNE, w::MIX, w::SPREAD]);
    let t = track(&mut p, "Wavetable", i, &chord(12));
    insert(&mut p, t, EffectKind::Flanger, &[]);
    insert(&mut p, t, EffectKind::Sidechain, &[]);
    p.tracks[t].effects[1].key = Some(key);
    mix(&mut p, t, &[(m::VOLUME, -16.0), (m::SEND_A, 0.3)]);

    let mut set = vec![(g::DENSITY, 200.0), (g::SIZE, 0.2), (g::JITTER, 1.0), (g::PITCH_SPREAD, 7.0)];
    set.extend(slow);
    let i = sampler(&mut p, "Grain source", drone(), &[]);
    let i = Instrument { sample: i.sample, ..patch(InstrumentKind::Granular, "Load grains", &set) };
    let i = routed(i, [g::POSITION, g::SIZE, v::CUTOFF, v::TUNE, g::PAN_SPREAD, g::JITTER]);
    let t = track(&mut p, "Granular", i, &chord(8));
    insert(&mut p, t, EffectKind::Crusher, &[]);
    insert(&mut p, t, EffectKind::Sidechain, &[]);
    p.tracks[t].effects[1].key = Some(key);
    mix(&mut p, t, &[(m::VOLUME, -16.0), (m::SEND_B, 0.2)]);
    play_bars(&mut p, 8);
    p
}

/// Write every fixture and an index of versions and checksums into `dir`.
pub fn write_all(dir: &Path) -> Result<(), ProjectError> {
    let io = |action, path: &Path| {
        let path = path.to_owned();
        move |source| ProjectError::Io { action, path, source }
    };
    fs::create_dir_all(dir).map_err(io("create", dir))?;
    let mut list = serde_json::Map::new();
    for (name, about, make) in ALL {
        let path = dir.join(format!("{name}.json"));
        save_folder(&make(), &path)?;
        let sha256 = sha256_hex(&fs::read(&path).map_err(io("read", &path))?);
        list.insert(name.into(), json!({ "description": about, "file": format!("{name}.json"), "sha256": sha256 }));
    }
    let index = json!({ "fixture_version": VERSION, "fixtures": list });
    let path = dir.join(INDEX);
    fs::write(&path, format!("{index:#}\n")).map_err(io("write", &path))
}

/// The repository's fixture folder, looked for from the current folder upwards.
pub fn folder() -> Option<PathBuf> {
    let here = std::env::current_dir().ok()?;
    here.ancestors().map(|d| d.join("fixtures")).find(|d| d.join(INDEX).is_file())
}

/// A fixture together with what identifies it in a report.
pub struct Chosen {
    pub project: Project,
    pub identity: Value,
}

/// Open a fixture by name, or any project by path.
pub fn open(which: &str) -> Result<Chosen, String> {
    let path = if ALL.iter().any(|f| f.0 == which) {
        let dir = folder().ok_or("the fixtures folder was not found; run this inside the repository or give a path")?;
        dir.join(format!("{which}.json"))
    } else {
        PathBuf::from(which)
    };
    let l = pf_project::load(&path).map_err(|e| e.to_string())?;
    if let Some(w) = l.warnings.first() {
        return Err(format!("{which}: {w}"));
    }
    let bytes = fs::read(&path).map_err(|e| format!("{}: {e}", path.display()))?;
    let sha256 = sha256_hex(&bytes);
    // A version only describes the file it was issued for.
    let index = fs::read(path.with_file_name(INDEX)).ok().and_then(|b| serde_json::from_slice::<Value>(&b).ok());
    let file = path.file_name().unwrap_or_default().to_string_lossy();
    let version = index.and_then(|i| {
        let listed = i["fixtures"].as_object()?.values().any(|f| f["file"] == *file && f["sha256"] == *sha256);
        listed.then(|| i["fixture_version"].clone())
    });
    Ok(Chosen {
        identity: json!({ "name": l.project.name, "file": file, "version": version, "sha256": sha256 }),
        project: l.project,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn committed_fixtures_can_be_regenerated_exactly() {
        let committed = folder().expect("fixtures are part of the repository");
        let fresh = std::env::temp_dir().join(format!("pulsefern-fixtures-{}", std::process::id()));
        let _ = fs::remove_dir_all(&fresh);
        write_all(&fresh).unwrap();
        for sub in ["", "assets"] {
            let names = |d: &Path| {
                let files = fs::read_dir(d.join(sub)).unwrap().map(|e| e.unwrap());
                let mut v: Vec<_> = files.map(|e| e.file_name()).filter(|n| n != ".gitattributes").collect();
                v.sort();
                v
            };
            assert_eq!(names(&committed), names(&fresh));
            for n in names(&fresh).iter().filter(|n| *n != "assets") {
                let (a, b) = (fs::read(committed.join(sub).join(n)), fs::read(fresh.join(sub).join(n)));
                assert!(a.unwrap() == b.unwrap(), "{n:?} differs; run `render_cli make-fixtures`");
            }
        }
        fs::remove_dir_all(&fresh).unwrap();
    }

    #[test]
    fn reference_matches_the_specification() {
        let p = open("reference").unwrap().project;
        assert_eq!((p.tempo, p.sig, p.seed), (Tempo(120_000), TimeSig { num: 4, den: 4 }, 42));
        assert_eq!((p.swing.permille, p.song_bars(), p.master.effects.len()), (500, 8, 0));
        let steps = |name: &str| {
            let t = p.tracks.iter().find(|t| t.name == name).unwrap();
            let q = &t.patterns[0];
            assert!(q.notes.iter().all(|n| n.vel == 100 && n.start % STEP == 0 && n.prob == 100 && n.micro == 0));
            q.notes.iter().map(|n| (n.start / STEP, n.len / STEP, n.pitch)).collect::<Vec<_>>()
        };
        assert_eq!(steps("Kick"), [(0, 1, 0), (4, 1, 0), (8, 1, 0), (12, 1, 0)]);
        assert_eq!(steps("Clap"), [(4, 1, 0), (12, 1, 0)]);
        assert_eq!(steps("Closed hat"), [1, 3, 5, 7, 9, 11, 13, 15].map(|s| (s, 1, 0)));
        assert_eq!(steps("Bass"), [(0, 1, 36), (5, 1, 43), (8, 1, 48), (13, 1, 43)]);
        assert_eq!(steps("Pad"), [(0, 16, 60), (0, 16, 63), (0, 16, 67)]);
        assert!(!steps("Block").is_empty() && !steps("Pluck").is_empty());
    }

    #[test]
    fn full_load_covers_the_reference_workload() {
        let p = open("full-load").unwrap().project;
        let count = |k| p.tracks.iter().filter(|t| t.instrument.kind == k).count();
        assert!(p.tracks.len() >= 8 && p.tracks.iter().all(|t| !t.effects.is_empty()));
        assert!(count(InstrumentKind::Drum) >= 1 && count(InstrumentKind::Bass) == 1);
        assert!(count(InstrumentKind::Poly) >= 3 && count(InstrumentKind::Sampler) == 2);
        assert!([strip::SEND_A, strip::SEND_B].iter().all(|s| p.tracks.iter().any(|t| t.strip[*s] > 0.0)));
        assert_eq!(p.master.effects[0].kind, EffectKind::Limiter);
    }
}
