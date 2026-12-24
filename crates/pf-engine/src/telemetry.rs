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
    pub scope: Scope,
    pub midi: crate::MidiStatus,
}

/// Frames the display can look back on.
pub const SCOPE_FRAMES: usize = 8192;

/// The latest output for the oscilloscope and spectrum. The audio thread only
/// stores numbers, and only while a display asks for them; the display does
/// all the work. Reading while it is written may mix two moments, which on a
/// picture redrawn thirty times a second cannot be seen.
pub struct Scope {
    pub wanted: AtomicBool,
    at: AtomicU32,
    /// Sample rate of the stored frames, after decimation.
    rate: AtomicU32,
    data: Box<[[AtomicF32; 2]]>,
}

impl Default for Scope {
    fn default() -> Self {
        Self {
            wanted: AtomicBool::new(false),
            at: AtomicU32::new(0),
            rate: AtomicU32::new(48_000),
            data: (0..SCOPE_FRAMES).map(|_| Default::default()).collect(),
        }
    }
}

impl Scope {
    pub fn rate(&self) -> u32 {
        self.rate.load(Relaxed)
    }
    /// Averages neighbours so that no more than 48 000 frames a second arrive.
    pub(crate) fn feed(&self, l: &[f32], r: &[f32], rate: u32) {
        let every = if rate > 96_000 {
            4
        } else if rate > 48_000 {
            2
        } else {
            1
        };
        self.rate.store(rate / every as u32, Relaxed);
        let mut at = self.at.load(Relaxed) as usize;
        for (l, r) in l.chunks(every).zip(r.chunks(every)) {
            let mean = |x: &[f32]| x.iter().sum::<f32>() / x.len() as f32;
            let slot = &self.data[at % SCOPE_FRAMES];
            slot[0].set(mean(l));
            slot[1].set(mean(r));
            at = (at + 1) % SCOPE_FRAMES;
        }
        self.at.store(at as u32, Relaxed);
    }
    /// Copy the latest frames, oldest first.
    pub fn latest(&self, out: &mut [[f32; 2]]) {
        let end = self.at.load(Relaxed) as usize + SCOPE_FRAMES;
        let n = out.len().min(SCOPE_FRAMES);
        for (k, o) in out.iter_mut().enumerate().take(n) {
            let s = &self.data[(end - n + k) % SCOPE_FRAMES];
            *o = [s[0].get(), s[1].get()];
        }
    }
}
