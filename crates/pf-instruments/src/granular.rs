//! Clouds of short, windowed pieces of a sample.
use crate::keys::{Keys, Source};
use crate::matrix::Values;
use crate::sampler::read;
use pf_dsp::*;
use pf_model::granular::*;
use pf_model::{Instrument, InstrumentKind, SampleData, voice};
use std::sync::Arc;

/// Grains one note can sound at once. Further ones are left out.
const GRAINS: usize = 24;

#[derive(Clone, Copy, Debug, Default)]
struct Grain {
    pos: f64,
    step: f64,
    /// Progress through the window, 0..1. Idle grains stand at 1.
    at: f32,
    inc: f32,
    gain: (f32, f32),
    window: u8,
}

/// Grain envelopes; every one starts and ends at zero.
#[inline]
fn window(kind: u8, x: f32) -> f32 {
    match kind {
        // Close to a raised cosine, without the cost.
        0 => (4.0 * x * (1.0 - x)).powi(2),
        1 if x < 0.05 => x * 20.0,
        1 => ((1.0 - x) * (1.0 / 0.95)).powi(3),
        2 if x > 0.95 => (1.0 - x) * 20.0,
        2 => (x * (1.0 / 0.95)).powi(3),
        _ => (x * 10.0).min((1.0 - x) * 10.0).min(1.0),
    }
}
/// Mean power of each window, to match their loudness.
const POWER: [f32; 4] = [0.406, 0.154, 0.154, 0.867];

#[derive(Clone)]
pub struct GrainVoice {
    grains: [Grain; GRAINS],
    rng: Noise,
    /// Drives notes that are meant to differ from each other.
    seeds: Noise,
    /// Samples until the next grain.
    wait: f32,
    /// Distance the play position has moved, in sample frames.
    moved: f64,
    scan: f64,
    interval: f32,
    timing: f32,
    /// Prototype of the next grain, set at control rate.
    next: NextGrain,
}

#[derive(Clone, Copy, Debug, Default)]
struct NextGrain {
    position: f64,
    jitter: f64,
    step: f64,
    inc: f32,
    gain: f32,
    pitch_spread: f32,
    pan_spread: f32,
    reverse: f32,
    window: u8,
}

type Audio = Option<Arc<SampleData>>;
pub type GrainSynth = Keys<GrainVoice>;

impl GrainSynth {
    pub fn new(i: &Instrument, sample: Audio, rate: f32) -> Self {
        Self::with_data(i, sample.filter(|s| s.frames.len() >= 4), rate)
    }
}

impl GrainVoice {
    fn spawn(&mut self, d: &SampleData) {
        let g = self.next;
        // Draw the same number of values every time, so that turning one
        // control does not reshuffle the others.
        let [at, pitch, pan, back] = std::array::from_fn(|_| self.rng.next());
        let Some(slot) = self.grains.iter_mut().find(|g| g.at >= 1.0) else { return };
        let n = d.frames.len() as f64;
        let step = g.step * 2f64.powf((pitch * g.pitch_spread) as f64 / 12.0);
        // Grains stay inside the recording; one longer than it runs into silence.
        let span = (step / g.inc as f64).min(n);
        let start = (g.position + at as f64 * g.jitter * 0.5 + self.moved / n).rem_euclid(1.0) * (n - span);
        let reverse = (back + 1.0) * 0.5 < g.reverse;
        let (a, b) = pan_gains(pan * g.pan_spread);
        *slot = Grain {
            pos: if reverse { start + span } else { start },
            step: if reverse { -step } else { step },
            at: 0.0,
            inc: g.inc,
            gain: (a * g.gain, b * g.gain),
            window: g.window,
        };
    }
}

impl Source for GrainVoice {
    const KIND: InstrumentKind = InstrumentKind::Granular;
    const VOICES: usize = 8;
    type Data = Audio;

    fn new(seed: u32) -> Self {
        Self {
            grains: [Grain { at: 1.0, ..Default::default() }; GRAINS],
            rng: Noise::new(1),
            seeds: Noise::new(seed + 503),
            wait: 0.0,
            moved: 0.0,
            scan: 0.0,
            interval: 1.0,
            timing: 0.0,
            next: NextGrain::default(),
        }
    }
    fn start(&mut self, p: &Values, _: &Audio, _: bool) {
        self.grains.iter_mut().for_each(|g| g.at = 1.0);
        let differs = if p.get(REPEAT) >= 0.5 { 0.0 } else { self.seeds.next() * 8_000_000.0 };
        self.rng = Noise::new((p.get(SEED) as u32 * 7_919 + 17).wrapping_add(differs as i32 as u32));
        self.wait = 0.0;
        self.moved = 0.0;
    }
    fn control(&mut self, p: &Values, pitch: f32, _: u8, d: &Audio, rate: f32) {
        let Some(d) = d else { return };
        let native = d.rate as f64 / rate as f64;
        let (size, density) = (p.get(SIZE), p.get(DENSITY));
        let window = p.get(WINDOW) as u8;
        // Grains add up like noise, so loudness follows the root of the overlap.
        let overlap = (size * density).clamp(0.25, GRAINS as f32);
        self.next = NextGrain {
            position: p.get(POSITION) as f64,
            jitter: p.get(JITTER) as f64,
            step: native * 2f64.powf((pitch - p.get(ROOT)) as f64 / 12.0),
            inc: (1.0 / (size * rate)).min(0.25),
            gain: 1.0 / (overlap * POWER[(window as usize).min(3)]).sqrt(),
            pitch_spread: p.get(PITCH_SPREAD),
            pan_spread: p.get(PAN_SPREAD) * p.get(voice::WIDTH),
            reverse: p.get(REVERSE),
            window,
        };
        self.scan = p.get(SCAN) as f64 * native;
        self.interval = rate / density;
        self.timing = p.get(TIMING);
    }
    #[inline]
    fn next(&mut self, d: &Audio) -> [f32; 2] {
        let Some(d) = d else { return [0.0; 2] };
        if self.wait <= 0.0 {
            self.spawn(d);
            self.wait += (self.interval * (1.0 + self.rng.next() * self.timing)).max(1.0);
        }
        self.wait -= 1.0;
        self.moved += self.scan;
        let mut out = [0.0; 2];
        for g in self.grains.iter_mut().filter(|g| g.at < 1.0) {
            let x = read(&d.frames, g.pos);
            let w = window(g.window, g.at);
            out[0] += x[0] * w * g.gain.0;
            out[1] += x[1] * w * g.gain.1;
            g.pos += g.step;
            g.at += g.inc;
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn windows_close_and_match_their_stated_power() {
        for (kind, stated) in POWER.iter().enumerate() {
            let w: Vec<f32> = (0..=10_000).map(|i| window(kind as u8, i as f32 / 10_000.0)).collect();
            assert!(w[0].abs() < 1e-3 && w[10_000].abs() < 1e-3);
            assert!(w.iter().all(|x| (-1e-6..=1.001).contains(x)));
            let power = w.iter().map(|x| x * x).sum::<f32>() / 10_001.0;
            assert!((power - stated).abs() < 0.02, "{kind}: {power}");
        }
    }
}
