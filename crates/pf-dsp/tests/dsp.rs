//! DSP contracts (T08): measured pitch, envelope times, filtering and stability.
use pf_dsp::*;
use pf_model::{EffectKind, Rng, pitch_hz};
use std::f32::consts::TAU;

const SR: f32 = 48_000.0;

/// Magnitude of one frequency, normalised so a unit sine reads 1.0 (Goertzel with a Hann window).
fn level_at(x: &[f32], hz: f64, sr: f64) -> f64 {
    let n = x.len() as f64;
    let (mut re, mut im) = (0.0, 0.0);
    for (i, v) in x.iter().enumerate() {
        let w = 0.5 - 0.5 * (std::f64::consts::TAU * i as f64 / n).cos();
        let a = std::f64::consts::TAU * hz * i as f64 / sr;
        re += *v as f64 * w * a.cos();
        im += *v as f64 * w * a.sin();
    }
    4.0 * (re * re + im * im).sqrt() / n
}

fn rms(x: &[f32]) -> f32 {
    (x.iter().map(|v| v * v).sum::<f32>() / x.len() as f32).sqrt()
}

#[test]
fn a4_is_440_hz() {
    for sr in [44_100.0f32, 48_000.0, 96_000.0] {
        for wave in [Wave::Sine, Wave::Saw, Wave::Triangle, Wave::Pulse] {
            let mut o = Osc::default();
            let dt = pitch_hz(69.0) / sr;
            let x: Vec<f32> = (0..sr as usize).map(|_| o.next(wave, dt, 0.5)).collect();
            let best = (4300..=4500)
                .map(|i| i as f64 / 10.0)
                .max_by(|a, b| level_at(&x, *a, sr as f64).total_cmp(&level_at(&x, *b, sr as f64)));
            assert!((best.unwrap() - 440.0).abs() <= 0.2, "{wave:?} {sr}: {best:?}");
        }
    }
}

#[test]
fn oscillators_suppress_aliases() {
    // The 9th harmonic of 3 kHz-ish folds to an inharmonic frequency.
    let hz = 3_100.0;
    let alias = 48_000.0 - 9.0 * hz as f64;
    let render = |f: &mut dyn FnMut() -> f32| (0..48_000).map(|_| f()).collect::<Vec<f32>>();
    let mut o = Osc::default();
    let clean = render(&mut || o.next(Wave::Saw, hz / SR, 0.5));
    let mut p = 0.0f32;
    let naive = render(&mut || {
        p = (p + hz / SR).fract();
        2.0 * p - 1.0
    });
    let (a, b) = (level_at(&clean, alias, 48e3), level_at(&naive, alias, 48e3));
    assert!(a < b * 0.35, "band-limited {a} naive {b}");
}

#[test]
fn envelope_times_are_respected() {
    let mut e = Adsr::default();
    e.set(0.1, 0.2, 0.5, 0.3, SR);
    e.trigger();
    let v: Vec<f32> = (0..48_000).map(|_| e.next()).collect();
    let peak = v.iter().position(|x| *x >= 1.0).unwrap();
    assert!((peak as i32 - 4_800).abs() <= 2, "attack {peak}");
    let settled = v.iter().skip(peak).position(|x| (*x - 0.5) <= 0.5 * 0.001).unwrap();
    assert!((settled as f32 / 9_600.0 - 1.0).abs() < 0.02, "decay {settled}");
    e.release();
    let mut n = 0;
    while e.next() > 0.5 * 0.001 {
        n += 1;
    }
    assert!((n as f32 / 14_400.0 - 1.0).abs() < 0.02, "release {n}");
    for _ in 0..20_000 {
        e.next();
    }
    assert!(!e.active());
}

#[test]
fn filters_shape_the_spectrum() {
    let tone = |hz: f32, mode: u8| {
        let c = MultiCoef::new(mode, 1_000.0, 0.0, 0.0, SR);
        let mut f = MultiFilter::default();
        let y: Vec<f32> = (0..9_600).map(|i| f.tick(0.25 * (TAU * hz * i as f32 / SR).sin(), &c)).collect();
        20.0 * (rms(&y[4_800..]) / (0.25 / 2f32.sqrt())).log10()
    };
    assert!(tone(100.0, 0).abs() < 1.0);
    assert!(tone(8_000.0, 0) < -55.0, "{}", tone(8_000.0, 0));
    assert!(tone(8_000.0, 1) < -30.0);
    assert!(tone(8_000.0, 2).abs() < 1.0 && tone(100.0, 2) < -30.0);
    assert!(tone(1_000.0, 3) > tone(100.0, 3) + 12.0);
    assert!(tone(1_000.0, 4) < -20.0 && tone(100.0, 4).abs() < 1.0);
}

#[test]
fn eq_gain_is_accurate_and_flat_is_identity() {
    let run = |hz: f32, g: [f32; 3]| {
        let b = [
            EqCoef::new(Band::LowShelf, 120.0, g[0], SR),
            EqCoef::new(Band::Bell, 1_000.0, g[1], SR),
            EqCoef::new(Band::HighShelf, 6_000.0, g[2], SR),
        ];
        let mut e = Eq3::default();
        let mut l: Vec<f32> = (0..48_000).map(|i| (TAU * hz * i as f32 / SR).sin()).collect();
        let mut r = l.clone();
        e.process(&mut l, &mut r, &b);
        20.0 * (rms(&l[24_000..]) * 2f32.sqrt()).log10()
    };
    assert!((run(25.0, [12.0, 0.0, 0.0]) - 12.0).abs() < 1.0);
    assert!((run(1_000.0, [0.0, -9.0, 0.0]) + 9.0).abs() < 0.3);
    assert!((run(17_000.0, [0.0, 0.0, 6.0]) - 6.0).abs() < 1.0);
    assert!(run(1_000.0, [0.0; 3]).abs() < 0.001);
}

fn run_fx(u: &mut FxUnit, input: &mut dyn FnMut(usize) -> f32, blocks: usize) -> Vec<f32> {
    let c = Ctx::new(48_000, 120.0);
    let mut out = vec![];
    for b in 0..blocks {
        let mut l: Block = std::array::from_fn(|i| input(b * QUANTUM + i));
        let mut r = l;
        u.process(&mut l, &mut r, &c);
        out.extend_from_slice(&l);
    }
    out
}

fn unit(kind: EffectKind, set: &[(&str, f32)]) -> FxUnit {
    let mut p = pf_model::defaults(kind.specs());
    for (k, v) in set {
        p[kind.specs().iter().position(|s| s.key == *k).unwrap()] = *v;
    }
    FxUnit::new(kind, &p, false, SR)
}

#[test]
fn delay_echo_lands_on_the_beat() {
    let mut u = unit(EffectKind::Delay, &[("div", 8.0), ("ping_pong", 0.0), ("mix", 1.0), ("tone", 16_000.0)]);
    let y = run_fx(&mut u, &mut |i| f32::from(i == 0), 2_000);
    let peak = (0..y.len()).max_by(|a, b| y[*a].abs().total_cmp(&y[*b].abs())).unwrap();
    assert!((peak as i32 - 24_000).abs() <= 2, "{peak}");
}

#[test]
fn reverb_decays_in_the_set_time() {
    let mut u = unit(EffectKind::Reverb, &[("mix", 1.0), ("decay", 1.0), ("damp", 16_000.0), ("low_cut", 20.0)]);
    let y = run_fx(&mut u, &mut |i| f32::from(i == 0), 3_000);
    let early = rms(&y[9_600..14_400]);
    let late = rms(&y[33_600..38_400]);
    let drop = 20.0 * (early / late).log10();
    // 0.5 s apart at 60 dB per second; damping makes it a little faster.
    assert!((26.0..42.0).contains(&drop), "{drop}");
}

#[test]
fn limiter_holds_the_ceiling_and_compressor_reduces() {
    let mut rng = Rng::new(3);
    let mut u = unit(EffectKind::Limiter, &[("gain", 24.0), ("ceiling", -1.0)]);
    let y = run_fx(&mut u, &mut |_| rng.unit() * 2.0 - 1.0, 3_000);
    let peak = y.iter().fold(0.0f32, |a, b| a.max(b.abs()));
    assert!(peak <= db(-1.0) + 1e-6 && peak > 0.7, "{peak}");

    let mut u = unit(EffectKind::Compressor, &[("threshold", -20.0), ("ratio", 4.0), ("attack", 0.001)]);
    let y = run_fx(&mut u, &mut |i| (TAU * 1_000.0 * i as f32 / SR).sin(), 1_500);
    let out = 20.0 * (rms(&y[24_000..]) * 2f32.sqrt()).log10();
    assert!((-17.0..-12.0).contains(&out), "{out}");
}

#[test]
fn bypass_is_exact() {
    for kind in EffectKind::ALL {
        let mut u = unit(kind, &[]);
        let mut n = Noise::new(5);
        run_fx(&mut u, &mut |_| n.next(), 100);
        u.set_bypass(true);
        run_fx(&mut u, &mut |_| n.next(), 400);
        let (mut a, mut b) = (Noise::new(9), Noise::new(9));
        let y = run_fx(&mut u, &mut |_| a.next(), 50);
        assert!(y.iter().all(|y| *y == b.next()), "{kind:?}");
    }
}

#[test]
fn random_and_extreme_settings_stay_finite() {
    let mut rng = Rng::new(42);
    for kind in EffectKind::ALL {
        for sr in [22_050.0, 44_100.0, 192_000.0] {
            let mut u = FxUnit::new(kind, &pf_model::defaults(kind.specs()), false, sr);
            let mut noise = Noise::new(1);
            let c = Ctx::new(sr as u32, 40.0);
            for b in 0..1_500 {
                if b % 20 == 0 {
                    for (i, s) in kind.specs().iter().enumerate() {
                        let v = match rng.below(5) {
                            0 => s.min,
                            1 => s.max,
                            2 => f32::NAN,
                            _ => s.from_norm(rng.unit()),
                        };
                        u.set_param(i, v);
                    }
                }
                let amp = if b % 300 < 150 { 1.0 } else { 0.0 };
                let mut l: Block = std::array::from_fn(|_| noise.next() * amp);
                let mut r = l;
                u.process(&mut l, &mut r, &c);
                for v in l.iter().chain(&r) {
                    assert!(v.is_finite() && v.abs() < 200.0, "{kind:?} at {sr}: {v}");
                }
            }
        }
    }
}

#[test]
fn feedback_paths_fall_silent() {
    for kind in [EffectKind::Reverb, EffectKind::Delay, EffectKind::Filter, EffectKind::Chorus] {
        let mut u = unit(kind, &[("mix", 1.0)]);
        run_fx(&mut u, &mut |i| f32::from(i < 100), 10);
        let y = run_fx(&mut u, &mut |_| 0.0, 48_000 * 40 / QUANTUM);
        assert!(y[y.len() - 1_000..].iter().all(|v| *v == 0.0 || v.abs() > 1e-30), "{kind:?} left denormals");
        assert!(rms(&y[y.len() - 1_000..]) < 1e-6);
    }
}
