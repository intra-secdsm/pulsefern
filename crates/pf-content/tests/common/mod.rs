//! Measurements shared by the tests and the `levels` example.
#![allow(dead_code)]
use pf_engine::{RenderOptions, Rendered, render};
use pf_model::*;
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};

pub const RATE: u32 = 48_000;

pub fn play(p: &Project, tail: f32) -> Rendered {
    let o = RenderOptions { rate: RATE, tail_seconds: tail, scene_bars: 4 };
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
        InstrumentKind::Bass => {
            for (s, len, k) in [(0, 3, 33), (4, 2, 33), (6, 2, 45), (8, 6, 36), (16, 8, 31), (24, 1, 43), (26, 4, 40)] {
                note(s, len, k);
            }
        }
        InstrumentKind::Poly => {
            for (s, len, chord) in
                [(0, 6, [57, 60, 64]), (8, 2, [57, 62, 65]), (12, 2, [57, 62, 65]), (16, 12, [55, 60, 64])]
            {
                chord.into_iter().for_each(|k| note(s, len, k));
            }
        }
        InstrumentKind::Sampler => {
            for (s, len, k) in [(0, 8, 60), (8, 4, 60), (12, 4, 63), (16, 14, 60)] {
                note(s, len, k);
            }
        }
    }
    p
}

/// Audition loudness. Kits and basses are judged halfway between a flat and a
/// K-weighted level: the first alone makes subs inaudible next to saws, the
/// second alone makes them overload everything.
pub fn audition_level(kind: InstrumentKind, f: &[[f32; 2]]) -> f64 {
    match kind {
        InstrumentKind::Drum | InstrumentKind::Bass => (loudness(f) + rms_db(f)) / 2.0,
        _ => loudness(f),
    }
}

/// Everything that sounds, for error messages and loops.
pub fn all_starters() -> Vec<(String, Project)> {
    let mut v: Vec<_> = Genre::ALL.iter().map(|g| (g.name().to_string(), pf_content::starter(*g))).collect();
    v.push(("Demo".into(), pf_content::demo()));
    v
}
