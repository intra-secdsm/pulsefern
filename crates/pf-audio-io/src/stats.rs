use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering::Relaxed};
use std::time::Duration;

/// Histogram resolution: 0.5 % of the callback's time budget per bin.
const BINS: usize = 400;
const PER_BIN: f64 = 0.005;

/// Lock-free callback measurements.
pub struct Stats {
    callbacks: AtomicU64,
    late: AtomicU64,
    xruns: AtomicU64,
    errors: AtomicU64,
    realtime_denied: AtomicBool,
    min_frames: AtomicU32,
    max_frames: AtomicU32,
    /// Running average of the frames per callback, as the bits of an `f32`.
    typical: AtomicU32,
    max_ns: AtomicU64,
    bins: [AtomicU32; BINS],
    monitor: AtomicU32,
}

impl Default for Stats {
    fn default() -> Self {
        Self {
            callbacks: AtomicU64::new(0),
            late: AtomicU64::new(0),
            xruns: AtomicU64::new(0),
            errors: AtomicU64::new(0),
            realtime_denied: AtomicBool::new(false),
            min_frames: AtomicU32::new(u32::MAX),
            max_frames: AtomicU32::new(0),
            typical: AtomicU32::new(0),
            max_ns: AtomicU64::new(0),
            bins: std::array::from_fn(|_| AtomicU32::new(0)),
            monitor: AtomicU32::new(1f32.to_bits()),
        }
    }
}

/// Durations are shares of the time budget, 1.0 being the whole buffer period.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Report {
    pub callbacks: u64,
    pub min_frames: u32,
    pub max_frames: u32,
    pub p50: f64,
    pub p95: f64,
    pub p99: f64,
    pub max_micros: f64,
    pub missed_deadlines: u64,
    /// Under-runs reported by the system; not every system reports them.
    pub xruns: u64,
    pub errors: u64,
    pub realtime_denied: bool,
}

impl Stats {
    pub(crate) fn record(&self, frames: u32, rate: u32, took: Duration) {
        if frames == 0 {
            return;
        }
        let load = took.as_secs_f64() * rate as f64 / frames as f64;
        self.callbacks.fetch_add(1, Relaxed);
        self.min_frames.fetch_min(frames, Relaxed);
        self.max_frames.fetch_max(frames, Relaxed);
        let usual = f32::from_bits(self.typical.load(Relaxed));
        let usual = if usual == 0.0 { frames as f32 } else { usual + (frames as f32 - usual) * 0.02 };
        self.typical.store(usual.to_bits(), Relaxed);
        self.max_ns.fetch_max(took.as_nanos() as u64, Relaxed);
        self.bins[((load / PER_BIN) as usize).min(BINS - 1)].fetch_add(1, Relaxed);
        if load > 1.0 {
            self.late.fetch_add(1, Relaxed);
        }
    }
    pub(crate) fn xrun(&self) {
        self.xruns.fetch_add(1, Relaxed);
    }
    pub(crate) fn other_error(&self) {
        self.errors.fetch_add(1, Relaxed);
    }
    pub(crate) fn deny_realtime(&self) {
        self.realtime_denied.store(true, Relaxed);
    }
    pub(crate) fn monitor(&self) -> f32 {
        f32::from_bits(self.monitor.load(Relaxed))
    }
    /// Frames per callback lately; some systems vary them.
    pub fn typical_frames(&self) -> f32 {
        f32::from_bits(self.typical.load(Relaxed))
    }
    /// Listening level, applied after the mix and never part of an export.
    pub fn set_monitor(&self, gain: f32) {
        self.monitor.store(gain.clamp(0.0, 1.0).to_bits(), Relaxed);
    }

    pub fn report(&self) -> Report {
        let bins: Vec<u64> = self.bins.iter().map(|b| b.load(Relaxed) as u64).collect();
        let total: u64 = bins.iter().sum();
        let pct = |q: f64| {
            let want = (total as f64 * q).ceil() as u64;
            let mut seen = 0;
            let i = bins.iter().position(|b| {
                seen += b;
                seen >= want.max(1)
            });
            i.map_or(0.0, |i| (i + 1) as f64 * PER_BIN)
        };
        let max = self.max_frames.load(Relaxed);
        Report {
            callbacks: self.callbacks.load(Relaxed),
            min_frames: self.min_frames.load(Relaxed).min(max),
            max_frames: max,
            p50: pct(0.5),
            p95: pct(0.95),
            p99: pct(0.99),
            max_micros: self.max_ns.load(Relaxed) as f64 / 1e3,
            missed_deadlines: self.late.load(Relaxed),
            xruns: self.xruns.load(Relaxed),
            errors: self.errors.load(Relaxed),
            realtime_denied: self.realtime_denied.load(Relaxed),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn percentiles_and_deadlines() {
        let s = Stats::default();
        for i in 0..100 {
            // 128 frames at 48 kHz allow 2667 us.
            s.record(128, 48_000, Duration::from_micros(if i == 99 { 3_000 } else { 267 }));
        }
        let r = s.report();
        assert_eq!((r.callbacks, r.missed_deadlines, r.max_frames), (100, 1, 128));
        assert!((r.p50 - 0.105).abs() < 0.006 && r.p99 < 0.2 && r.max_micros == 3_000.0);
    }
}
