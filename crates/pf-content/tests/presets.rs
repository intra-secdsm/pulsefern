//! Presets and samples are rendered and measured.
mod common;

use common::*;
use pf_content::{Preset, presets};
use pf_model::*;
use std::collections::HashSet;

fn all() -> impl Iterator<Item = &'static Preset> {
    InstrumentKind::ALL.into_iter().flat_map(|k| presets(k))
}

#[test]
fn library_is_complete() {
    let least = [
        (InstrumentKind::Drum, 12),
        (InstrumentKind::Bass, 24),
        (InstrumentKind::Poly, 32),
        (InstrumentKind::Sampler, 4),
    ];
    for (kind, n) in least {
        let p = presets(kind);
        assert!(p.len() >= n, "{kind:?} has {}", p.len());
        assert_eq!(p.iter().map(|p| p.name).collect::<HashSet<_>>().len(), p.len(), "{kind:?} names repeat");
        assert!(p.iter().all(|p| p.kind == kind && !p.category.is_empty()));
        // Browsers list presets by category, so each must be contiguous.
        let mut categories: Vec<_> = p.iter().map(|p| p.category).collect();
        categories.dedup();
        assert_eq!(categories.iter().collect::<HashSet<_>>().len(), categories.len(), "{kind:?} categories are split");
    }
}

#[test]
fn builds_are_valid_instruments() {
    let lanes = |i: &Instrument| i.lanes.iter().map(|l| (l.name.clone(), l.model, l.choke)).collect::<Vec<_>>();
    let standard = lanes(&Instrument::new(InstrumentKind::Drum));
    let names: Vec<_> = pf_content::samples().iter().map(|s| s.0).collect();
    for p in all() {
        let i = p.build();
        assert_eq!((i.kind, i.preset.as_str()), (p.kind, p.name));
        assert!(p.sample.is_none_or(|s| names.contains(&s)), "{}", p.name);
        if i.is_drum() {
            assert_eq!(lanes(&i), standard, "{} changes the lanes", p.name);
        }
        // Levels should leave the user room in both directions.
        let level = match p.kind {
            InstrumentKind::Drum => i.lanes[0].params[drum::LEVEL],
            InstrumentKind::Sampler => i.params[sampler::GAIN],
            _ => i.params[synth::LEVEL],
        };
        assert!((-24.0..=6.0).contains(&level), "{} level {level}", p.name);
        let mut project = Project::empty();
        assert_eq!(p.install(&mut project).sample.is_some(), p.sample.is_some());
        project.validate().unwrap();
    }
}

#[test]
fn presets_are_audible_matched_distinct_and_end() {
    let list: Vec<_> = all().collect();
    let sounds = parallel(&list, |p| play(&audition(p), 9.0));
    let mut bad = vec![];
    let mut prints = vec![];
    for (p, r) in list.iter().zip(&sounds) {
        let mut fail = |m: String| bad.push(format!("{:?} {}: {m}", p.kind, p.name));
        if r.faults > 0 || r.frames.iter().flatten().any(|x| !x.is_finite()) {
            fail("not finite".into());
        }
        let music = &r.frames[..r.music_frames as usize];
        let (target, slack) = match p.kind {
            _ if p.name == "Vinyl Bed" => (-30.0, 1.5),
            InstrumentKind::Drum => (-17.0, 2.0),
            InstrumentKind::Bass => (-18.0, 1.5),
            InstrumentKind::Poly => (-20.0, 1.5),
            InstrumentKind::Sampler => (-18.0, 1.5),
        };
        let level = audition_level(p.kind, music);
        if (level - target).abs() > slack {
            fail(format!("loudness {level:.1}, expected {target}"));
        }
        if peak_db(music) > 4.0 {
            fail(format!("peak {:.1} dB", peak_db(music)));
        }
        let end = peak_db(&r.frames[r.frames.len() - RATE as usize / 2..]);
        if end > -80.0 {
            fail(format!("still at {end:.0} dB long after release"));
        }
        // Spectrum of the whole phrase, then how level and brightness move.
        let mut print = bands(music).to_vec();
        let edges: Vec<_> = music.windows(2).map(|w| [w[1][0] - w[0][0], w[1][1] - w[0][1]]).collect();
        for x in [music, &edges] {
            print.extend(x.chunks(RATE as usize / 10).map(|c| rms_db(c).max(-60.0) * 0.5));
        }
        prints.push(print);
    }
    for (i, a) in list.iter().enumerate() {
        for (j, b) in list.iter().enumerate().skip(i + 1).filter(|(_, b)| b.kind == a.kind) {
            let d = prints[i].iter().zip(&prints[j]).map(|(x, y)| (x - y).powi(2)).sum::<f64>();
            let d = (d / prints[i].len() as f64).sqrt();
            if d < 0.8 {
                bad.push(format!("{} and {} sound alike ({d:.2} dB apart)", a.name, b.name));
            }
        }
    }
    assert!(bad.is_empty(), "\n{}", bad.join("\n"));
}

#[test]
fn every_drum_sound_is_usable() {
    let kits: Vec<_> = presets(InstrumentKind::Drum).iter().collect();
    let bad = parallel(&kits, |k| {
        let mut p = audition(k);
        let mut bad = vec![];
        for lane in 0..p.tracks[0].instrument.lanes.len() {
            p.tracks[0].patterns[0].notes = vec![Note::new(0, STEP, lane as u8)];
            let peak = peak_db(&play(&p, 0.0).frames);
            if !(-24.0..=0.0).contains(&peak) {
                bad.push(format!("{} lane {lane} peaks at {peak:.1} dB", k.name));
            }
        }
        bad
    })
    .concat();
    assert!(bad.is_empty(), "\n{}", bad.join("\n"));
}
