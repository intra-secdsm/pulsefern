use pf_model::{MAX_TRACKS, NUM_RETURNS};
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering::Relaxed};

/// An `f32` shared through its bit pattern.
#[derive(Default)]
pub struct AtomicF32(AtomicU32);

impl AtomicF32 {
    pub fn get(&self) -> f32 {
        f32::from_bits(self.0.load(Relaxed))
    }
    pub fn set(&self, v: f32) {
        self.0.store(v.to_bits(), Relaxed);
    }
}

#[derive(Default)]
pub struct Meter {
    pub l: AtomicF32,
    pub r: AtomicF32,
}

/// Lossy one-way state for display. Written by the audio thread, never waited on.
#[derive(Default)]
pub struct Telemetry {
    pub playing: AtomicBool,
    pub counting_in: AtomicBool,
    pub song_mode: AtomicBool,
    pub tick: AtomicU64,
    pub scene: AtomicU32,
    /// Queued scene plus one; zero when none is waiting.
    pub pending: AtomicU32,
    /// Tick within the pattern each track is playing.
    pub track_tick: [AtomicU32; MAX_TRACKS],
    pub tracks: [Meter; MAX_TRACKS],
    pub returns: [Meter; NUM_RETURNS],
    pub master: Meter,
    /// Latched when the output exceeds full scale; cleared by the interface.
    pub clipped: AtomicBool,
    pub reduction: AtomicF32,
    pub voices: AtomicU32,
    /// Note triggers discarded because a bounded buffer was full.
    pub dropped: AtomicU64,
    /// Channels reset after producing a non-finite value.
    pub faults: AtomicU64,
}
