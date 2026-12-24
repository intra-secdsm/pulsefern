//! Beat repeat and the performance filter.
use pf_dsp::*;

const SR: f32 = 48_000.0;
/// At 120 BPM a sixteenth is 6000 frames.
const STEP: usize = 6_000;

/// Runs a repeater over `x`. `ctl` gets the block number.
fn run(u: &mut Repeater, x: &[f32], playing: bool, mut ctl: impl FnMut(usize) -> Repeat) -> Vec<f32> {
    let mut out = vec![];
    for (i, b) in x.as_chunks::<QUANTUM>().0.iter().enumerate() {
        let c = Ctx::new(48_000, 120.0);
        let tick = playing.then_some((i * QUANTUM) as f64 / c.tick_len as f64);
        let (mut l, mut r) = (*b, *b);
        u.process(&mut l, &mut r, &ctl(i), &Ctx { tick, ..c });
        assert!(l == r);
        out.extend(l);
    }
    out
}
fn on(ticks: u32) -> Repeat {
    Repeat { on: true, ticks, gate: 1.0, fade: 0.0 }
}
fn off() -> Repeat {
    Repeat { on: false, ..on(240) }
}
/// A slow ramp: every frame has its own value, so its origin can be read off.
fn ramp(n: usize) -> Vec<f32> {
    (0..n).map(|i| i as f32 / n as f32).collect()
}

#[test]
fn slices_repeat_on_the_grid_however_late_the_button_is() {
    let x = ramp(STEP * 12);
    // The slice holds the step from 2 to 3; the button comes late, by a third.
    for press in [2 * STEP, 2 * STEP + 2_000, 3 * STEP - 200] {
        let mut u = Repeater::new(SR);
        let y = run(&mut u, &x, true, |b| if b * QUANTUM >= press { on(240) } else { off() });
        assert!(y[..3 * STEP - 100] == x[..3 * STEP - 100], "untouched until the slice is complete");
        for n in 3..12 {
            for at in [0, 1, 500, 3_000, 5_800] {
                let (got, want) = (y[n * STEP + at], x[2 * STEP + at]);
                assert!((got - want).abs() < 2e-5, "press {press}, step {n}, frame {at}: {got} for {want}");
            }
        }
    }
}

#[test]
fn a_slice_that_was_not_heard_waits_for_the_next_division() {
    let x = ramp(STEP * 8);
    let mut u = Repeater::new(SR);
    // Playback starts in the middle of a step, straight into the button.
    let tail = &x[STEP / 2..];
    let mut out = vec![];
    for (i, b) in tail.as_chunks::<QUANTUM>().0.iter().enumerate() {
        let c = Ctx::new(48_000, 120.0);
        let tick = Some((STEP / 2 + i * QUANTUM) as f64 / c.tick_len as f64);
        let (mut l, mut r) = (*b, *b);
        u.process(&mut l, &mut r, &on(240), &Ctx { tick, ..c });
        out.extend(l);
    }
    let at = |frame: usize| out[frame - STEP / 2];
    assert_eq!(at(STEP + 3_000), x[STEP + 3_000], "the first whole step passes");
    assert!((at(3 * STEP + 3_000) - x[STEP + 3_000]).abs() < 2e-5);
}

#[test]
fn releasing_returns_to_the_input_and_the_next_press_takes_new_sound() {
    let x = ramp(STEP * 40);
    let mut u = Repeater::new(SR);
    // Held for so long that the buffer stops recording, then pressed again.
    let held = |b: usize| (STEP..30 * STEP).contains(&(b * QUANTUM)) || b * QUANTUM >= 33 * STEP;
    let y = run(&mut u, &x, true, |b| if held(b) { on(120) } else { off() });
    assert!((y[20 * STEP + 10] - x[STEP + 10]).abs() < 2e-5);
    assert!(y[30 * STEP + 200..33 * STEP] == x[30 * STEP + 200..33 * STEP]);
    assert!((y[39 * STEP + 10] - x[33 * STEP + 10]).abs() < 2e-5);
    assert!(u.is_running());
}

#[test]
fn seams_and_switching_do_not_click() {
    let x: Vec<f32> = (0..STEP * 16).map(|i| (i as f32 * 0.011).sin() * 0.5).collect();
    let mut u = Repeater::new(SR);
    let y = run(&mut u, &x, true, |b| {
        let at = b * QUANTUM;
        let ticks = [240, 120, 480, 60][at / (4 * STEP) % 4];
        Repeat { on: at % (3 * STEP) < 2 * STEP, ticks, gate: 0.6, fade: 0.5 }
    });
    let worst = y.windows(2).map(|w| (w[1] - w[0]).abs()).fold(0.0, f32::max);
    // The crossfade lasts 96 frames; the sine alone moves by 0.0055.
    assert!(worst < 0.04, "{worst}");
}

#[test]
fn gate_and_fade_shape_the_repeats() {
    let x = vec![0.5; STEP * 8];
    let mut u = Repeater::new(SR);
    let y = run(&mut u, &x, true, |_| Repeat { gate: 0.5, fade: 1.0, ..on(240) });
    assert_eq!(y[STEP / 2 + 1_000], 0.5, "the original is not gated");
    for n in 1..6 {
        let want = 0.5f32 * 0.5f32.powi(n);
        assert!((y[n as usize * STEP + 1_000] - want).abs() < 1e-4, "repeat {n}");
        assert!(y[n as usize * STEP + 4_000].abs() < 1e-6, "gap after repeat {n}");
    }
}

#[test]
fn it_works_without_a_running_song_and_at_any_length() {
    let x = ramp(STEP * 8);
    let mut u = Repeater::new(SR);
    let y = run(&mut u, &x, false, |b| if b * QUANTUM >= 2_016 { on(240) } else { off() });
    // Counted from the press, and starting the length of a seam before it.
    assert!((y[2_016 - 96 + STEP + 300] - x[2_016 - 96 + 300]).abs() < 2e-5);
    // A whole note at 40 BPM is 6 seconds, more than is kept: halved to 3.
    let mut u = Repeater::new(SR);
    let c = Ctx { tick: Some(0.0), ..Ctx::new(48_000, 40.0) };
    let mut last = vec![];
    for b in 0..(48_000 * 7 / QUANTUM) {
        let mut l: Block = std::array::from_fn(|k| (b * QUANTUM + k) as f32 * 1e-6);
        let mut r = l;
        u.process(&mut l, &mut r, &on(3_840), &c);
        last = l.to_vec();
    }
    assert!((last[0] - (48_000.0 - 32.0) * 1e-6).abs() < 2e-5, "second 7 repeats second 1: {}", last[0]);
}

fn level(amount: f32, resonance: f32, hz: f32) -> f32 {
    let mut f = SweepFilter::default();
    f.amount.snap(amount);
    f.resonance.snap(resonance);
    let mut sum = 0.0;
    for b in 0..1_500 {
        let mut l: Block = std::array::from_fn(|k| ((b * QUANTUM + k) as f32 * hz * std::f32::consts::TAU / SR).sin());
        let mut r = l;
        f.process(&mut l, &mut r, SR);
        if b >= 750 {
            sum += l.iter().map(|x| x * x).sum::<f32>();
        }
    }
    10.0 * (2.0 * sum / (750 * QUANTUM) as f32).log10()
}

#[test]
fn the_sweep_filter_closes_either_way_and_is_absent_in_the_middle() {
    for hz in [60.0, 1_000.0, 9_000.0] {
        assert!(level(0.0, 0.9, hz).abs() < 0.05);
    }
    assert!(level(-0.6, 0.2, 100.0).abs() < 1.0);
    assert!(level(-0.6, 0.2, 9_000.0) < -40.0);
    assert!(level(0.6, 0.2, 100.0) < -40.0);
    assert!(level(0.6, 0.2, 9_000.0).abs() < 1.5);
    // Resonance lifts the corner frequency.
    let corner = 18_000.0 * (70.0f32 / 18_000.0).powf(0.5);
    assert!(level(-0.5, 1.0, corner) > level(-0.5, 0.0, corner) + 9.0);
}

#[test]
fn sweeping_through_the_middle_is_smooth_and_ends_untouched() {
    let mut f = SweepFilter::default();
    let mut last = 0.0f32;
    let mut worst = 0.0f32;
    for b in 0..6_000 {
        let x: Block = std::array::from_fn(|k| ((b * QUANTUM + k) as f32 * 0.02).sin() * 0.5);
        f.amount.target = if b < 4_000 { ((b / 250) as f32 * 0.7).sin() } else { 0.0 };
        f.resonance.target = 0.6;
        let (mut l, mut r) = (x, x);
        f.process(&mut l, &mut r, SR);
        for y in l {
            worst = worst.max((y - last).abs());
            last = y;
        }
        if b > 5_000 {
            assert!(l == x, "off again");
        }
    }
    assert!(worst < 0.08, "{worst}");
}
