//! Measurements shared by the tests and the `levels` example.
#![allow(dead_code)]
use pf_engine::{RenderOptions, Rendered, render};
use pf_model::*;
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};

pub const RATE: u32 = 48_000;

pub fn play(p: &Project, tail: f32) -> Rendered {
    let o = RenderOptions { rate: RATE, tail_seconds: tail, scene_bars: 4, ..Default::default() };
    render(p, &o, |_| true).expect("render is never cancelled")
}

pub fn to_db(x: f64) -> f64 {
    20.0 * x.max(1e-9).log10()
}

pub fn peak_db(f: &[[f32; 2]]) -> f64 {
    to_db(f.iter().flatten().fold(0.0f32, |a, x| a.max(x.abs())) as f64)
}

pub fn rms_db(f: &[[f32; 2]]) -> f64 {
    let e: f64 = f.iter().flatten().map(|x| (*x as f64).powi(2)).sum();
    to_db((e / (2 * f.len().max(1)) as f64).sqrt())
}

/// Direct-form biquad with `a0` = 1.
fn biquad(x: &mut [f64], b: [f64; 3], a: [f64; 2]) {
    let mut s = [0.0; 2];
    for v in x {
        let y = b[0] * *v + s[0];
        s = [b[1] * *v - a[0] * y + s[1], b[2] * *v - a[1] * y];
        *v = y;
    }
}

/// Integrated loudness after ITU-R BS.1770 (48 kHz stereo), in LUFS.
pub fn loudness(f: &[[f32; 2]]) -> f64 {
    let sides = [0, 1].map(|c| {
        let mut x: Vec<f64> = f.iter().map(|v| v[c] as f64).collect();
        biquad(
            &mut x,
            [1.535_124_859_586_97, -2.691_696_189_406_38, 1.198_392_810_852_85],
            [-1.690_659_293_182_41, 0.732_480_774_215_85],
        );
        biquad(&mut x, [1.0, -2.0, 1.0], [-1.990_047_454_833_98, 0.990_072_250_366_21]);
        x
    });
    let (block, hop) = (RATE as usize * 2 / 5, RATE as usize / 10);
    let blocks: Vec<f64> = (0..f.len().saturating_sub(block) / hop + 1)
        .map(|k| {
            let r = k * hop..(k * hop + block).min(f.len());
            sides.iter().map(|s| s[r.clone()].iter().map(|x| x * x).sum::<f64>()).sum::<f64>() / block as f64
        })
        .collect();
    let lufs = |e: f64| -0.691 + 10.0 * e.max(1e-12).log10();
    let mean = |gate: f64| {
        let kept: Vec<f64> = blocks.iter().copied().filter(|e| lufs(*e) > gate).collect();
        kept.iter().sum::<f64>() / kept.len().max(1) as f64
    };
    lufs(mean(lufs(mean(-70.0)) - 10.0))
}

/// Energy in octave bands centred on 31 Hz, 62 Hz ... 16 kHz, in dB.
pub fn bands(f: &[[f32; 2]]) -> [f64; 10] {
    std::array::from_fn(|k| {
        let hz = 31.25 * 2f64.powi(k as i32);
        // Band-pass sections one octave wide. A single one falls only 6 dB per
        // octave, which would let the bass dominate every other reading.
        let w = std::f64::consts::TAU * hz / RATE as f64;
        let alpha = w.sin() / (2.0 * std::f64::consts::SQRT_2);
        let a0 = 1.0 + alpha;
        let mut x: Vec<f64> = f.iter().map(|v| (v[0] + v[1]) as f64 * 0.5).collect();
        for _ in 0..4 {
            biquad(&mut x, [alpha / a0, 0.0, -alpha / a0], [-2.0 * w.cos() / a0, (1.0 - alpha) / a0]);
        }
        10.0 * (x.iter().map(|x| x * x).sum::<f64>() / x.len().max(1) as f64).max(1e-12).log10()
    })
}

/// Map in parallel on at most eight threads, keeping the order.
pub fn parallel<T: Sync, R: Send>(items: &[T], f: impl Fn(&T) -> R + Sync) -> Vec<R> {
    let next = AtomicUsize::new(0);
    let out = Mutex::new((0..items.len()).map(|_| None).collect::<Vec<Option<R>>>());
    std::thread::scope(|s| {
        for _ in 0..8 {
            s.spawn(|| {
                loop {
                    let i = next.fetch_add(1, Ordering::Relaxed);
                    let Some(x) = items.get(i) else { break };
                    let r = f(x);
                    out.lock().unwrap()[i] = Some(r);
                }
            });
        }
    });
    out.into_inner().unwrap().into_iter().flatten().collect()
}

/// The project with only one of its tracks.
pub fn only(p: &Project, t: TrackId) -> Project {
    let mut p = p.clone();
    for id in p.tracks.iter().map(|t| t.id).collect::<Vec<_>>() {
        if id != t {
            p.remove_track(id);
        }
    }
    p
}

/// Four bars of every scene, one after the other.
pub fn medley(p: &Project) -> Project {
    let mut p = p.clone();
    p.song = p
        .scenes
        .iter()
        .enumerate()
        .map(|(i, s)| Section {
            id: SectionId(u64::MAX - i as u64),
            scene: s.id,
            kind: SectionKind::Main,
            bars: 4,
            repeats: 1,
        })
        .collect();
    p
}

/// Meant for the low register, whichever instrument makes it.
pub fn is_bass(p: &pf_content::Preset) -> bool {
    p.kind == InstrumentKind::Bass || p.category == "Bass"
}

/// What a preset is auditioned with: a beat for kits, a phrase in the natural
/// range for everything else. The master is left empty.
pub fn audition(preset: &pf_content::Preset) -> Project {
    let mut p = Project::empty();
    p.master.effects.clear();
    p.tempo = Tempo::from_bpm(120.0);
    let i = preset.install(&mut p);
    let t = p.add_track("t", i).unwrap();
    let pat = p.tracks[0].patterns[0].id;
    p.tracks[0].patterns[0].steps = 32;
    let mut note = |step: u32, len: u32, pitch: u8| {
        p.add_note(t, pat, Note::new(step * STEP, len * STEP, pitch));
    };
    match preset.kind {
        _ if is_bass(preset) => {
            for (s, len, k) in [(0, 3, 33), (4, 2, 33), (6, 2, 45), (8, 6, 36), (16, 8, 31), (24, 1, 43), (26, 4, 40)] {
                note(s, len, k);
            }
        }
        InstrumentKind::Drum => {
            for s in 0..32 {
                if s % 4 == 0 {
                    note(s, 1, 0);
                }
                if s % 8 == 4 {
                    note(s, 1, if s < 16 { 1 } else { 2 });
                }
                note(s, 1, if s % 4 == 2 { 4 } else { 3 });
            }
        }
        InstrumentKind::Sampler => {
            for (s, len, k) in [(0, 8, 60), (8, 4, 60), (12, 4, 63), (16, 14, 60)] {
                note(s, len, k);
            }
        }
        _ => {
            for (s, len, chord) in
                [(0, 6, [57, 60, 64]), (8, 2, [57, 62, 65]), (12, 2, [57, 62, 65]), (16, 12, [55, 60, 64])]
            {
                chord.into_iter().for_each(|k| note(s, len, k));
            }
        }
    }
    p
}

/// Audition loudness. Kits and basses are judged halfway between a flat and a
/// K-weighted level: the first alone makes subs inaudible next to saws, the
/// second alone makes them overload everything.
pub fn audition_level(p: &pf_content::Preset, f: &[[f32; 2]]) -> f64 {
    if p.kind == InstrumentKind::Drum || is_bass(p) { (loudness(f) + rms_db(f)) / 2.0 } else { loudness(f) }
}

/// Everything that sounds, for error messages and loops.
pub fn all_starters() -> Vec<(String, Project)> {
    let mut v: Vec<_> = Genre::ALL.iter().map(|g| (g.name().to_string(), pf_content::starter(*g))).collect();
    v.push(("Demo".into(), pf_content::demo()));
    v
}

/// One attack in the foreground: which part plays it, and when.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Attack {
    pub tick: u32,
    pub part: String,
}

/// Every foreground attack of a scene over its whole loop. Kick, snare and
/// percussion are parts of their own; hats, shakers and cymbals keep time and
/// are left out, as are ghost notes and chords' inner notes. Chopped breaks
/// count as the kicks and snares that the slices contain.
pub fn attacks(p: &Project, s: &Scene) -> Vec<Attack> {
    use pf_model::{STEP, sampler};
    let end = p.scene_bars(s.id) * p.sig.bar_ticks();
    let mut out = std::collections::BTreeSet::new();
    for (t, x) in s.slots.iter().filter_map(|(t, x)| p.track(*t).and_then(|t| Some((t, t.pattern(*x)?)))) {
        let rows = t.instrument.sample.and_then(|a| p.assets.iter().find(|x| x.id == a));
        let rows = rows.and_then(|a| pf_content::break_rhythm(&a.name));
        for k in 0..end.div_ceil(x.len_ticks()) {
            for n in x.notes.iter().filter(|n| n.start < x.len_ticks()) {
                let at = k * x.len_ticks() + n.start;
                let mut push = |tick: u32, part: &str| {
                    if tick < end {
                        out.insert(Attack { tick, part: part.into() });
                    }
                };
                if let Some(rows) = &rows {
                    let first = (n.lock(Target::Inst(sampler::OFFSET as u16)).unwrap_or(0.0) * 32.0).round() as usize;
                    for r in 0..n.ratchet.max(1) as u32 {
                        let gap = n.len / n.ratchet.max(1) as u32;
                        for i in 0..gap.div_ceil(STEP) as usize {
                            for (row, part) in ["kick", "snare"].into_iter().enumerate() {
                                if rows.at(row, first + i) >= 6 {
                                    push(at + r * gap + i as u32 * STEP, part);
                                }
                            }
                        }
                    }
                } else if t.instrument.is_drum() {
                    let part = match n.pitch {
                        0 => "kick",
                        1 | 2 => "snare",
                        5 | 6 | 7 | 9 | 11 => "percussion",
                        _ => continue,
                    };
                    if n.vel >= 60 {
                        push(at, part);
                    }
                } else {
                    push(at, &t.name);
                }
            }
        }
    }
    out.into_iter().collect()
}

/// How full the foreground of a scene is.
#[derive(Debug)]
pub struct Crowding {
    /// Parts with at least three attacks per bar.
    pub busy: Vec<String>,
    /// Foreground attacks per bar.
    pub attacks: f64,
    /// Off-beat sixteenths per bar on which just one part attacks: everyone
    /// going their own way, instead of together.
    pub scattered: f64,
    /// Attacks per bar that miss the eighth-note grid.
    pub off_eighth: f64,
    /// Share of bars that open with a kick or a bass note.
    pub anchored: f64,
    /// Busy parts that keep changing their step, so the ear must follow each
    /// one. An even pulse, however fast, is not among them.
    pub irregular: Vec<String>,
    /// Share of the bars with a snare that have it on beats two and four, or
    /// on beat three for half-time.
    pub backbeat: f64,
}

pub fn crowding(p: &Project, s: &Scene) -> Crowding {
    use std::collections::{BTreeMap, BTreeSet};
    let bar = p.sig.bar_ticks();
    let bars = p.scene_bars(s.id) as f64;
    let all = attacks(p, s);
    let mut parts = BTreeMap::<&str, usize>::new();
    let mut slots = BTreeMap::<u32, BTreeSet<&str>>::new();
    for a in &all {
        *parts.entry(&a.part).or_default() += 1;
        slots.entry(a.tick).or_default().insert(&a.part);
    }
    let bass = |n: &str| p.tracks.iter().any(|t| t.name == n && t.instrument.kind == InstrumentKind::Bass);
    let opened = (0..bars as u32)
        .filter(|b| slots.get(&(b * bar)).is_some_and(|x| x.iter().any(|n| *n == "kick" || bass(n))))
        .count();
    let even = |part: &str| {
        let at: Vec<u32> = all.iter().filter(|a| a.part == part).map(|a| a.tick).collect();
        let mut gaps = BTreeMap::<u32, usize>::new();
        at.windows(2).for_each(|w| *gaps.entry(w[1] - w[0]).or_default() += 1);
        gaps.values().max().is_some_and(|n| *n as f64 >= 0.6 * (at.len() - 1) as f64)
    };
    let snare = |t: u32| slots.get(&t).is_some_and(|x| x.contains("snare"));
    let snared: Vec<u32> =
        (0..bars as u32).map(|b| b * bar).filter(|b| (0..bar / STEP).any(|i| snare(b + i * STEP))).collect();
    let kept = snared.iter().filter(|b| (snare(*b + PPQ) && snare(*b + 3 * PPQ)) || snare(*b + 2 * PPQ)).count();
    Crowding {
        irregular: parts.iter().filter(|x| *x.1 as f64 >= 3.0 * bars && !even(x.0)).map(|x| x.0.to_string()).collect(),
        backbeat: if snared.is_empty() { 1.0 } else { kept as f64 / snared.len() as f64 },
        busy: parts.iter().filter(|x| *x.1 as f64 >= 3.0 * bars).map(|x| x.0.to_string()).collect(),
        attacks: all.len() as f64 / bars,
        scattered: slots.iter().filter(|(t, x)| *t % PPQ != 0 && x.len() == 1).count() as f64 / bars,
        off_eighth: all.iter().filter(|a| a.tick % (PPQ / 2) != 0).count() as f64 / bars,
        anchored: opened as f64 / bars,
    }
}
