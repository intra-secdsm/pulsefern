//! MIDI files: what goes out comes back, and strange files do no harm (T16).
mod common;
use common::*;
use pf_model::*;
use pf_project::*;

type Row = (u32, u32, u8, u8);

/// A song without anything a MIDI file cannot hold.
fn plain() -> Project {
    let mut p = Project::empty();
    p.name = "Round trip".into();
    p.tempo = Tempo::from_bpm(133.33);
    p.sig = TimeSig { num: 7, den: 8 };
    p.key = Key { root: 9, scale: Scale::Minor };
    p.scenes.clear();
    let kinds = [InstrumentKind::Drum, InstrumentKind::Bass, InstrumentKind::Poly];
    for (i, k) in kinds.into_iter().enumerate() {
        let id = p.add_track(k.name(), Instrument::new(k)).unwrap();
        let mut rng = Rng::new(i as u64);
        p.tracks[i].patterns.clear();
        for n in 0..3 {
            let pid = PatternId(p.fresh());
            // Four bars of 7/8, as the import will cut it.
            let mut pat = Pattern::new(pid, format!("{}", n + 1), 14 * 4);
            for s in 0..56u32 {
                if rng.chance(0.4) {
                    let pitch = if i == 0 { rng.below(12) as u8 } else { 16 + 14 * i as u8 + rng.below(20) as u8 };
                    // Off the grid too, but never over the next note.
                    let mut x = Note::new(s * STEP + rng.below(60) as u32, 20 + rng.below(160) as u32, pitch);
                    x.vel = 1 + rng.below(127) as u8;
                    x.id = NoteId(p.fresh());
                    pat.notes.push(x);
                }
            }
            pat.sort();
            p.track_mut(id).unwrap().patterns.push(pat);
        }
    }
    for n in 0..3 {
        let id = SceneId(p.fresh());
        let slots = p.tracks.iter().map(|t| (t.id, t.patterns[n].id)).collect();
        p.scenes.push(Scene { id, name: ["Verse", "Refrain", "End"][n].into(), slots });
    }
    for (scene, repeats) in [(0, 2), (1, 1), (0, 1), (2, 3)] {
        let id = SectionId(p.fresh());
        p.song.push(Section { id, scene: p.scenes[scene].id, kind: SectionKind::Main, bars: 4, repeats });
    }
    p.tempo_marks =
        vec![TempoMark { bar: 4, tempo: Tempo::from_bpm(90.5) }, TempoMark { bar: 9, tempo: Tempo::from_bpm(174.0) }];
    p.validate().unwrap();
    p
}

fn rows(p: &Pattern) -> Vec<Row> {
    p.notes.iter().map(|n| (n.start, n.len, n.pitch, n.vel)).collect()
}
fn simple(p: &mut Project, k: InstrumentKind) -> Instrument {
    let _ = p;
    Instrument::new(k)
}

#[test]
fn t16_a_song_survives_the_round_trip() {
    let p = plain();
    let out = export_midi(&p, MidiScope::Song, true).unwrap();
    assert_eq!(out.lost.len(), 1, "only the sounds are lost: {:?}", out.lost);
    let file = read_midi(&out.bytes).unwrap();
    assert!(file.lost.is_empty(), "{:?}", file.lost);
    let (q, lost) = file.to_project(simple);
    assert!(lost.is_empty(), "{lost:?}");
    q.validate().unwrap();
    assert_eq!((&q.name, q.tempo, q.sig, q.key), (&p.name, p.tempo, p.sig, p.key));
    assert_eq!(q.tempo_marks, p.tempo_marks);
    assert_eq!(q.tracks.len(), 3);
    for (a, b) in p.tracks.iter().zip(&q.tracks) {
        assert_eq!((&a.name, a.instrument.kind), (&b.name, b.instrument.kind));
        assert_eq!(a.patterns.len(), b.patterns.len(), "equal parts share a pattern");
        for (x, y) in a.patterns.iter().zip(&b.patterns) {
            assert_eq!((x.steps, rows(x)), (y.steps, rows(y)));
        }
    }
    let song = |p: &Project| -> Vec<(usize, u32, u32)> {
        let scene = |s: &Section| p.scenes.iter().position(|x| x.id == s.scene).unwrap();
        p.song.iter().map(|s| (scene(s), s.bars, s.repeats)).collect()
    };
    assert_eq!(song(&p), song(&q));
    let names = |p: &Project| p.scenes.iter().map(|s| s.name.clone()).collect::<Vec<_>>();
    assert_eq!(names(&p), names(&q));
    // And once more: from here on nothing changes at all.
    let again = export_midi(&q, MidiScope::Song, true).unwrap();
    assert!(again.bytes == out.bytes);
}

#[test]
fn a_file_has_exactly_the_expected_bytes() {
    let mut p = Project::empty();
    p.name = "S".into();
    let t = p.add_track("L", Instrument::new(InstrumentKind::Poly)).unwrap();
    let id = p.tracks[0].patterns[0].id;
    for (start, pitch) in [(0, 60), (960, 64)] {
        let mut n = Note::new(start, 480, pitch);
        n.vel = 90;
        p.add_note(t, id, n);
    }
    let out = export_midi(&p, MidiScope::Pattern(p.scenes[0].id, t), true).unwrap();
    assert_eq!(out.notes, 2);
    let head: &[u8] = b"MThd\0\0\0\x06\0\x01\0\x02\x03\xC0";
    let conductor: &[u8] = &[
        0, 0xFF, 3, 1, b'S', //
        0, 0xFF, 0x58, 4, 4, 2, 24, 8, //
        0, 0xFF, 0x59, 2, 0, 1, // A minor has no sharps; the default key is one of those
        0, 0xFF, 0x51, 3, 0x07, 0xA1, 0x20, // 500 000 microseconds
        0x9E, 0x00, 0xFF, 0x2F, 0, // 3840 ticks
    ];
    let notes: &[u8] = &[
        0, 0xFF, 3, 1, b'L', //
        0, 0x90, 60, 90, 0x83, 0x60, 0x80, 60, 64, // 480 ticks
        0x83, 0x60, 0x90, 64, 90, 0x83, 0x60, 0x80, 64, 64, //
        0x92, 0x60, 0xFF, 0x2F, 0, // 2400 more
    ];
    // The key signature depends on the default key, checked separately.
    let sharps = read_midi(&out.bytes).unwrap().key;
    assert_eq!(sharps, Some(p.key));
    let track = |d: &[u8]| [b"MTrk", &(d.len() as u32).to_be_bytes()[..], d].concat();
    let mut conductor = conductor.to_vec();
    let at = conductor.windows(2).position(|w| w == [0xFF, 0x59]).unwrap() + 3;
    conductor[at] = out.bytes[head.len() + 8 + at];
    assert_eq!(out.bytes, [head, &track(&conductor), &track(notes)].concat());
}

#[test]
fn every_key_signature_survives() {
    for root in 0..12 {
        for scale in Scale::ALL {
            let mut p = plain();
            p.key = Key { root, scale };
            let m = read_midi(&export_midi(&p, MidiScope::Song, true).unwrap().bytes).unwrap();
            let kept = matches!(scale, Scale::Major | Scale::Minor);
            assert_eq!(m.key, kept.then_some(p.key));
        }
    }
}

#[test]
fn notes_are_written_as_they_are_heard_and_losses_are_named() {
    let mut p = Project::empty();
    p.swing = Swing { permille: 600, unit: SwingUnit::Sixteenth };
    let t = p.add_track("Lead", Instrument::new(InstrumentKind::Poly)).unwrap();
    let id = p.tracks[0].patterns[0].id;
    let mut n = Note::new(STEP, STEP, 60);
    n.micro = 10;
    n.set_lock(Target::Inst(1), Some(0.5));
    n.slide = 3;
    n.accent = true;
    p.add_note(t, id, n);
    let mut n = Note::new(4 * STEP, 2 * STEP, 62);
    n.ratchet = 4;
    p.add_note(t, id, n);
    let mut n = Note::new(8 * STEP, 6 * STEP, 64);
    n.prob = 0;
    p.add_note(t, id, n);
    p.add_note(t, id, Note::new(10 * STEP, 4 * STEP, 65));
    p.add_note(t, id, Note::new(12 * STEP, 4 * STEP, 65));
    p.tracks[0].patterns[0]
        .automation
        .push(AutoLane { target: Target::Strip(0), points: vec![AutoPoint { tick: 0, value: -3.0 }] });
    let muted = p.add_track("Off", Instrument::new(InstrumentKind::Bass)).unwrap();
    p.track_mut(muted).unwrap().mute = true;
    let get = |swing| {
        let m = export_midi(&p, MidiScope::Scene(p.scenes[0].id), swing).unwrap();
        let f = read_midi(&m.bytes).unwrap();
        assert_eq!(f.tracks.len(), 1);
        (f.tracks[0].notes.iter().map(|n| (n.start, n.len, n.key)).collect::<Vec<_>>(), m.lost)
    };
    let (played, lost) = get(true);
    let s = STEP as u64;
    // The swung step is a fifth of a pair later, and micro-timing follows.
    assert_eq!(played[0].0, s + 48 + 10);
    assert_eq!(played.len(), 7);
    assert!(played[1..5].iter().all(|n| n.2 == 62));
    assert_eq!(played[5], (10 * s, 2 * s, 65), "cut where the same key sounds again");
    let (straight, _) = get(false);
    assert_eq!(straight[0], (s + 10, s, 60));
    assert_eq!(straight[1..5].iter().map(|n| n.0).collect::<Vec<_>>(), [4 * s, 4 * s + 120, 5 * s, 5 * s + 120]);
    let all = lost.join("\n");
    for want in ["1 step lock", "1 automation lane", "1 pitch slide", "1 accent", "1 chance", "1 note short", "1 track"]
    {
        assert!(all.contains(want), "{want} in:\n{all}");
    }
    // Arpeggios become notes.
    p.tracks[0].arp.on = true;
    let m = export_midi(&p, MidiScope::Pattern(p.scenes[0].id, t), true).unwrap();
    let f = read_midi(&m.bytes).unwrap();
    let gate = (STEP * 60 / 100) as u64;
    assert!(f.tracks[0].notes.len() > 5 && f.tracks[0].notes.iter().all(|n| n.len.abs_diff(gate) <= 48));
}

#[test]
fn drums_use_the_general_midi_notes() {
    let mut p = Project::empty();
    let mut kit = Instrument::new(InstrumentKind::Drum);
    let keys = drum_notes(&kit);
    assert_eq!(keys, [36, 38, 39, 42, 46, 37, 45, 47, 49, 56, 70, 78]);
    // Even a kit of sixteen equal drums has a note for each.
    let lane = kit.lanes[0].clone();
    kit.lanes = vec![lane; MAX_LANES];
    let all: std::collections::HashSet<_> = drum_notes(&kit).into_iter().collect();
    assert_eq!(all.len(), MAX_LANES);
    // Notes of other kits go to the nearest drum, unknown ones are counted.
    let t = p.add_track("Kit", Instrument::new(InstrumentKind::Drum)).unwrap();
    let notes = |keys: &[u8]| MidiFile {
        name: String::new(),
        tempo: None,
        tempos: vec![],
        sig: None,
        key: None,
        markers: vec![],
        lost: vec![],
        tracks: vec![MidiTrack {
            name: "x".into(),
            drums: true,
            notes: keys
                .iter()
                .enumerate()
                .map(|(i, k)| MidiNote { start: i as u64 * 240, len: 60, key: *k, vel: 80 })
                .collect(),
        }],
    };
    let f = notes(&[35, 40, 44, 41, 50, 57, 0, 120]);
    let (pat, lost) = f.to_pattern(0, &p.track(t).unwrap().instrument, p.sig).unwrap();
    assert_eq!(pat.notes.iter().map(|n| n.pitch).collect::<Vec<_>>(), [0, 1, 3, 6, 7, 8]);
    assert!(lost[0].starts_with("2 notes"), "{lost:?}");
}

/// A file with one track holding `events`.
fn smf(ppq: u16, events: &[u8]) -> Vec<u8> {
    let head = [b"MThd\0\0\0\x06\0\0\0\x01".as_slice(), &ppq.to_be_bytes()].concat();
    [&head, b"MTrk".as_slice(), &(events.len() as u32).to_be_bytes(), events].concat()
}

#[test]
fn unusual_but_valid_files_are_understood() {
    // 96 ticks per beat, running status, a silent note-on as release, a note
    // that never ends, overlapping equal keys, a program and a controller.
    let ev = [
        0, 0xC0, 5, 0, 0xB0, 7, 100, //
        0, 0x90, 60, 100, 24, 60, 0, // sixteenth
        0, 62, 90, 24, 62, 80, 24, 62, 0, 24, 62, 0, // first in, first out
        0, 64, 70, 96, 0xFF, 0x2F, 0,
    ];
    let f = read_midi(&smf(96, &ev)).unwrap();
    let got: Vec<_> = f.tracks[0].notes.iter().map(|n| (n.start, n.len, n.key, n.vel)).collect();
    assert_eq!(got, [(0, 240, 60, 100), (240, 480, 62, 90), (480, 480, 62, 80), (960, 960, 64, 70)]);
    assert_eq!(f.lost, ["1 instrument choice", "1 controller movement"]);
    let (p, _) = f.to_project(simple);
    p.validate().unwrap();
    assert_eq!(p.tempo, Tempo::default());

    // Channels of one track are separate instruments; channel 10 is drums.
    let f = read_midi(&smf(96, &[0, 0x90, 60, 100, 0, 0x99, 36, 100, 96, 0x80, 60, 0, 0, 0x89, 36, 0])).unwrap();
    let kinds: Vec<_> = f.tracks.iter().map(|t| (t.name.as_str(), t.kind())).collect();
    assert_eq!(kinds, [("Track 1 ch 1", InstrumentKind::Poly), ("Track 1 ch 10", InstrumentKind::Drum)]);
}

#[test]
fn tempo_and_metre_that_do_not_fit_are_reported() {
    let ev = [
        0, 0xFF, 0x51, 3, 0x03, 0x0D, 0x40, // 300 BPM
        0, 0xFF, 0x58, 4, 3, 2, 24, 8, // 3/4
        0, 0x90, 60, 100, //
        96, 0xFF, 0x51, 3, 0x01, 0x86, 0xA0, // 600 BPM on beat two
        96, 0xFF, 0x58, 4, 4, 2, 24, 8, //
        0x8A, 0x00, 0x80, 60, 0, 0, 0xFF, 0x2F, 0,
    ];
    let f = read_midi(&smf(96, &ev)).unwrap();
    let (p, lost) = f.to_project(simple);
    p.validate().unwrap();
    assert_eq!((p.tempo, p.sig.label()), (Tempo::from_bpm(300.0), "3/4".into()));
    let all = lost.join("\n");
    assert!(all.contains("1 tempo outside") && all.contains("1 later") && all.contains("1 tempo change"), "{all}");
}

#[test]
fn long_and_large_files_stay_within_the_limits() {
    // One note at the start and one two hundred million ticks later.
    let far = [0, 0x90, 60, 100, 96, 60, 0, 0xFF, 0xFF, 0xFF, 0x7F, 62, 100, 96, 62, 0];
    let f = read_midi(&smf(96, &far)).unwrap();
    let (p, lost) = f.to_project(simple);
    p.validate().unwrap();
    assert!(p.scenes.len() <= MAX_SCENES && lost.iter().any(|l| l.contains("beyond the longest song")), "{lost:?}");
    let (pat, lost) = f.to_pattern(0, &Instrument::new(InstrumentKind::Poly), TimeSig::default()).unwrap();
    assert_eq!((pat.steps, pat.notes.len()), (MAX_STEPS, 1));
    assert!(lost[0].contains("after bar 16"), "{lost:?}");

    // Six thousand notes in one bar, on every channel.
    let mut ev = vec![];
    for i in 0..60_000u32 {
        ev.extend([0, 0x90 | (i % 16) as u8, (i / 16 % 128) as u8, 100]);
        ev.extend([(i % 64 == 0) as u8, 0x80 | (i % 16) as u8, (i / 16 % 128) as u8, 0]);
    }
    let f = read_midi(&smf(480, &ev)).unwrap();
    let (p, _) = f.to_project(simple);
    p.validate().unwrap();
    assert_eq!(p.tracks.len(), 16);
}

#[test]
fn damaged_files_are_refused_or_read_without_panicking() {
    for bad in [&b""[..], b"MThd", b"RIFF....", b"MThd\0\0\0\x06\0\x01\0\0\0\x60", b"MThd\0\0\0\x06\0\x01\0\x01\0\0"] {
        assert!(matches!(read_midi(bad), Err(ProjectError::Midi(_))), "{bad:?}");
    }
    let good = export_midi(&plain(), MidiScope::Song, true).unwrap().bytes;
    // Film-frame timing and independent songs are named as such.
    let mut film = good.clone();
    film[12..14].copy_from_slice(&[0xE7, 40]);
    assert!(read_midi(&film).unwrap_err().to_string().contains("film"));
    let mut many = good.clone();
    many[9] = 2;
    assert!(read_midi(&many).unwrap_err().to_string().contains("independent"));
    let mut rng = Rng::new(5);
    let mut read = 0;
    for _ in 0..4_000 {
        let mut b = good.clone();
        for _ in 0..=rng.below(6) {
            let i = rng.below(b.len());
            b[i] = rng.next_u64() as u8;
        }
        b.truncate(b.len() - rng.below(3) * rng.below(b.len() / 2));
        if let Ok(f) = read_midi(&b) {
            read += 1;
            let (p, _) = f.to_project(simple);
            p.validate().unwrap();
        }
    }
    assert!(read > 500, "{read}");
    let dir = Dir::new("midi");
    std::fs::write(dir.at("x.mid"), &good).unwrap();
    assert_eq!(open_midi(&dir.at("x.mid")).unwrap().name, "Round trip");
    assert!(open_midi(&dir.at("none.mid")).is_err());
}

#[test]
fn an_empty_song_is_an_error_not_an_empty_file() {
    let p = Project::empty();
    assert!(export_midi(&p, MidiScope::Song, true).is_err());
    assert!(export_midi(&p, MidiScope::Pattern(p.scenes[0].id, TrackId(1)), true).is_err());
    let dir = Dir::new("midi-save");
    let q = plain();
    let m = save_midi(&q, MidiScope::Song, true, &dir.at("a.mid")).unwrap();
    assert!(std::fs::read(dir.at("a.mid")).unwrap() == m.bytes);
}
