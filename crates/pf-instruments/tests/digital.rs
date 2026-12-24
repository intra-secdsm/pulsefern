//! The FM, wavetable and granular synths and the modulation matrix (T16).
use pf_dsp::*;
use pf_instruments::*;
use pf_model::InstrumentKind::*;
use pf_model::modulation::source;
use pf_model::*;
use std::f64::consts::TAU;
use std::sync::Arc;

const SR: f32 = 48_000.0;
const NEW: [InstrumentKind; 3] = [Fm, Wavetable, Granular];

fn trig(id: u32, pitch: u8) -> Trigger<'static> {
    Trigger { id, pitch, vel: 100, accent: false, glide: false, slide: 0, len_samples: 6_000.0, locks: &[] }
}

/// One second of a 440 Hz sine with a quiet, slightly different right side.
fn tone() -> Arc<SampleData> {
    let at = |i: usize| (std::f32::consts::TAU * 440.0 * i as f32 / SR).sin() * 0.5;
    Arc::new(SampleData { rate: 48_000, frames: (0..48_000).map(|i| [at(i), at(i) * 0.8]).collect() })
}

fn voice_of(i: &Instrument) -> Voice {
    let mut i = i.clone();
    i.sample = Some(AssetId(1));
    let s = tone();
    Voice::new(&i, &|_| Some(s.clone()), SR)
}
fn patch(kind: InstrumentKind, set: &[(usize, f32)]) -> Instrument {
    let mut i = Instrument::new(kind);
    set.iter().for_each(|(k, v)| i.set_param(*k as u16, *v));
    i
}

fn run(v: &mut Voice, frames: usize) -> Vec<[f32; 2]> {
    let c = Ctx::new(48_000, 120.0);
    let mut out = vec![];
    while out.len() < frames {
        let (mut l, mut r) = ([0.0; QUANTUM], [0.0; QUANTUM]);
        v.begin();
        v.render(&mut l, &mut r, 0, QUANTUM, &c);
        out.extend(l.into_iter().zip(r).map(|(a, b)| [a, b]));
    }
    assert!(out.iter().flatten().all(|x| x.is_finite() && x.abs() < 30.0));
    out
}
fn left(x: &[[f32; 2]]) -> Vec<f32> {
    x.iter().map(|f| f[0]).collect()
}
fn rms(x: &[[f32; 2]]) -> f32 {
    (x.iter().flatten().map(|v| v * v).sum::<f32>() / (2 * x.len()) as f32).sqrt()
}
/// Play one note of a patch and return what follows its first `skip` frames.
fn note(i: &Instrument, pitch: u8, skip: usize, frames: usize) -> Vec<[f32; 2]> {
    let mut v = voice_of(i);
    v.note_on(&trig(1, pitch));
    run(&mut v, skip);
    run(&mut v, frames)
}

/// Amplitude of one frequency under a Blackman-Harris window, whose leakage is
/// below -90 dB five bins away.
fn level_at(x: &[f32], hz: f64) -> f64 {
    let n = x.len() as f64;
    let (mut re, mut im, mut sum) = (0.0, 0.0, 0.0);
    for (i, v) in x.iter().enumerate() {
        let p = TAU * i as f64 / n;
        let w = 0.35875 - 0.48829 * p.cos() + 0.14128 * (2.0 * p).cos() - 0.01168 * (3.0 * p).cos();
        let (s, c) = (TAU * hz * i as f64 / SR as f64).sin_cos();
        re += *v as f64 * w * c;
        im += *v as f64 * w * s;
        sum += w;
    }
    2.0 * (re * re + im * im).sqrt() / sum
}

/// Strongest component between the harmonics of `hz` over the strongest harmonic, in dB.
fn worst_alias(x: &[f32], hz: f64) -> f64 {
    let bin = SR as f64 / x.len() as f64;
    let harmonics = (1..).map(|k| k as f64 * hz).take_while(|f| *f < 20_000.0);
    let top = harmonics.map(|f| level_at(x, f)).fold(0.0, f64::max);
    let far = |f: f64| (f - (f / hz).round() * hz).abs() > 6.0 * bin;
    let between = (1..).map(|k| k as f64 * bin * 2.0).take_while(|f| *f < 18_000.0).filter(|f| *f > 40.0 && far(*f));
    20.0 * (between.map(|f| level_at(x, f)).fold(0.0, f64::max) / top).log10()
}

/// Mean deviation from `hz` in cents, weighted by power, within a semitone.
fn detune(y: &[f32], hz: f64) -> f64 {
    let (mut sum, mut total) = (0.0, 0.0);
    for part in y.as_chunks::<24_000>().0 {
        for c in (-100..=100).step_by(4).map(f64::from) {
            let p = level_at(part, hz * 2f64.powf(c / 1_200.0)).powi(2);
            sum += p * c;
            total += p;
        }
    }
    sum / total
}

#[test]
fn new_synths_play_in_tune() {
    use granular::*;
    let steady = vec![(PITCH_SPREAD, 0.0), (SIZE, 0.5), (DENSITY, 10.0)];
    for (kind, set, parts) in [(Fm, vec![], 1), (Wavetable, vec![(wavetable::POS_A, 0.5)], 1), (Granular, steady, 6)] {
        for pitch in [45u8, 69, 81] {
            let y = left(&note(&patch(kind, &set), pitch, 4_800, 24_000 * parts));
            // The recording is a 440 Hz tone and its root is C4.
            let root = if kind == Granular { 440.0 / pitch_hz(60.0) as f64 } else { 1.0 };
            let off = detune(&y, pitch_hz(pitch as f32) as f64 * root);
            // Grains start at random phases, which blurs the pitch a little.
            assert!(off.abs() <= if kind == Granular { 8.0 } else { 1.0 }, "{kind:?} {pitch}: {off:.1} cents off");
        }
    }
}

#[test]
fn new_synths_release_and_bound_their_voices() {
    for kind in NEW {
        for mono in [false, true] {
            let mut v = voice_of(&patch(kind, &[(voice::VOICES, f32::from(!mono))]));
            for n in 0..64 {
                v.note_on(&trig(n, 40 + (n % 40) as u8));
                run(&mut v, 96);
                assert!(v.active() <= if mono { 1 } else { 12 }, "{kind:?}");
            }
            (0..64).for_each(|n| v.note_off(n));
            run(&mut v, 48_000);
            assert_eq!(v.active(), 0, "{kind:?} mono {mono}");
            assert_eq!(rms(&run(&mut v, 320)), 0.0);
        }
    }
}

#[test]
fn switching_to_one_voice_leaves_no_stuck_notes() {
    for kind in NEW {
        let mut v = voice_of(&patch(kind, &[]));
        (0..4).for_each(|n| v.note_on(&trig(n, 50 + n as u8)));
        run(&mut v, 960);
        v.set_param(voice::VOICES as u16, 0.0);
        run(&mut v, 64);
        v.note_on(&trig(9, 60));
        run(&mut v, 48_000);
        assert_eq!(v.active(), 1, "{kind:?}");
        (0..10).for_each(|n| v.note_off(n));
        run(&mut v, 48_000);
        assert_eq!(v.active(), 0, "{kind:?}");
    }
}

#[test]
fn ties_glide_without_a_new_attack() {
    for kind in NEW {
        let set = [(voice::VOICES, 0.0), (voice::GLIDE, 0.05), (voice::A_ATTACK, 0.08), (granular::PITCH_SPREAD, 0.0)];
        let n = if kind == Granular { 4 } else { 3 };
        let mut v = voice_of(&patch(kind, &set[..n]));
        v.note_on(&trig(1, 57));
        run(&mut v, 9_600);
        v.note_off(1);
        v.note_on(&Trigger { glide: true, ..trig(2, 69) });
        assert!(rms(&run(&mut v, 960)) > 0.05, "{kind:?} started again from silence");
        run(&mut v, 9_600);
        v.note_off(2);
        run(&mut v, 48_000);
        assert_eq!(v.active(), 0);
    }
}

#[test]
fn starting_and_stealing_do_not_click() {
    // A sine-like patch: any corner in it stands out as a large second difference.
    let patches = [
        patch(Fm, &[(fm::OPS + fm::STRIDE + fm::LEVEL, 0.0), (voice::A_ATTACK, 0.01)]),
        patch(Wavetable, &[(wavetable::POS_A, 0.0), (voice::A_ATTACK, 0.01)]),
    ];
    for i in patches {
        let mut v = voice_of(&i);
        let bend = |y: &[f32]| y.windows(3).map(|w| (w[2] - 2.0 * w[1] + w[0]).abs()).fold(0.0, f32::max);
        let mut y = vec![];
        for n in 0..12 {
            v.note_on(&trig(n, 50 + n as u8));
            y.extend(left(&run(&mut v, 480)));
        }
        let steady = bend(&left(&run(&mut v, 9_600)));
        assert!(bend(&y) < steady * 3.0, "{:?} start: {} vs {steady}", i.kind, bend(&y));
        for n in 12..20 {
            v.note_on(&trig(n, 50 + n as u8));
            // The cut voice fades from wherever it was: steep, but never a full step.
            let y = left(&run(&mut v, 480));
            let step = y.windows(2).map(|w| (w[1] - w[0]).abs()).fold(0.0, f32::max);
            assert!(step < 0.12, "{:?} steal: {step}", i.kind);
        }
    }
}

#[test]
fn fm_stays_clean_at_high_pitch_and_depth() {
    use fm::*;
    let op = |n: usize, k: usize| OPS + (n - 1) * STRIDE + k;
    for (algorithm, pitch) in [(0, 72), (0, 96), (1, 96), (3, 100), (5, 84)] {
        let set = [
            (ALGORITHM, algorithm as f32),
            (INDEX, 2.0),
            (op(2, LEVEL), 1.0),
            (op(3, LEVEL), 0.6),
            (op(4, LEVEL), 0.6),
            (voice::WIDTH, 0.0),
        ];
        let y = left(&note(&patch(Fm, &set), pitch, 4_800, 8_192));
        let a = worst_alias(&y, pitch_hz(pitch as f32) as f64);
        assert!(a < -40.0, "algorithm {algorithm} at {pitch}: {a:.0} dB");
    }
}

#[test]
fn fm_feedback_turns_a_sine_into_a_saw_and_stays_bounded() {
    use fm::*;
    let four = OPS + 3 * STRIDE;
    let mut set = vec![(ALGORITHM, 7.0), (four + LEVEL, 1.0), (voice::WIDTH, 0.0)];
    set.extend((0..3).map(|n| (OPS + n * STRIDE + LEVEL, 0.0)));
    let play = |fb: f32, pitch: u8| {
        let mut s = set.clone();
        s.push((FEEDBACK, fb));
        left(&note(&patch(Fm, &s), pitch, 4_800, 8_192))
    };
    let hz = pitch_hz(45.0) as f64;
    let slope = |y: &[f32], k: f64| level_at(y, hz * k) / level_at(y, hz);
    let (plain, full) = (play(0.0, 45), play(1.0, 45));
    assert!(slope(&plain, 2.0) < 0.001);
    assert!((0.3..0.7).contains(&slope(&full, 2.0)) && (0.12..0.5).contains(&slope(&full, 4.0)));
    // Still a pitched tone rather than noise, over the whole keyboard.
    for pitch in [24, 45, 69, 93, 110] {
        let y = play(1.0, pitch);
        let a = worst_alias(&y, pitch_hz(pitch as f32) as f64);
        assert!(a < -38.0, "{pitch}: {a:.0} dB");
        assert!(y.iter().all(|x| x.abs() < 1.0));
    }
}

#[test]
fn every_algorithm_sounds_different() {
    use fm::*;
    let ys: Vec<Vec<f32>> = (0..ALGORITHMS.len())
        .map(|a| {
            let mut set = vec![(ALGORITHM, a as f32)];
            for (n, r) in [3.0, 8.0, 12.0, 14.0].into_iter().enumerate() {
                set.extend([(OPS + n * STRIDE + RATIO, r), (OPS + n * STRIDE + LEVEL, 0.5)]);
            }
            left(&note(&patch(Fm, &set), 45, 4_800, 8_192))
        })
        .collect();
    let print = |y: &[f32]| (1..40).map(|k| level_at(y, pitch_hz(45.0) as f64 * k as f64)).collect::<Vec<_>>();
    let prints: Vec<_> = ys.iter().map(|y| print(y)).collect();
    for a in 0..prints.len() {
        for b in a + 1..prints.len() {
            let d: f64 = prints[a].iter().zip(&prints[b]).map(|(x, y)| (x - y).abs()).sum();
            assert!(d > 0.02, "{} and {} are alike: {d}", ALGORITHMS[a], ALGORITHMS[b]);
        }
    }
}

#[test]
fn wavetables_do_not_alias() {
    use wavetable::*;
    for (t, name) in TABLES.iter().enumerate() {
        for (pos, pitch) in [(1.0, 60), (0.6, 84), (1.0, 100), (0.8, 112)] {
            let set = [(TABLE_A, t as f32), (POS_A, pos), (voice::WIDTH, 0.0)];
            let y = left(&note(&patch(Wavetable, &set), pitch, 4_800, 8_192));
            let a = worst_alias(&y, pitch_hz(pitch as f32) as f64);
            assert!(a < -50.0, "{name} at {pos} {pitch}: {a:.0} dB");
        }
    }
}

#[test]
fn gliding_a_wavetable_changes_brightness_smoothly() {
    use wavetable::*;
    // Up four octaves: loudness must not jump where the band-limited versions change.
    let i = patch(Wavetable, &[(TABLE_A, 0.0), (POS_A, 1.0), (voice::WIDTH, 0.0)]);
    let mut v = voice_of(&i);
    v.note_on(&Trigger { slide: 24, len_samples: 96_000.0, ..trig(1, 70) });
    run(&mut v, 4_800);
    let y = left(&run(&mut v, 90_000));
    let high: Vec<f32> = y.windows(2).map(|w| w[1] - w[0]).collect();
    let level = |x: &[f32]| 10.0 * (x.iter().map(|v| v * v).sum::<f32>() / x.len() as f32).log10();
    let levels: Vec<f32> = high.as_chunks::<1_500>().0.iter().map(|c| level(c)).collect();
    let jump = levels.windows(2).map(|w| (w[1] - w[0]).abs()).fold(0.0, f32::max);
    assert!(jump < 0.8, "brightness jumps by {jump} dB");
}

#[test]
fn grains_follow_their_seed_and_settings() {
    use granular::*;
    let cloud = |set: &[(usize, f32)]| {
        let mut all = vec![(JITTER, 0.5), (PITCH_SPREAD, 5.0), (TIMING, 0.5)];
        all.extend_from_slice(set);
        patch(Granular, &all)
    };
    let twice = |i: &Instrument| {
        let mut v = voice_of(i);
        let mut take = |id| {
            v.note_on(&trig(id, 60));
            let y = run(&mut v, 9_600);
            v.note_off(id);
            run(&mut v, 48_000);
            y
        };
        (take(1), take(2))
    };
    let (a, b) = twice(&cloud(&[(REPEAT, 1.0)]));
    assert!(a == b, "a repeating cloud differs");
    let (c, d) = twice(&cloud(&[(REPEAT, 0.0)]));
    assert!(c != d, "a varying cloud repeats");
    // The whole thing is still reproducible, and the seed matters.
    assert!(twice(&cloud(&[(REPEAT, 0.0)])) == (c, d));
    assert!(twice(&cloud(&[(REPEAT, 1.0), (SEED, 2.0)])).0 != a);
}

#[test]
fn grain_density_and_size_set_the_rhythm() {
    use granular::*;
    // Ten short grains a second are ten separate bursts.
    let set = [(DENSITY, 10.0), (SIZE, 0.02), (TIMING, 0.0), (WINDOW, 0.0)];
    let y = note(&patch(Granular, &set), 60, 0, 48_000);
    let loud: Vec<bool> = y.chunks(480).map(|c| rms(c) > 0.01).collect();
    let bursts = loud.windows(2).filter(|w| !w[0] && w[1]).count() + usize::from(loud[0]);
    assert_eq!(bursts, 10);
    // Loudness hardly depends on how many grains overlap, even past the limit.
    let level =
        |d: f32, s: f32| rms(&note(&patch(Granular, &[(DENSITY, d), (SIZE, s), (JITTER, 1.0)]), 60, 9_600, 48_000));
    let base = level(25.0, 0.1);
    for (d, s) in [(60.0, 0.1), (200.0, 0.05), (200.0, 0.5), (15.0, 0.4)] {
        let r = 20.0 * (level(d, s) / base).log10();
        assert!(r.abs() < 4.0, "density {d}, size {s}: {r:.1} dB");
    }
}

#[test]
fn granular_without_a_sample_is_silent_and_safe() {
    let mut v = Voice::new(&Instrument::new(Granular), &|_| None, SR);
    v.note_on(&trig(1, 60));
    assert_eq!(rms(&run(&mut v, 4_800)), 0.0);
    v.note_off(1);
    run(&mut v, 48_000);
    assert_eq!(v.active(), 0);
}

// ---- the matrix

/// A steady tone on any melodic instrument, for watching its level.
fn steady(kind: InstrumentKind) -> Instrument {
    match kind {
        Bass | Poly => patch(kind, &[(synth::A_SUSTAIN, 1.0), (synth::LEVEL, -20.0), (synth::VELOCITY, 0.0)]),
        Sampler => patch(kind, &[(sampler::LOOP, 1.0), (sampler::GAIN, -20.0), (sampler::VELOCITY, 0.0)]),
        _ => patch(kind, &[(voice::LEVEL, -20.0), (voice::VELOCITY, 0.0)]),
    }
}
const MELODIC: [InstrumentKind; 6] = [Bass, Poly, Sampler, Fm, Wavetable, Granular];

#[test]
fn idle_routes_change_nothing() {
    for kind in MELODIC {
        let i = steady(kind);
        let plain = note(&i, 57, 0, 9_600);
        let level = kind.level_param();
        // No source, no amount, or a target that cannot be modulated.
        let wiring = kind.mod_base().unwrap() + modulation::ROUTES;
        for (src, target, amount) in [
            (source::OFF, level, 1.0),
            (source::VELOCITY, level, 0.0),
            (source::VELOCITY, wiring, 1.0),
            (source::ENV, 255, 1.0),
        ] {
            let mut j = i.clone();
            j.route(2, src, target, amount, false);
            assert!(note(&j, 57, 0, 9_600) == plain, "{kind:?} {src} {target}");
        }
    }
}

#[test]
fn a_macro_moves_its_target_by_the_stated_amount() {
    for kind in MELODIC {
        let level = kind.level_param();
        let spec = kind.specs()[level];
        let mut i = steady(kind);
        // A quarter of the level's range at full macro, half of that at half.
        i.route(0, source::MACRO2, level, 0.25, false);
        let mac = kind.mod_base().unwrap() + modulation::MACRO1 + 1;
        let db = |i: &Instrument| 20.0 * rms(&note(i, 57, 9_600, 48_000)).log10();
        let zero = db(&i);
        for m in [0.5, 1.0] {
            i.set_param(mac as u16, m);
            let want = (spec.max - spec.min) * 0.25 * m;
            let got = db(&i) - zero;
            assert!((got - want).abs() < 0.3, "{kind:?}: {got:.2} dB, wanted {want:.2}");
        }
    }
}

#[test]
fn ranges_and_signs_of_routes() {
    let level = voice::LEVEL;
    let i = steady(Fm);
    let db = |amount: f32, both: bool, vel: u8| {
        let mut i = i.clone();
        i.route(0, source::VELOCITY, level, amount, both);
        let mut v = voice_of(&i);
        v.note_on(&Trigger { vel, ..trig(1, 57) });
        run(&mut v, 9_600);
        20.0 * rms(&run(&mut v, 9_600)).log10()
    };
    let span = 66.0;
    let base = db(0.0, false, 127);
    // One way: up from the setting. Both ways: around it. Negative: mirrored.
    for (amount, both, vel, want) in [
        (0.2, false, 127, 0.2),
        (0.2, true, 127, 0.2),
        (0.2, true, 1, -0.2),
        (0.2, false, 1, 0.0),
        (-0.2, false, 127, -0.2),
        (-0.2, true, 1, 0.2),
    ] {
        let got = db(amount, both, vel) - base;
        assert!((got - want * span).abs() < 0.7, "{amount} {both} {vel}: {got:.1}");
    }
    // Several routes to one target add up, and the sum stays in range.
    let mut j = i.clone();
    (0..6).for_each(|s| j.route(s, source::VELOCITY, level, 1.0, false));
    let loud = rms(&note(&j, 57, 9_600, 9_600));
    (0..6).for_each(|s| j.route(s, source::OFF, 0, 0.0, false));
    j.set_param(level as u16, 6.0);
    assert!((loud / rms(&note(&j, 57, 9_600, 9_600)) - 1.0).abs() < 0.02);
}

#[test]
fn note_sources_differ_by_note_and_track_sources_do_not() {
    // The level of a note under a slow square LFO, for a note begun half a cycle later.
    let at = |scope: f32| {
        let mut i = steady(Wavetable);
        let b = voice::MOD;
        i.set_param((b + modulation::LFO_WAVE) as u16, 2.0);
        i.set_param((b + modulation::LFO_RATE) as u16, 1.0);
        i.set_param((b + modulation::LFO_SCOPE) as u16, scope);
        i.route(0, source::LFO, voice::LEVEL, 0.2, true);
        let mut v = voice_of(&i);
        run(&mut v, 25_600);
        v.note_on(&trig(1, 57));
        run(&mut v, 4_800);
        rms(&run(&mut v, 9_600))
    };
    assert!(at(1.0) > at(0.0) * 5.0, "the track's LFO is in its low half by then, the note's own just began");
    // Random and key follow the note.
    let mut i = steady(Fm);
    i.route(0, source::RANDOM, voice::LEVEL, 0.3, true);
    let mut v = voice_of(&i);
    let levels: Vec<f32> = (0..6)
        .map(|n| {
            v.note_on(&trig(n, 57));
            run(&mut v, 4_800);
            let y = rms(&run(&mut v, 4_800));
            v.note_off(n);
            run(&mut v, 48_000);
            y
        })
        .collect();
    let (lo, hi) = levels.iter().fold((f32::MAX, 0.0f32), |(a, b), x| (a.min(*x), b.max(*x)));
    assert!(hi > lo * 1.5, "{levels:?}");
    let mut k = steady(Fm);
    k.route(0, source::KEY, voice::LEVEL, 0.4, true);
    assert!(rms(&note(&k, 84, 9_600, 9_600)) > 2.0 * rms(&note(&k, 36, 9_600, 9_600)));
}

#[test]
fn the_matrix_envelope_rises_falls_and_releases() {
    let mut i = steady(Fm);
    let b = voice::MOD;
    for (k, v) in [(modulation::ENV_ATTACK, 0.1), (modulation::ENV_DECAY, 0.4), (modulation::ENV_SUSTAIN, 0.0)] {
        i.set_param((b + k) as u16, v);
    }
    i.route(0, source::ENV, voice::LEVEL, 0.3, false);
    let mut v = voice_of(&i);
    v.note_on(&trig(1, 57));
    let y = run(&mut v, 48_000);
    let at = |s: f32| rms(&y[(s * SR) as usize..][..960]);
    assert!(at(0.1) > at(0.01) * 4.0 && at(0.1) > at(0.6) * 4.0, "{} {} {}", at(0.01), at(0.1), at(0.6));
}

#[test]
fn locks_reach_routes_for_one_note() {
    let mut i = steady(Wavetable);
    i.route(0, source::VELOCITY, voice::LEVEL, 0.0, false);
    let amount = voice::MOD + modulation::ROUTES + modulation::AMOUNT;
    let lock = [Lock { target: Target::Inst(amount as u16), value: 0.3 }];
    let mut v = voice_of(&i);
    let mut take = |id, locks: &[Lock]| {
        v.note_on(&Trigger { locks, ..trig(id, 57) });
        run(&mut v, 4_800);
        let y = rms(&run(&mut v, 4_800));
        v.note_off(id);
        run(&mut v, 48_000);
        y
    };
    let (a, b, c) = (take(1, &[]), take(2, &lock), take(3, &[]));
    assert!(b > a * 3.0 && (c / a - 1.0).abs() < 0.01, "{a} {b} {c}");
}

#[test]
fn routes_that_affect_their_own_source_stay_bounded() {
    for kind in MELODIC {
        let mut i = steady(kind);
        let n = kind.specs().len();
        let targets: Vec<usize> = (0..n).filter(|k| kind.can_modulate(*k)).collect();
        // Every target from every source, six at a time, at full depth.
        let sources: Vec<usize> = kind.mod_sources().skip(1).collect();
        for (round, chunk) in targets.chunks(6).enumerate() {
            for (s, t) in chunk.iter().enumerate() {
                let sign = if (round + s) % 2 == 0 { 1.0 } else { -1.0 };
                i.route(s, sources[(round * 5 + s) % sources.len()], *t, sign, s % 2 == 0);
            }
            let mut v = voice_of(&i);
            for k in 0..8 {
                v.note_on(&Trigger { accent: k % 2 == 0, glide: k % 3 == 0, ..trig(k, 30 + 10 * k as u8) });
                run(&mut v, 480);
                v.note_off(k);
            }
            run(&mut v, 4_800);
            v.release_all();
        }
    }
}
