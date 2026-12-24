use crate::{Block, QUANTUM, Svf, SvfCoef, db};

/// Stereo-linked feed-forward compressor.
#[derive(Clone, Copy, Debug, Default)]
pub struct Compressor {
    /// Smoothed gain reduction in dB, zero or negative.
    gr: f32,
}

impl Compressor {
    /// Parameters in table order: threshold, ratio, attack, release, make-up.
    pub fn process(&mut self, l: &mut Block, r: &mut Block, p: &[f32], rate: f32) {
        let slope = 1.0 / p[1].max(1.0) - 1.0;
        let att = 1.0 - (-1.0 / (p[2] * rate)).exp();
        let rel = 1.0 - (-1.0 / (p[3] * rate)).exp();
        for i in 0..QUANTUM {
            let peak = l[i].abs().max(r[i].abs()).max(1e-6);
            let over = 20.0 * peak.log10() - p[0];
            // 6 dB soft knee around the threshold.
            let over = if over <= -3.0 {
                0.0
            } else if over < 3.0 {
                (over + 3.0) * (over + 3.0) / 12.0
            } else {
                over
            };
            let want = over * slope;
            self.gr += (want - self.gr) * if want < self.gr { att } else { rel };
            let g = 10f32.powf((self.gr + p[4]) * 0.05);
            l[i] *= g;
            r[i] *= g;
        }
        if self.gr > -1e-6 {
            self.gr = 0.0;
        }
    }
    pub fn reduction_db(&self) -> f32 {
        -self.gr
    }
}

/// Compressor steered by another track: the louder the key, the lower the signal.
#[derive(Clone, Copy, Debug, Default)]
pub struct Sidechain {
    gr: f32,
    low: Svf,
}

impl Sidechain {
    /// Parameters: threshold, ratio, attack, release, listen below, make-up.
    /// Without a key the signal passes and any reduction dies away.
    pub fn process(&mut self, l: &mut Block, r: &mut Block, key: Option<&Block>, p: &[f32], rate: f32) {
        let slope = 1.0 / p[1].max(1.0) - 1.0;
        let att = 1.0 - (-1.0 / (p[2] * rate)).exp();
        let rel = 1.0 - (-1.0 / (p[3] * rate)).exp();
        let k = SvfCoef::new(p[4], 1.414, rate);
        for i in 0..QUANTUM {
            let x = self.low.tick(key.map_or(0.0, |b| b[i]), &k).low;
            let over = 20.0 * x.abs().max(1e-6).log10() - p[0];
            let want = over.max(0.0) * slope;
            self.gr += (want - self.gr) * if want < self.gr { att } else { rel };
            let g = 10f32.powf((self.gr + p[5]) * 0.05);
            l[i] *= g;
            r[i] *= g;
        }
        self.low.settle();
        if self.gr > -1e-6 {
            self.gr = 0.0;
        }
    }
    pub fn reduction_db(&self) -> f32 {
        -self.gr
    }
}

/// Look-ahead in frames, and therefore the latency of the limiter.
pub const LOOKAHEAD: usize = 64;
/// Frames by which the limiter's output is late.
pub const LIMITER_LATENCY: usize = LOOKAHEAD - 1;

/// Brick-wall limiter. The gain is the moving average of a sliding minimum, so
/// it always reaches the needed reduction by the time a peak comes out.
#[derive(Clone, Debug)]
pub struct Limiter {
    delay: [[f32; 2]; LOOKAHEAD],
    need: [f32; LOOKAHEAD],
    avg: [f32; LOOKAHEAD],
    pos: usize,
    env: f32,
}

impl Default for Limiter {
    fn default() -> Self {
        Self { delay: [[0.0; 2]; LOOKAHEAD], need: [1.0; LOOKAHEAD], avg: [1.0; LOOKAHEAD], pos: 0, env: 1.0 }
    }
}

impl Limiter {
    /// Parameters: input gain, ceiling, release.
    pub fn process(&mut self, l: &mut Block, r: &mut Block, p: &[f32], rate: f32) {
        let (gain, ceil) = (db(p[0]), db(p[1]));
        let rel = 1.0 - (-1.0 / (p[2] * rate)).exp();
        for i in 0..QUANTUM {
            let x = [l[i] * gain, r[i] * gain];
            let peak = x[0].abs().max(x[1].abs());
            self.need[self.pos] = if peak > ceil { ceil / peak } else { 1.0 };
            let min = self.need.iter().fold(1.0f32, |a, b| a.min(*b));
            self.env = min.min(self.env + (1.0 - self.env) * rel);
            self.avg[self.pos] = self.env;
            let g = self.avg.iter().sum::<f32>() * (1.0 / LOOKAHEAD as f32);
            let next = (self.pos + 1) % LOOKAHEAD;
            let out = self.delay[next];
            self.delay[self.pos] = x;
            // The clamp only absorbs rounding error of the averaged gain.
            l[i] = (out[0] * g).clamp(-ceil, ceil);
            r[i] = (out[1] * g).clamp(-ceil, ceil);
            self.pos = next;
        }
    }
    pub fn reduction_db(&self) -> f32 {
        -20.0 * self.env.max(1e-6).log10()
    }
}
