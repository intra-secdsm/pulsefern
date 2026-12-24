//! Canonical, versioned musical model shared by every editor, the sequencer and the renderer.
//!
//! This crate has no UI, audio-device or filesystem dependencies.
pub mod genre;
pub mod instrument;
pub mod midi;
pub mod params;
pub mod pattern;
pub mod performance;
pub mod project;
pub mod scale;
pub mod time;

pub use genre::*;
pub use instrument::*;
pub use midi::*;
pub use params::*;
pub use pattern::*;
pub use performance::*;
pub use project::*;
pub use scale::*;
pub use time::*;

/// Small deterministic hash used wherever playback or generation needs a
/// reproducible "random" number (splitmix64 finaliser over mixed inputs).
pub fn hash64(parts: &[u64]) -> u64 {
    let mut h = 0x9E37_79B9_7F4A_7C15u64;
    for &p in parts {
        h = (h ^ p).wrapping_add(0x9E37_79B9_7F4A_7C15);
        h = (h ^ (h >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        h = (h ^ (h >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        h ^= h >> 31;
    }
    h
}

/// Deterministic sequential generator for algorithmic composition.
#[derive(Clone, Debug)]
pub struct Rng(u64);

impl Rng {
    pub fn new(seed: u64) -> Self {
        Self(hash64(&[seed]))
    }
    pub fn next_u64(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        hash64(&[self.0])
    }
    /// Uniform in `[0, 1)`.
    pub fn unit(&mut self) -> f32 {
        (self.next_u64() >> 40) as f32 / (1u64 << 24) as f32
    }
    pub fn chance(&mut self, p: f32) -> bool {
        self.unit() < p
    }
    /// Uniform integer in `[0, n)`; returns 0 when `n == 0`.
    pub fn below(&mut self, n: usize) -> usize {
        if n == 0 { 0 } else { (self.next_u64() % n as u64) as usize }
    }
    /// Uniform integer in `[lo, hi]`.
    pub fn range(&mut self, lo: i32, hi: i32) -> i32 {
        lo + self.below((hi - lo + 1).max(1) as usize) as i32
    }
    pub fn pick<'a, T>(&mut self, items: &'a [T]) -> &'a T {
        &items[self.below(items.len())]
    }
}
