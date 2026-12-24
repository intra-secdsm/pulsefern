//! Headless rendering, benchmarking and acceptance checks, using the same
//! engine as live playback.
mod args;
mod bench;
mod fixtures;
mod host;
mod trace;
mod verify;

use args::Args;
use pf_engine::{RenderOptions, music_frames, render};
use pf_project::{WavFormat, write_wav};
use serde_json::Value;
use std::fmt::Write as _;
use std::path::Path;
use std::process::ExitCode;

#[global_allocator]
static ALLOC: pf_rtcheck::CheckedAlloc = pf_rtcheck::CheckedAlloc;

const USAGE: &str = "\
Usage: render_cli <command> [options]

  render --project <file> --output <wav>
         [--sample-rate 48000] [--seed N] [--bits 24|16] [--tail 2] [--trace <csv>]
      Render the song, or eight bars of the first scene when there is no song.

  benchmark --fixture <reference|timing|full-load|digital|file> --json <file>
         [--sample-rate 48000] [--block-size 128] [--seed N] [--runs 5] [--seconds S]
      Time the engine's callback. --seconds loops the fixture to a set length.

  trace --fixture <name|file> --json <file> [--sample-rate 48000] [--block-size 128]
      List every scheduled event with its sample position.

  verify --json <file>
      Run acceptance checks T02, T03, T04, T05 and T12.

  make-fixtures [--output <folder>]
      Regenerate the fixture files.

Exit status: 0 success, 1 failure, 2 wrong usage.
";

/// A mistake in the command line, as opposed to a failure while working.
struct Usage(String);
enum Failure {
    Usage(String),
    Work(String),
}
impl From<Usage> for Failure {
    fn from(u: Usage) -> Self {
        Self::Usage(u.0)
    }
}
impl From<String> for Failure {
    fn from(s: String) -> Self {
        Self::Work(s)
    }
}
impl From<pf_project::ProjectError> for Failure {
    fn from(e: pf_project::ProjectError) -> Self {
        Self::Work(e.to_string())
    }
}

fn main() -> ExitCode {
    let mut raw = std::env::args().skip(1);
    let command = raw.next().unwrap_or_default();
    let result = match &*command {
        "render" => cmd_render(raw),
        "benchmark" => cmd_benchmark(raw),
        "trace" => cmd_trace(raw),
        "verify" => cmd_verify(raw),
        "make-fixtures" => cmd_make_fixtures(raw),
        "help" | "--help" | "-h" => {
            print!("{USAGE}");
            Ok(())
        }
        "" => Err(Failure::Usage("no command given".into())),
        c => Err(Failure::Usage(format!("unknown command \"{c}\""))),
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(Failure::Work(e)) => {
            eprintln!("error: {e}");
            ExitCode::FAILURE
        }
        Err(Failure::Usage(e)) => {
            eprintln!("error: {e}\n\n{USAGE}");
            ExitCode::from(2)
        }
    }
}

fn options(raw: impl Iterator<Item = String>, known: &[&str]) -> Result<Args, Usage> {
    Args::parse(raw, known).map_err(Usage)
}

fn rate(a: &Args) -> Result<u32, Usage> {
    Ok(a.number("sample-rate", 8_000, 192_000).map_err(Usage)?.unwrap_or(48_000))
}

fn write_text(path: &str, text: &str) -> Result<(), String> {
    std::fs::write(path, text).map_err(|e| format!("could not write \"{path}\": {e}"))
}

fn write_json(path: &str, v: &Value) -> Result<(), String> {
    write_text(path, &format!("{v:#}\n"))
}

fn cmd_render(raw: impl Iterator<Item = String>) -> Result<(), Failure> {
    let a = options(raw, &["project", "output", "sample-rate", "seed", "bits", "tail", "trace"])?;
    let (project, output) = (a.need("project").map_err(Usage)?, a.need("output").map_err(Usage)?);
    let format = match a.get("bits") {
        None | Some("24") => WavFormat::Pcm24,
        Some("16") => WavFormat::Pcm16,
        Some(b) => return Err(Usage(format!("--bits must be 16 or 24, not \"{b}\"")).into()),
    };
    let tail = a.number("tail", 0.0f32, 600.0).map_err(Usage)?.unwrap_or(2.0);
    let o = RenderOptions { rate: rate(&a)?, tail_seconds: tail, ..Default::default() };
    let seed = a.number("seed", 0u64, u64::MAX).map_err(Usage)?;

    let loaded = pf_project::load(Path::new(project))?;
    loaded.warnings.iter().for_each(|w| eprintln!("warning: {w}"));
    let mut p = loaded.project;
    p.seed = seed.unwrap_or(p.seed);
    // The renderer reserves its output up front, so an absurdly long song has
    // to be refused before it starts.
    let frames = music_frames(&p, &o) + (tail as f64 * o.rate as f64) as u64;
    if frames * 2 * (format.bits() as u64 / 8) > u32::MAX as u64 - 100 {
        let hours = frames as f64 / o.rate as f64 / 3_600.0;
        return Err(Failure::Work(format!("the song lasts {hours:.1} hours, which does not fit in a WAV file")));
    }
    let r = render(&p, &o, |_| true).ok_or("rendering stopped early".to_string())?;
    let dither = format == WavFormat::Pcm16;
    let report = write_wav(Path::new(output), &r.frames, r.rate, format, dither)?;
    if let Some(path) = a.get("trace") {
        let mut csv = String::from("sample,seconds,track,id,event,pitch,velocity\n");
        for t in &r.trace {
            let time = t.sample as f64 / r.rate as f64;
            let _ = match t.on {
                Some((pitch, vel)) => {
                    writeln!(csv, "{},{time:.6},{},{},on,{pitch},{vel}", t.sample, t.track, t.id)
                }
                None => writeln!(csv, "{},{time:.6},{},{},off,,", t.sample, t.track, t.id),
            };
        }
        write_text(path, &csv)?;
    }
    println!(
        "{output}: {:.2} s, {} Hz, {}-bit stereo, peak {:.1} dBFS, {} events",
        r.frames.len() as f64 / r.rate as f64,
        r.rate,
        format.bits(),
        20.0 * report.peak.max(1e-10).log10(),
        r.trace.len(),
    );
    if report.clipped > 0 {
        eprintln!("warning: {} samples exceeded full scale and were clipped; lower the master volume", report.clipped);
    }
    if r.dropped + r.faults > 0 {
        return Err(Failure::Work(format!("{} notes were dropped and {} channels reset", r.dropped, r.faults)));
    }
    Ok(())
}

fn cmd_benchmark(raw: impl Iterator<Item = String>) -> Result<(), Failure> {
    let a = options(raw, &["fixture", "sample-rate", "block-size", "seed", "json", "runs", "seconds"])?;
    let (which, json) = (a.need("fixture").map_err(Usage)?, a.need("json").map_err(Usage)?);
    let c = bench::Config {
        rate: rate(&a)?,
        block: a.number("block-size", 16, 8_192).map_err(Usage)?.unwrap_or(128),
        runs: a.number("runs", 3, 100).map_err(Usage)?.unwrap_or(5),
        seconds: a.number("seconds", 1.0, 3_600.0).map_err(Usage)?,
    };
    let seed = a.number("seed", 0u64, u64::MAX).map_err(Usage)?;
    let mut f = fixtures::open(which)?;
    f.project.seed = seed.unwrap_or(f.project.seed);
    if cfg!(debug_assertions) {
        eprintln!("warning: this is a debug build; its timings say nothing about real performance");
    }
    let v = bench::benchmark(&f, &c);
    write_json(json, &v)?;
    println!("{}", bench::summary(&v));
    Ok(())
}

fn cmd_trace(raw: impl Iterator<Item = String>) -> Result<(), Failure> {
    let a = options(raw, &["fixture", "sample-rate", "block-size", "json"])?;
    let (which, json) = (a.need("fixture").map_err(Usage)?, a.need("json").map_err(Usage)?);
    let block = a.number("block-size", 1, 8_192).map_err(Usage)?.unwrap_or(128);
    let rate = rate(&a)?;
    let f = fixtures::open(which)?;
    let v = trace::report(&f.project, f.identity, rate, block);
    write_json(json, &v)?;
    println!("{json}: {} events", v["events"].as_array().map_or(0, Vec::len));
    Ok(())
}

fn cmd_verify(raw: impl Iterator<Item = String>) -> Result<(), Failure> {
    let a = options(raw, &["json"])?;
    let json = a.need("json").map_err(Usage)?;
    let (report, ok) = verify::verify();
    write_json(json, &report)?;
    if ok { Ok(()) } else { Err(Failure::Work("at least one check failed".into())) }
}

fn cmd_make_fixtures(raw: impl Iterator<Item = String>) -> Result<(), Failure> {
    let a = options(raw, &["output"])?;
    let dir = a.path("output").or_else(fixtures::folder).unwrap_or_else(|| "fixtures".into());
    fixtures::write_all(&dir)?;
    println!("{}: fixtures version {} written", dir.display(), fixtures::VERSION);
    Ok(())
}
