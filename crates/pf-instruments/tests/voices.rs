//! Voice lifecycle (T09) and instrument stability (part of T08).
use pf_dsp::*;
use pf_instruments::*;
use pf_model::*;
use std::sync::Arc;

const SR: f32 = 48_000.0;

fn trig(id: u32, pitch: u8) -> Trigger<'static> {
    Trigger { id, pitch, vel: 100, accent: false, glide: false, slide: 0, len_samples: 6_000.0, locks: &[] }
}

fn run(v: &mut Voice, blocks: usize) -> Vec<f32> {
    let c = Ctx::new(48_000, 120.0);
    let mut out = vec![];
    for _ in 0..blocks {
        let (mut l, mut r) = ([0.0; QUANTUM], [0.0; QUANTUM]);
        v.begin();
        v.render(&mut l, &mut r, 0, QUANTUM, &c);
        assert!(l.iter().chain(&r).all(|x| x.is_finite() && x.abs() < 40.0));
        out.extend_from_slice(&l);
    }
    out
}

fn peak(x: &[f32]) -> f32 {
    x.iter().fold(0.0, |a, b| a.max(b.abs()))
}

/// Pitch from the first autocorrelation peak that is close to the strongest,
/// so that multiples of the period are not mistaken for it.
fn pitch_of(x: &[f32]) -> f32 {
    let n = x.len() / 2;
    let score: Vec<f32> = (0..n.min(1_200)).map(|lag| (0..n).map(|i| x[i] * x[i + lag]).sum()).collect();
    let top = score[40..].iter().copied().fold(0.0, f32::max);
    let best = (40..score.len() - 1)
        .find(|k| score[*k] > 0.95 * top && score[*k] >= score[k - 1] && score[*k] >= score[k + 1])
        .unwrap();
    let (a, b, c) = (score[best - 1], score[best], score[best + 1]);
    SR / (best as f32 + 0.5 * (a - c) / (a - 2.0 * b + c))
}

fn sine_sample() -> Arc<SampleData> {
    let frames = (0..48_000).map(|i| [(std::f32::consts::TAU * 440.0 * i as f32 / SR).sin() * 0.5; 2]).collect();
    Arc::new(SampleData { rate: 48_000, frames })
}

fn build(kind: InstrumentKind, set: &[(usize, f32)]) -> Voice {
    let mut i = Instrument::new(kind);
    for (k, v) in set {
        i.set_param(*k as u16, *v);
    }
    i.sample = Some(AssetId(1));
    let s = sine_sample();
    Voice::new(&i, &|_| Some(s.clone()), SR)
}

#[test]
fn every_drum_sounds_and_ends() {
    for model in DrumModel::ALL {
        let mut i = Instrument::new(InstrumentKind::Drum);
        i.lanes = vec![DrumLane::new("x", model, &[(drum::DECAY, 0.2)])];
        let mut v = Voice::new(&i, &|_| None, SR);
        v.note_on(&trig(1, 0));
        let y = run(&mut v, 1_500);
        let p = peak(&y);
        assert!((0.15..1.6).contains(&p), "{model:?} peak {p}");
        assert_eq!(v.active(), 0, "{model:?} never ended");
        assert_eq!(peak(&y[y.len() - 64..]), 0.0);
    }
}

#[test]
fn closed_hat_chokes_open_hat() {
    let mut i = Instrument::new(InstrumentKind::Drum);
    i.lanes[4].params[drum::DECAY] = 4.0;
    let energy = |choke: bool| {
        let mut v = Voice::new(&i, &|_| None, SR);
        v.note_on(&trig(1, 4));
        run(&mut v, 100);
        if choke {
            v.note_on(&trig(2, 3));
        }
        run(&mut v, 300);
        (v.active(), peak(&run(&mut v, 50)))
    };
    assert_eq!(energy(false).0, 1);
    assert!(energy(false).1 > 0.02);
    assert_eq!(energy(true), (0, 0.0));
}

#[test]
fn notes_track_pitch() {
    for (kind, pitch) in [(InstrumentKind::Bass, 57), (InstrumentKind::Poly, 57), (InstrumentKind::Sampler, 57)] {
        let mut v = build(kind, &[]);
        if kind == InstrumentKind::Poly {
            v.set_param(synth::OSC_MIX as u16, 0.0);
            run(&mut v, 100);
        }
        v.note_on(&trig(1, pitch));
        let y = run(&mut v, 200);
        // The sampler plays a 440 Hz recording rooted at C4, so A3 is three semitones down.
        let want = if kind == InstrumentKind::Sampler { 440.0 * 2f32.powf(-3.0 / 12.0) } else { 220.0 };
        let got = pitch_of(&y[1_600..5_600]);
        assert!((got - want).abs() < 1.5, "{kind:?}: {got} vs {want}");
    }
}

#[test]
fn releases_finish_and_stealing_is_bounded() {
    for kind in [InstrumentKind::Bass, InstrumentKind::Poly, InstrumentKind::Sampler] {
        let mut v = build(kind, &[]);
        for n in 0..64 {
            v.note_on(&trig(n, 40 + (n % 40) as u8));
            run(&mut v, 3);
            assert!(v.active() <= 12);
        }
        for n in 0..64 {
            v.note_off(n);
        }
        v.release_all();
        run(&mut v, 2_000);
        assert_eq!(v.active(), 0, "{kind:?}");
        assert_eq!(peak(&run(&mut v, 10)), 0.0);
    }
}

#[test]
fn stealing_and_killing_do_not_click() {
    let mut v = build(InstrumentKind::Poly, &[(synth::CUTOFF, 400.0), (synth::FILTER_ENV, 0.0)]);
    for n in 0..12 {
        v.note_on(&trig(n, 40 + n as u8));
    }
    let y = run(&mut v, 300);
    let steepest = |x: &[f32]| x.windows(2).map(|w| (w[1] - w[0]).abs()).fold(0.0, f32::max);
    let normal = steepest(&y);
    v.kill();
    let mut join = vec![*y.last().unwrap()];
    join.extend(run(&mut v, 100));
    assert!(steepest(&join) < normal * 2.0, "{} vs {normal}", steepest(&join));
}

#[test]
fn bass_glide_ties_without_retrigger() {
    let mut v = build(InstrumentKind::Bass, &[(synth::GLIDE, 0.05), (synth::A_ATTACK, 0.05)]);
    v.note_on(&trig(1, 45));
    run(&mut v, 300);
    // Release and trigger on the same sample, as the sequencer does for adjacent steps.
    v.note_off(1);
    v.note_on(&Trigger { glide: true, ..trig(2, 57) });
    let y = run(&mut v, 400);
    assert!(peak(&y[..480]) > 0.05, "envelope restarted");
    assert!((pitch_of(&y[8_000..12_000]) - 220.0).abs() < 1.0);
    // The release of the first note must not silence the second.
    v.note_off(1);
    run(&mut v, 100);
    assert_eq!(v.active(), 1);
    v.note_off(2);
    run(&mut v, 1_000);
    assert_eq!(v.active(), 0);
}

#[test]
fn mono_falls_back_to_held_key() {
    let mut v = build(InstrumentKind::Bass, &[]);
    v.note_on(&trig(1, 45));
    run(&mut v, 50);
    v.note_on(&trig(2, 57));
    run(&mut v, 200);
    v.note_off(2);
    run(&mut v, 400);
    assert!((pitch_of(&run(&mut v, 125)) - 110.0).abs() < 1.0);
}

#[test]
fn slide_reaches_its_interval() {
    let mut v = build(InstrumentKind::Bass, &[]);
    v.note_on(&Trigger { slide: 12, len_samples: 9_600.0, ..trig(1, 45) });
    run(&mut v, 320);
    assert!((pitch_of(&run(&mut v, 125)) - 220.0).abs() < 1.5);
}

#[test]
fn locks_change_one_note_only() {
    let mut v = build(InstrumentKind::Bass, &[(synth::CUTOFF, 200.0), (synth::FILTER_ENV, 0.0)]);
    let lock = [Lock { target: Target::Inst(synth::CUTOFF as u16), value: 8_000.0 }];
    // Steepest step relative to level: the edge of a saw survives only an open filter.
    let bright = |y: &[f32]| y.windows(2).map(|w| (w[1] - w[0]).abs()).fold(0.0, f32::max) / peak(y);
    let mut play = |locks: &'static [Lock]| {
        v.note_on(&Trigger { locks, ..trig(1, 45) });
        let y = run(&mut v, 100);
        v.note_off(1);
        run(&mut v, 500);
        bright(&y[800..])
    };
    let a = play(&[]);
    let b = play(Box::leak(Box::new(lock)));
    let c = play(&[]);
    assert!(b > a * 2.0);
    assert!((c / a - 1.0).abs() < 0.05);
}

#[test]
fn sampler_modes() {
    use sampler::*;
    let len = |set: &[(usize, f32)], off: bool| {
        let mut v = build(InstrumentKind::Sampler, set);
        v.note_on(&trig(1, 60));
        run(&mut v, 30);
        if off {
            v.note_off(1);
        }
        run(&mut v, 1_600);
        v.active()
    };
    assert_eq!(len(&[], false), 0, "one-shot ends with the sample");
    assert_eq!(len(&[(LOOP, 1.0)], false), 1, "loop holds");
    assert_eq!(len(&[(LOOP, 1.0)], true), 0, "loop releases");
    // A loop over whole cycles with a crossfade has no step at the seam.
    let mut v = build(InstrumentKind::Sampler, &[(LOOP, 1.0), (LOOP_START, 0.5), (LOOP_FADE, 0.05), (END, 0.8013)]);
    v.note_on(&trig(1, 60));
    let y = run(&mut v, 4_000);
    let jump = y[2_000..].windows(2).map(|w| (w[1] - w[0]).abs()).fold(0.0, f32::max);
    assert!(jump < 0.045, "loop click {jump}");
}

#[test]
fn random_parameters_stay_finite() {
    let mut rng = Rng::new(42);
    for kind in InstrumentKind::ALL {
        for sr in [44_100.0, 96_000.0] {
            let mut i = Instrument::new(kind);
            i.sample = Some(AssetId(1));
            let s = sine_sample();
            let mut v = Voice::new(&i, &|_| Some(s.clone()), sr);
            let ids: Vec<u16> = (0..256).filter(|k| i.spec(*k).is_some()).collect();
            for n in 0..600 {
                for _ in 0..6 {
                    let id = *rng.pick(&ids);
                    let sp = i.spec(id).unwrap();
                    let x = match rng.below(3) {
                        0 => sp.min,
                        1 => sp.max,
                        _ => sp.from_norm(rng.unit()),
                    };
                    v.set_param(id, x);
                }
                let pitch = if kind == InstrumentKind::Drum { rng.below(12) } else { rng.below(128) } as u8;
                v.note_on(&Trigger {
                    slide: rng.range(-24, 24) as i8,
                    glide: rng.chance(0.3),
                    accent: true,
                    ..trig(n, pitch)
                });
                run(&mut v, 4);
                if rng.chance(0.7) {
                    v.note_off(n);
                }
            }
        }
    }
}
