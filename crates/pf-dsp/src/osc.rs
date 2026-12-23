use std::f32::consts::TAU;

/// Small fast noise source with a fixed seed, so renders repeat exactly.
#[derive(Clone, Copy, Debug)]
pub struct Noise(u32);

impl Noise {
    pub fn new(seed: u32) -> Self {
        Self(seed.wrapping_mul(0x9E37_79B9) | 1)
    }
    #[inline]
    pub fn next(&mut self) -> f32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 17;
        self.0 ^= self.0 << 5;
        self.0 as i32 as f32 / 2_147_483_648.0
    }
}

/// Polynomial correction for a unit step at phase 0 (polyBLEP).
#[inline]
fn blep(t: f32, dt: f32) -> f32 {
    if t < dt {
        let x = t / dt;
        x + x - x * x - 1.0
    } else if t > 1.0 - dt {
        let x = (t - 1.0) / dt;
        x * x + x + x + 1.0
    } else {
        0.0
    }
}

/// Correction for a unit slope change at phase 0 (integrated polyBLEP).
#[inline]
fn blamp(t: f32, dt: f32) -> f32 {
    if t < dt {
        let x = t / dt - 1.0;
        -x * x * x / 3.0
    } else if t > 1.0 - dt {
        let x = (t - 1.0) / dt + 1.0;
        x * x * x / 3.0
    } else {
        0.0
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Wave {
    #[default]
    Saw,
    Pulse,
    Triangle,
    Sine,
}

impl Wave {
    pub fn from_param(v: f32) -> Self {
        match v as u8 {
            0 => Wave::Saw,
            1 => Wave::Pulse,
            2 => Wave::Triangle,
            _ => Wave::Sine,
        }
    }
}

/// Band-limited oscillator with a phase in `[0, 1)`.
#[derive(Clone, Copy, Debug, Default)]
pub struct Osc {
    pub phase: f32,
}

impl Osc {
    /// `dt` is frequency over sample rate; `pw` only matters for pulse.
    #[inline]
    pub fn next(&mut self, wave: Wave, dt: f32, pw: f32) -> f32 {
        let dt = dt.clamp(1e-7, 0.45);
        let p = self.phase;
        let y = match wave {
            Wave::Sine => (p * TAU).sin(),
            Wave::Saw => 2.0 * p - 1.0 - blep(p, dt),
            Wave::Pulse => {
                let pw = pw.clamp(0.02, 0.98);
                let mut q = p - pw;
                if q < 0.0 {
                    q += 1.0;
                }
                // Subtracting the mean removes the DC of narrow pulses.
                let raw = if p < pw { 1.0 } else { -1.0 };
                raw + blep(p, dt) - blep(q, dt) - (2.0 * pw - 1.0)
            }
            Wave::Triangle => {
                let q = if p < 0.5 { p + 0.5 } else { p - 0.5 };
                1.0 - 4.0 * (p - 0.5).abs() + 4.0 * dt * (blamp(p, dt) - blamp(q, dt))
            }
        };
        self.phase += dt;
        if self.phase >= 1.0 {
            self.phase -= 1.0;
        }
        y
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Lfo {
    phase: f32,
    held: f32,
    noise: Noise,
}

impl Lfo {
    pub fn new(seed: u32) -> Self {
        let mut noise = Noise::new(seed);
        Self { phase: 0.0, held: noise.next(), noise }
    }
    pub fn retrigger(&mut self) {
        self.phase = 0.0;
    }
    /// Value now in -1..1, then move on by `cycles`.
    pub fn next(&mut self, wave: u8, cycles: f32) -> f32 {
        let p = self.phase;
        let y = match wave {
            0 => (p * TAU).sin(),
            1 => 1.0 - 4.0 * ((p + 0.25).fract() - 0.5).abs(),
            2 => {
                if p < 0.5 {
                    1.0
                } else {
                    -1.0
                }
            }
            3 => 1.0 - 2.0 * p,
            _ => self.held,
        };
        self.phase += cycles;
        if self.phase >= 1.0 {
            self.phase = self.phase.fract();
            self.held = self.noise.next();
        }
        y
    }
}
