use crate::fixtures::Chosen;
use crate::host;
use pf_engine::*;
use pf_model::Project;
use pf_rtcheck::{section, violations};
use serde_json::{Value, json};
use std::sync::atomic::Ordering::Relaxed;
use std::time::Instant;

pub struct Config {
    pub rate: u32,
    pub block: usize,
    pub runs: usize,
    /// Length of each run; the project loops to fill it. `None` plays it once.
    pub seconds: Option<f64>,
}

#[derive(Default)]
struct Run {
    render_seconds: f64,
    cpu_seconds: Option<f64>,
    heap_operations: u64,
    peak_voices: u32,
    dropped: u64,
    faults: u64,
    /// Notes or voices still active five seconds after stopping.
    stuck: usize,
}

/// Play `callbacks` blocks as an audio device would ask for them, noting the
/// duration of each in nanoseconds.
fn run(p: &Project, c: &Config, callbacks: usize, times: &mut Vec<u64>) -> Run {
    let (mut e, mut remote) = Engine::new(p, c.rate);
    let mut buf = vec![0.0f32; c.block * 2];
    let end = e.song().song_len();
    let mut send = |c| assert!(remote.commands.push(c).is_ok(), "the queue starts empty");
    if end > 0 {
        send(Command::SetMode(Mode::Song));
        send(Command::Loop(Some((0, end))));
    }
    send(Command::Play { tick: 0, count_in: 0 });
    times.reserve(callbacks);
    let mut r = Run::default();
    let (heap, cpu, start) = (violations(), host::cpu_seconds(), Instant::now());
    for _ in 0..callbacks {
        let t = Instant::now();
        section(|| e.process(&mut buf));
        times.push(t.elapsed().as_nanos() as u64);
        std::hint::black_box(&mut buf);
        r.peak_voices = r.peak_voices.max(e.telemetry.voices.load(Relaxed));
    }
    r.render_seconds = start.elapsed().as_secs_f64();
    r.cpu_seconds = host::cpu_seconds().zip(cpu).map(|(b, a)| b - a);
    r.heap_operations = violations() - heap;
    r.dropped = e.telemetry.dropped.load(Relaxed);
    r.faults = e.telemetry.faults.load(Relaxed);
    e.handle(Command::Stop);
    for _ in 0..(5 * c.rate as usize).div_ceil(c.block) {
        e.process(&mut buf);
    }
    r.stuck = e.active_voices() + e.seq.active_notes();
    r
}

/// Median, smallest and largest of a non-empty list.
fn spread(mut v: Vec<f64>) -> Value {
    v.sort_by(f64::total_cmp);
    let mid = v.len() / 2;
    let median = if v.len() % 2 == 1 { v[mid] } else { (v[mid - 1] + v[mid]) / 2.0 };
    json!({ "median": median, "min": v[0], "max": v[v.len() - 1] })
}

pub fn benchmark(fixture: &Chosen, c: &Config) -> Value {
    let p = &fixture.project;
    let whole = music_frames(p, &RenderOptions { rate: c.rate, ..Default::default() });
    let frames = c.seconds.map_or(whole, |s| (s * c.rate as f64) as u64);
    let callbacks = (frames as usize).div_ceil(c.block);
    let audio = (callbacks * c.block) as f64 / c.rate as f64;
    // Caches, branch predictors and clock speed settle during a discarded run.
    run(p, c, callbacks.min(c.rate as usize * 10 / c.block), &mut vec![]);
    let mut times = Vec::with_capacity(callbacks * c.runs);
    let runs: Vec<Run> = (0..c.runs).map(|_| run(p, c, callbacks, &mut times)).collect();
    times.sort_unstable();

    let budget = c.block as f64 / c.rate as f64;
    let us = |q: f64| times[((q * times.len() as f64).ceil() as usize).clamp(1, times.len()) - 1] as f64 / 1e3;
    let missed = times.iter().filter(|t| **t as f64 * 1e-9 > budget).count();
    let cpu: Option<f64> = runs.iter().map(|r| r.cpu_seconds).sum();
    json!({
        "kind": "headless throughput; no audio device or driver is involved",
        "host": host::describe(),
        "fixture": fixture.identity,
        "config": {
            "sample_rate": c.rate, "block_size": c.block, "seed": p.seed, "runs": c.runs,
            "audio_seconds_per_run": audio, "tracks": p.tracks.len(),
        },
        "render_seconds": spread(runs.iter().map(|r| r.render_seconds).collect()),
        "real_time_factor": spread(runs.iter().map(|r| audio / r.render_seconds).collect()),
        "callback": {
            "count": times.len(),
            "budget_us": budget * 1e6,
            "p50_us": us(0.5), "p95_us": us(0.95), "p99_us": us(0.99), "max_us": us(1.0),
            "p99_load_percent": us(0.99) / (budget * 1e4),
            "missed_deadlines": missed,
            "heap_operations": runs.iter().map(|r| r.heap_operations).sum::<u64>(),
        },
        "peak_voices": runs.iter().map(|r| r.peak_voices).max(),
        "dropped_events": runs.iter().map(|r| r.dropped).sum::<u64>(),
        "non_finite_resets": runs.iter().map(|r| r.faults).sum::<u64>(),
        "stuck_after_stop": runs.iter().map(|r| r.stuck).max(),
        "cpu_seconds": cpu,
        "cpu_percent_of_real_time": cpu.map(|s| 100.0 * s / (audio * c.runs as f64)),
        "rss_bytes": host::memory("VmRSS"),
        "peak_rss_bytes": host::memory("VmHWM"),
    })
}

/// The figures people look for first.
pub fn summary(v: &Value) -> String {
    let n = |p: &str| v.pointer(p).and_then(Value::as_f64).unwrap_or(f64::NAN);
    let c = "/callback";
    format!(
        "{}: {} runs of {:.0} s at {} Hz, blocks of {}, {} build\n\
         real-time factor  {:.1}x (range {:.1} to {:.1})\n\
         callback          p50 {:.1}  p95 {:.1}  p99 {:.1}  max {:.1} us of {:.1} us\n\
         missed deadlines  {}, heap operations {}, dropped events {}\n\
         peak voices       {}, stuck after stop {}",
        v["fixture"]["name"].as_str().unwrap_or_default(),
        v["config"]["runs"],
        n("/config/audio_seconds_per_run"),
        v["config"]["sample_rate"],
        v["config"]["block_size"],
        v["host"]["build"].as_str().unwrap_or_default(),
        n("/real_time_factor/median"),
        n("/real_time_factor/min"),
        n("/real_time_factor/max"),
        n(&format!("{c}/p50_us")),
        n(&format!("{c}/p95_us")),
        n(&format!("{c}/p99_us")),
        n(&format!("{c}/max_us")),
        n(&format!("{c}/budget_us")),
        v["callback"]["missed_deadlines"],
        v["callback"]["heap_operations"],
        v["dropped_events"],
        v["peak_voices"],
        v["stuck_after_stop"],
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn heap_use_would_be_noticed() {
        let before = violations();
        section(|| drop(std::hint::black_box(vec![0u8; 64])));
        assert_eq!(violations() - before, 2, "the counting allocator is not installed");
    }

    #[test]
    fn medians() {
        assert_eq!(spread(vec![3.0, 1.0, 2.0]), json!({ "median": 2.0, "min": 1.0, "max": 3.0 }));
        assert_eq!(spread(vec![4.0, 1.0, 2.0, 3.0])["median"], 2.5);
    }
}
