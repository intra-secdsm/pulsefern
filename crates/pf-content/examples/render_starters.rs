//! Writes one WAV per starter, plus the demo, for listening:
//! `cargo run --release -p pf-content --example render_starters -- <dir> [full]`
//! By default four bars of every scene are played in turn; `full` renders the
//! arranged song.
use pf_engine::{RenderOptions, render};
use pf_model::{Genre, Project, Section, SectionId, SectionKind};
use std::fs::File;
use std::io::{self, BufWriter, Write};
use std::path::{Path, PathBuf};

fn wav(path: &Path, rate: u32, frames: &[[f32; 2]]) -> io::Result<()> {
    let mut f = BufWriter::new(File::create(path)?);
    let bytes = frames.len() as u32 * 4;
    f.write_all(b"RIFF")?;
    f.write_all(&(36 + bytes).to_le_bytes())?;
    f.write_all(b"WAVEfmt \x10\0\0\0\x01\0\x02\0")?;
    f.write_all(&rate.to_le_bytes())?;
    f.write_all(&(rate * 4).to_le_bytes())?;
    f.write_all(b"\x04\0\x10\0data")?;
    f.write_all(&bytes.to_le_bytes())?;
    for x in frames.iter().flatten() {
        f.write_all(&((x.clamp(-1.0, 1.0) * 32767.0).round() as i16).to_le_bytes())?;
    }
    f.flush()
}

fn preview(mut p: Project) -> Project {
    p.song.clear();
    for i in 0..p.scenes.len() {
        let id = SectionId(p.fresh());
        p.song.push(Section { id, scene: p.scenes[i].id, kind: SectionKind::Main, bars: 4, repeats: 1 });
    }
    p
}

fn main() -> io::Result<()> {
    let mut args = std::env::args().skip(1);
    let Some(dir) = args.next().map(PathBuf::from) else {
        eprintln!("usage: render_starters <dir> [full]");
        std::process::exit(2);
    };
    let full = args.next().is_some_and(|a| a == "full");
    std::fs::create_dir_all(&dir)?;
    let demo = ("Demo", pf_content::demo as fn() -> Project);
    let write = |name: &str, p: Project| {
        let p = if full { p } else { preview(p) };
        let Some(r) = render(&p, &RenderOptions::default(), |_| true) else { return Ok(()) };
        let file = dir.join(format!("{} - {}.wav", name.replace(" / ", " "), p.name));
        println!("{}", file.display());
        wav(&file, r.rate, &r.frames)
    };
    let write = &write;
    std::thread::scope(|s| {
        let threads: Vec<_> = Genre::ALL
            .iter()
            .map(|g| s.spawn(move || write(g.name(), pf_content::starter(*g))))
            .chain([s.spawn(move || write(demo.0, demo.1()))])
            .collect();
        threads.into_iter().try_for_each(|t| t.join().expect("render thread"))
    })
}
