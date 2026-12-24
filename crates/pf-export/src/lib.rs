//! Writing audio to disk: the finished mix, or every channel by itself. The
//! interface and the command line both use this, so they give equal files.
use pf_engine::{RenderOptions, StemPart, Summary, music_frames, render, render_stems};
use pf_model::*;
use pf_project::{ProjectError, WavFormat, WavReport, WavWriter, write_wav};
use std::path::{Path, PathBuf};

/// A mix is held in memory while it is made; at 48 kHz this is two hours.
pub const MAX_FRAMES: u64 = 48_000 * 3600 * 2;

/// A finished file.
#[derive(Clone, Debug)]
pub struct Written {
    pub path: PathBuf,
    pub report: WavReport,
}

/// Outcome of an export.
#[derive(Clone, Debug)]
pub struct Done {
    pub files: Vec<Written>,
    pub rate: u32,
    pub summary: Summary,
}

impl Done {
    pub fn seconds(&self) -> f64 {
        self.summary.total_frames as f64 / self.rate as f64
    }
    /// Anything the user should know, in full sentences.
    pub fn warnings(&self) -> Vec<String> {
        let mut out = vec![];
        for f in self.files.iter().filter(|f| f.report.clipped > 0) {
            let name = f.path.file_name().unwrap_or_default().to_string_lossy();
            let over = 20.0 * f.report.peak.log10();
            out.push(format!(
                "{name} is {over:.1} dB too loud in {} samples and got clipped. Lower the volume or use 32-bit float.",
                f.report.clipped
            ));
        }
        if self.summary.dropped > 0 {
            out.push(format!("{} notes were dropped because the project is too dense.", self.summary.dropped));
        }
        if self.summary.faults > 0 {
            out.push(format!("{} channels were reset after producing invalid sound.", self.summary.faults));
        }
        out
    }
}

/// What a stem export contains besides the tracks.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Extras {
    pub returns: bool,
    /// The finished mix, after the master channel.
    pub mix: bool,
}

fn text(e: ProjectError) -> String {
    e.to_string()
}
const CANCELED: &str = "Export canceled.";

fn total(p: &Project, o: &RenderOptions) -> u64 {
    music_frames(p, o) + (o.tail_seconds.max(0.0) as f64 * o.rate as f64) as u64
}

/// Render the finished mix into one file.
pub fn write_mix(
    p: &Project,
    o: &RenderOptions,
    format: WavFormat,
    path: &Path,
    progress: impl FnMut(f32) -> bool,
) -> Result<Done, String> {
    if total(p, o) > MAX_FRAMES.min(format.max_frames()) {
        return Err("This is over an hour of audio. Export a shorter part.".into());
    }
    let r = render(p, o, progress).ok_or(CANCELED)?;
    let report = write_wav(path, &r.frames, o.rate, format, format == WavFormat::Pcm16).map_err(text)?;
    let summary = Summary {
        music_frames: r.music_frames,
        total_frames: r.frames.len() as u64,
        dropped: r.dropped,
        faults: r.faults,
        trace: r.trace,
    };
    Ok(Done { files: vec![Written { path: path.into(), report }], rate: o.rate, summary })
}

/// A name that every system accepts for a file.
pub fn file_name(name: &str) -> String {
    let safe = |c: char| if c.is_control() || "/\\:*?\"<>|".contains(c) { '_' } else { c };
    let s: String = name.chars().map(safe).take(60).collect();
    let s = s.trim().trim_matches('.').trim();
    if s.is_empty() { "Untitled".into() } else { s.into() }
}

/// Create a folder called `name`, or `name 2` and so on when that exists, so
/// that an export never mixes with or replaces an earlier one.
fn new_folder(parent: &Path, name: &str) -> Result<PathBuf, String> {
    for n in 1..1_000 {
        let path = parent.join(if n == 1 { name.to_string() } else { format!("{name} {n}") });
        match std::fs::create_dir(&path) {
            Ok(()) => return Ok(path),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
            Err(e) => return Err(format!("Could not create {}: {e}", path.display())),
        }
    }
    Err(format!("{} already holds too many exports.", parent.display()))
}

/// Which tracks can be heard: by mute and solo, and because some only play
/// external equipment.
pub fn audible(p: &Project) -> Vec<bool> {
    let solo = p.tracks.iter().any(|t| t.solo);
    p.tracks.iter().map(|t| !t.mute && (!solo || t.solo) && t.midi.is_none_or(|m| m.sound)).collect()
}

/// Write every audible track to its own file in a new folder inside `parent`.
/// All files start together and have the same length. Returns the folder too.
pub fn write_stems(
    p: &Project,
    o: &RenderOptions,
    format: WavFormat,
    extras: Extras,
    parent: &Path,
    progress: impl FnMut(f32) -> bool,
) -> Result<(PathBuf, Done), String> {
    if total(p, o) > format.max_frames() {
        return Err("The files would be larger than WAV allows. Export a shorter part.".into());
    }
    let heard = audible(p);
    if !extras.mix && !extras.returns && !heard.contains(&true) {
        return Err("There is no track to export.".into());
    }
    let folder = new_folder(parent, &format!("{} stems", file_name(&p.name)))?;
    let mut names: Vec<(Source, String)> = vec![];
    for (i, t) in p.tracks.iter().enumerate().filter(|t| heard[t.0]) {
        names.push((Source::Track(i), format!("{:02} {}.wav", i + 1, file_name(&t.name))));
    }
    if extras.returns {
        for (i, b) in p.returns.iter().enumerate() {
            names.push((Source::Return(i), format!("Return {} {}.wav", (b'A' + i as u8) as char, file_name(&b.name))));
        }
    }
    if extras.mix {
        names.push((Source::Mix, "Mix.wav".into()));
    }
    let result = stems_into(p, o, format, &folder, names, progress);
    if result.is_err() {
        // Unfinished files are gone by now and finished ones only exist after
        // a late failure, in which case the folder stays.
        let _ = std::fs::remove_dir(&folder);
    }
    result.map(|d| (folder, d))
}

#[derive(Clone, Copy)]
enum Source {
    Track(usize),
    Return(usize),
    Mix,
}

fn stems_into(
    p: &Project,
    o: &RenderOptions,
    format: WavFormat,
    folder: &Path,
    names: Vec<(Source, String)>,
    progress: impl FnMut(f32) -> bool,
) -> Result<Done, String> {
    let mut files = vec![];
    for (s, name) in names {
        let path = folder.join(name);
        let w = WavWriter::create(&path, o.rate, format, format == WavFormat::Pcm16).map_err(text)?;
        files.push((s, path, w));
    }
    let mut failed = None;
    let summary = render_stems(p, o, progress, |part: &StemPart| {
        for (s, _, w) in &mut files {
            let frames = match *s {
                Source::Track(i) => &part.tracks[i][..],
                Source::Return(i) => &part.returns[i][..],
                Source::Mix => part.mix,
            };
            if let Err(e) = w.write(frames) {
                failed = Some(text(e));
                return false;
            }
        }
        true
    });
    if let Some(e) = failed {
        return Err(e);
    }
    let summary = summary.ok_or(CANCELED)?;
    let mut out = vec![];
    for (_, path, w) in files {
        out.push(Written { path, report: w.finish().map_err(text)? });
    }
    Ok(Done { files: out, rate: o.rate, summary })
}
