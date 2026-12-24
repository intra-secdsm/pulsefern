//! Headless rendering, benchmarking and acceptance checks, using the same
//! engine as live playback.
mod args;
mod bench;
mod fixtures;
mod host;
mod trace;
mod verify;

use args::Args;
use pf_engine::{RenderOptions, music_frames};
use pf_export::{Done, Extras, write_mix, write_stems};
use pf_model::{Instrument, Project};
use pf_project::{MidiScope, WavFormat, open_midi, save_midi};
use serde_json::Value;
use std::fmt::Write as _;
use std::path::Path;
use std::process::ExitCode;

#[global_allocator]
static ALLOC: pf_rtcheck::CheckedAlloc = pf_rtcheck::CheckedAlloc;

const USAGE: &str = "\
Usage: render_cli <command> [options]

  render --project <file> --output <wav>
         [--sample-rate 48000] [--seed N] [--bits 24|16|32] [--tail 2] [--trace <csv>]
         [--from-bar 1] [--bars N]
      Render the song, or eight bars of the first scene when there is no song.
      --from-bar and --bars choose a part of the song. 32 bits are floating point.

  stems --project <file> --output <folder>
         [--sample-rate 48000] [--seed N] [--bits 24|16|32] [--tail 2]
         [--from-bar 1] [--bars N] [--returns yes|no] [--mix yes|no]
      Write every audible track to its own file in a new folder inside <folder>.
      Tracks are taken after their effects, EQ, fader and pan.

  midi-export --project <file> --output <mid> [--swing yes|no]
      Write the song's notes as a standard MIDI file and list what it leaves out.

  midi-import --input <mid> --output <file>
      Turn a standard MIDI file into a project with plain sounds.

  benchmark --fixture <reference|timing|full-load|digital|file> --json <file>
         [--sample-rate 48000] [--block-size 128] [--seed N] [--runs 5] [--seconds S]
      Time the engine's callback. --seconds loops the fixture to a set length.

  trace --fixture <name|file> --json <file> [--sample-rate 48000] [--block-size 128]
      List every scheduled event with its sample position.

  verify --json <file>
      Run acceptance checks T02, T03, T04, T05, T12 and T16.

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
        "stems" => cmd_stems(raw),
        "midi-export" => cmd_midi_export(raw),
        "midi-import" => cmd_midi_import(raw),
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

/// Options shared by everything that renders a project.
const RENDERING: [&str; 8] = ["project", "output", "sample-rate", "seed", "bits", "tail", "from-bar", "bars"];

struct Job {
    project: Project,
    options: RenderOptions,
    format: WavFormat,
}

fn open(path: &str) -> Result<Project, Failure> {
    let loaded = pf_project::load(Path::new(path))?;
    loaded.warnings.iter().for_each(|w| eprintln!("warning: {w}"));
    Ok(loaded.project)
}

fn yes(a: &Args, name: &str, default: bool) -> Result<bool, Usage> {
    match a.get(name) {
        None => Ok(default),
        Some("yes") => Ok(true),
        Some("no") => Ok(false),
        Some(x) => Err(Usage(format!("--{name} must be yes or no, not \"{x}\""))),
    }
}

fn job(a: &Args) -> Result<Job, Failure> {
    let format = match a.get("bits") {
        None | Some("24") => WavFormat::Pcm24,
        Some("16") => WavFormat::Pcm16,
        Some("32") => WavFormat::Float,
        Some(b) => return Err(Usage(format!("--bits must be 16, 24 or 32, not \"{b}\"")).into()),
    };
    let tail = a.number("tail", 0.0f32, 600.0).map_err(Usage)?.unwrap_or(2.0);
    let from = a.number("from-bar", 1u32, 1 << 24).map_err(Usage)?;
    let bars = a.number("bars", 1u32, 1 << 24).map_err(Usage)?;
    let seed = a.number("seed", 0u64, u64::MAX).map_err(Usage)?;
    let mut o = RenderOptions { rate: rate(a)?, tail_seconds: tail, ..Default::default() };
    let mut project = open(a.need("project").map_err(Usage)?)?;
    project.seed = seed.unwrap_or(project.seed);
    if from.is_some() || bars.is_some() {
        let first = from.unwrap_or(1) - 1;
        if project.song.is_empty() {
            return Err(Failure::Work("the project has no song to take a part of".into()));
        }
        if first >= project.song_bars() {
            return Err(Failure::Work(format!("the song has only {} bars", project.song_bars())));
        }
        o.part = Some((first, bars.unwrap_or(u32::MAX)));
    }
    // An absurdly long song has to be refused before it starts.
    let frames = music_frames(&project, &o) + (tail as f64 * o.rate as f64) as u64;
    if frames > format.max_frames() {
        let hours = frames as f64 / o.rate as f64 / 3_600.0;
        return Err(Failure::Work(format!("the song lasts {hours:.1} hours, which does not fit in a WAV file")));
    }
    Ok(Job { project, options: o, format })
}

fn cmd_stems(raw: impl Iterator<Item = String>) -> Result<(), Failure> {
    let known: Vec<&str> = RENDERING.into_iter().chain(["returns", "mix"]).collect();
    let a = options(raw, &known)?;
    let output = a.need("output").map_err(Usage)?;
    let extras = Extras { returns: yes(&a, "returns", true)?, mix: yes(&a, "mix", true)? };
    let j = job(&a)?;
    let (folder, done) = write_stems(&j.project, &j.options, j.format, extras, Path::new(output), |_| true)?;
    for f in &done.files {
        let name = f.path.file_name().unwrap_or_default().to_string_lossy();
        println!("{name}: peak {:.1} dBFS", 20.0 * f.report.peak.max(1e-10).log10());
    }
    println!("{}: {} files of {:.2} s, {} Hz", folder.display(), done.files.len(), done.seconds(), done.rate);
    finish(&done)
}

/// Print warnings; lost notes and reset channels count as failure.
fn finish(d: &Done) -> Result<(), Failure> {
    d.warnings().iter().for_each(|w| eprintln!("warning: {w}"));
    let s = &d.summary;
    if s.dropped + s.faults > 0 {
        return Err(Failure::Work(format!("{} notes were dropped and {} channels reset", s.dropped, s.faults)));
    }
    Ok(())
}

fn cmd_midi_export(raw: impl Iterator<Item = String>) -> Result<(), Failure> {
    let a = options(raw, &["project", "output", "swing"])?;
    let (project, output) = (a.need("project").map_err(Usage)?, a.need("output").map_err(Usage)?);
    let swing = yes(&a, "swing", true)?;
    let p = open(project)?;
    let scope = if p.song.is_empty() { MidiScope::Scene(p.scenes[0].id) } else { MidiScope::Song };
    let m = save_midi(&p, scope, swing, Path::new(output))?;
    println!("{output}: {} notes, {} bytes", m.notes, m.bytes.len());
    println!("Not stored in the file:");
    m.lost.iter().for_each(|l| println!("  {l}"));
    Ok(())
}

fn cmd_midi_import(raw: impl Iterator<Item = String>) -> Result<(), Failure> {
    let a = options(raw, &["input", "output"])?;
    let (input, output) = (a.need("input").map_err(Usage)?, a.need("output").map_err(Usage)?);
    let (p, lost) = open_midi(Path::new(input))?.to_project(|_, k| Instrument::new(k));
    pf_project::save(&p, Path::new(output))?;
    let notes: usize = p.tracks.iter().flat_map(|t| &t.patterns).map(|x| x.notes.len()).sum();
    println!("{output}: {} tracks, {} scenes, {} bars, {notes} notes", p.tracks.len(), p.scenes.len(), p.song_bars());
    if !lost.is_empty() {
        println!("Not taken over:");
        lost.iter().for_each(|l| println!("  {l}"));
    }
    Ok(())
}

fn cmd_render(raw: impl Iterator<Item = String>) -> Result<(), Failure> {
    let known: Vec<&str> = RENDERING.into_iter().chain(["trace"]).collect();
    let a = options(raw, &known)?;
    let output = a.need("output").map_err(Usage)?;
    let j = job(&a)?;
    let done = write_mix(&j.project, &j.options, j.format, Path::new(output), |_| true)?;
    if let Some(path) = a.get("trace") {
        let mut csv = String::from("sample,seconds,track,id,event,pitch,velocity\n");
        for t in &done.summary.trace {
            let time = t.sample as f64 / done.rate as f64;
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
        done.seconds(),
        done.rate,
        j.format.bits(),
        20.0 * done.files[0].report.peak.max(1e-10).log10(),
        done.summary.trace.len(),
    );
    finish(&done)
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
