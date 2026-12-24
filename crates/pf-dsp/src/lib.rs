//! Allocation-free signal processing. Every processor works on fixed blocks of
//! [`QUANTUM`] frames, which also makes output independent of device buffer size.
pub mod color;
pub mod dynamics;
pub mod env;
pub mod filter;
pub mod fx;
pub mod osc;
pub mod perform;
pub mod smooth;
pub mod space;

pub use color::*;
pub use dynamics::*;
pub use env::*;
pub use filter::*;
pub use fx::*;
pub use osc::*;
pub use perform::*;
pub use smooth::*;
pub use space::*;

/// Frames processed at once; also the control rate for parameters.
pub const QUANTUM: usize = 32;
pub type Block = [f32; QUANTUM];

/// Timing context shared by tempo-aware processors.
#[derive(Clone, Copy, Debug)]
pub struct Ctx {
    pub rate: f32,
    /// Samples per musical tick at the current tempo.
    pub tick_len: f32,
    /// Song tick at the start of this block, with fraction, while playing.
    pub tick: Option<f64>,
}

impl Ctx {
    pub fn new(rate: u32, bpm: f64) -> Self {
        Self { rate: rate as f32, tick_len: (rate as f64 * 60.0 / (bpm * pf_model::PPQ as f64)) as f32, tick: None }
    }
}

pub fn db(v: f32) -> f32 {
    if v <= -59.95 { 0.0 } else { 10f32.powf(v * 0.05) }
}

/// Rational tanh approximation, exact limits of +-1.
#[inline]
pub fn tanh(x: f32) -> f32 {
    let x = x.clamp(-3.0, 3.0);
    x * (27.0 + x * x) / (27.0 + 9.0 * x * x)
}

/// Replace values too small to hear by zero so decaying feedback paths never
/// enter the slow denormal range.
#[inline]
pub fn flush(x: f32) -> f32 {
    if x.abs() < 1e-15 { 0.0 } else { x }
}

/// Equal-power pan gains for `pan` in -1..1, unity at the centre.
pub fn pan_gains(pan: f32) -> (f32, f32) {
    let a = (pan.clamp(-1.0, 1.0) + 1.0) * std::f32::consts::FRAC_PI_4;
    (a.cos() * std::f32::consts::SQRT_2, a.sin() * std::f32::consts::SQRT_2)
}
