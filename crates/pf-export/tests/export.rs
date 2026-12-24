//! Stem files: complete, aligned, and together equal to the mix (T16).
use pf_engine::RenderOptions;
use pf_export::*;
use pf_model::*;
use pf_project::{WavFormat, import_sample};
use std::path::{Path, PathBuf};

struct Dir(PathBuf);
impl Dir {
    fn new(name: &str) -> Self {
        let d = std::env::temp_dir().join(format!("pulsefern-export-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        Self(d)
    }
    fn names(&self) -> Vec<String> {
        let mut v: Vec<String> =
            std::fs::read_dir(&self.0).unwrap().map(|e| e.unwrap().file_name().into_string().unwrap()).collect();
        v.sort();
        v
    }
}
impl Drop for Dir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// Three tracks feeding a delay, with a master channel that does nothing.
fn song() -> Project {
    let mut p = Project::empty();
    p.name = "A/B: \"test\"".into();
    for (i, k) in [InstrumentKind::Drum, InstrumentKind::Bass, InstrumentKind::Poly].into_iter().enumerate() {
        let t = p.add_track(k.name(), Instrument::new(k)).unwrap();
        let pat = p.tracks[i].patterns[0].id;
        for s in 0..8 {
            p.add_note(t, pat, Note::new(s * 2 * STEP, STEP, if i == 0 { s as u8 % 4 } else { 40 + s as u8 }));
        }
        p.tracks[i].strip[strip::SEND_A] = 0.5;
        p.tracks[i].strip[strip::VOLUME] = -12.0;
    }
    p.master.effects.clear();
    p.master.strip = defaults(STRIP);
    let id = SectionId(p.fresh());
    p.song.push(Section { id, scene: p.scenes[0].id, kind: SectionKind::Main, bars: 4, repeats: 1 });
    p.validate().unwrap();
    p
}
fn options() -> RenderOptions {
    RenderOptions { tail_seconds: 0.5, ..Default::default() }
}
fn read(path: &Path) -> Vec<[f32; 2]> {
    import_sample(path).unwrap().data.unwrap().frames.clone()
}

#[test]
fn t16_stem_files_add_up_to_the_mix() {
    let (d, p) = (Dir::new("sum"), song());
    let all = Extras { returns: true, mix: true };
    let (folder, done) = write_stems(&p, &options(), WavFormat::Float, all, &d.0, |_| true).unwrap();
    assert_eq!(done.files.len(), 3 + NUM_RETURNS + 1);
    let names: Vec<_> = done.files.iter().map(|f| f.path.file_name().unwrap().to_str().unwrap().to_string()).collect();
    assert_eq!((&*names[0], &*names[2]), ("01 Drum machine.wav", "03 Poly synth.wav"));
    let files: Vec<_> = done.files.iter().map(|f| read(&f.path)).collect();
    let n = 4 * 96_000 + 24_000;
    assert!(files.iter().all(|f| f.len() == n), "equal lengths");
    let (mix, parts) = files.split_last().unwrap();
    let worst = (0..n)
        .flat_map(|i| [0, 1].map(|c| (parts.iter().map(|f| f[i][c]).sum::<f32>() - mix[i][c]).abs()))
        .fold(0.0, f32::max);
    assert!(worst < 1e-5, "differs by {worst}");
    assert!(done.files.iter().filter(|f| f.report.peak > 0.01).count() >= 5, "tracks and the delay sound");
    // The ordinary export is the same mix.
    let one = d.0.join("one.wav");
    write_mix(&p, &options(), WavFormat::Float, &one, |_| true).unwrap();
    assert!(read(&one) == *mix);
    assert_eq!(folder.file_name().unwrap(), "A_B_ _test_ stems");
}

#[test]
fn stems_never_replace_an_earlier_export() {
    let (d, mut p) = (Dir::new("twice"), song());
    p.tracks[1].mute = true;
    for _ in 0..2 {
        write_stems(&p, &options(), WavFormat::Pcm24, Extras::default(), &d.0, |_| true).unwrap();
    }
    assert_eq!(d.names(), ["A_B_ _test_ stems", "A_B_ _test_ stems 2"]);
    let first = Dir(d.0.join("A_B_ _test_ stems"));
    assert_eq!(first.names(), ["01 Drum machine.wav", "03 Poly synth.wav"], "a muted track has no file");
}

#[test]
fn canceling_leaves_nothing_behind() {
    let (d, p) = (Dir::new("cancel"), song());
    let r = write_stems(&p, &options(), WavFormat::Pcm24, Extras::default(), &d.0, |x| x < 0.3);
    assert_eq!(r.unwrap_err(), "Export canceled.");
    assert!(write_mix(&p, &options(), WavFormat::Pcm24, &d.0.join("a.wav"), |x| x < 0.3).is_err());
    assert!(d.names().is_empty(), "{:?}", d.names());
}

#[test]
fn loud_stems_are_reported_and_float_keeps_them() {
    let (d, mut p) = (Dir::new("loud"), song());
    p.tracks[0].strip[strip::VOLUME] = STRIP[strip::VOLUME].max;
    for l in &mut p.tracks[0].instrument.lanes {
        l.params[drum::LEVEL] = DRUM[drum::LEVEL].max;
    }
    let (_, a) = write_stems(&p, &options(), WavFormat::Pcm24, Extras::default(), &d.0, |_| true).unwrap();
    let (_, b) = write_stems(&p, &options(), WavFormat::Float, Extras::default(), &d.0, |_| true).unwrap();
    assert!(a.files[0].report.peak > 1.0, "{:?}", a.files[0]);
    assert!(a.warnings()[0].contains("01 Drum machine.wav") && b.warnings().is_empty());
    let kept = read(&b.files[0].path).iter().flatten().fold(0.0f32, |m, x| m.max(x.abs()));
    assert_eq!(kept, b.files[0].report.peak);
}

#[test]
fn file_names_are_safe_everywhere() {
    for (a, b) in [("Kick", "Kick"), ("a/b\\c:d", "a_b_c_d"), (" ..x.. ", "x"), ("\u{7}", "_"), ("..", "Untitled")] {
        assert_eq!(file_name(a), b);
    }
}
