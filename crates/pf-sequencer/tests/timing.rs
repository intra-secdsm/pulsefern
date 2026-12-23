//! Timing contracts T02-T05 from the specification.
use pf_model::*;
use pf_sequencer::*;

const SR: u32 = 48_000;

struct Rig {
    p: Project,
    seq: Sequencer,
    song: PlaySong,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct Ev {
    t: u64,
    on: bool,
    track: u16,
    pitch: u8,
    id: u32,
}

fn pulses(steps: u32, every: u32, tracks: usize) -> Project {
    let mut p = Project::empty();
    for i in 0..tracks {
        let t = p
            .add_track(&format!("t{i}"), Instrument::new(InstrumentKind::Poly))
            .unwrap();
        let pid = p.track(t).unwrap().patterns[0].id;
        p.track_mut(t).unwrap().patterns[0].steps = steps;
        for s in (0..steps).step_by(every as usize) {
            p.add_note(t, pid, Note::new(s * STEP, STEP, 60)).unwrap();
        }
    }
    p
}

impl Rig {
    fn new(p: Project) -> Self {
        let song = PlaySong::compile(&p);
        Self {
            p,
            seq: Sequencer::new(SR),
            song,
        }
    }
    fn song_mode(mut self, bars: u32, repeats: u32) -> Self {
        let id = SectionId(self.p.fresh());
        let scene = self.p.scenes[0].id;
        self.p.song = vec![Section {
            id,
            scene,
            kind: SectionKind::Main,
            bars,
            repeats,
        }];
        self.song = PlaySong::compile(&self.p);
        self.seq.mode = Mode::Song;
        self
    }
    fn run(&mut self, samples: u64, blocks: &[u32]) -> Vec<Ev> {
        let mut buf = Vec::with_capacity(MAX_EVENTS);
        let mut out = vec![];
        let end = self.seq.now() + samples;
        for &b in blocks.iter().cycle() {
            if self.seq.now() >= end {
                break;
            }
            let base = self.seq.now();
            let n = b.min((end - base) as u32);
            buf.clear();
            self.seq.advance(&self.song, n, &mut buf);
            for e in &buf {
                assert!(e.offset < n, "offset {} outside block {n}", e.offset);
                match e.kind {
                    EventKind::On(h) => out.push(Ev {
                        t: base + e.offset as u64,
                        on: true,
                        track: e.track,
                        pitch: h.pitch,
                        id: e.id,
                    }),
                    EventKind::Off => out.push(Ev {
                        t: base + e.offset as u64,
                        on: false,
                        track: e.track,
                        pitch: 0,
                        id: e.id,
                    }),
                    EventKind::Click(_) => {}
                }
            }
        }
        out
    }
    fn play(&mut self, tick: u64) {
        self.seq.play(&self.song, tick, 0);
    }
}

fn ons(e: &[Ev]) -> Vec<u64> {
    e.iter().filter(|e| e.on).map(|e| e.t).collect()
}

fn balanced(e: &[Ev]) {
    let mut live = std::collections::HashSet::new();
    for x in e {
        if x.on {
            assert!(live.insert(x.id));
        } else {
            assert!(live.remove(&x.id), "release without trigger");
        }
    }
    assert!(live.is_empty(), "stuck notes: {live:?}");
}

#[test]
fn t02_reference_grid_is_block_size_independent() {
    let mut reference = None;
    for blocks in [&[127][..], &[128], &[256], &[512], &[1, 31, 4096, 7]] {
        let mut r = Rig::new(pulses(16, 1, 1));
        r.play(0);
        let ev = r.run(96_000 * 4, blocks);
        assert_eq!(ons(&ev), (0..64).map(|i| i * 6000).collect::<Vec<_>>());
        assert_eq!(&ev, reference.get_or_insert(ev.clone()));
    }
}

#[test]
fn t03_one_hour_has_no_drift() {
    let mut p = pulses(16, 1, 1);
    p.tempo = Tempo::from_bpm(137.0);
    let mut r = Rig::new(p);
    r.play(0);
    let total = SR as u64 * 3600;
    let on = ons(&r.run(total, &[512]));
    // Ideal time of step i is i * 60 * 48000 / (137 * 4) samples.
    let expect = (total * 137 * 4).div_ceil(60 * SR as u64);
    assert_eq!(on.len() as u64, expect);
    for (i, t) in on.iter().enumerate() {
        let err = (*t as i128 * 548 - i as i128 * 2_880_000).abs();
        assert!(err <= 548, "step {i} off by more than one sample");
    }
}

#[test]
fn t03_loop_wraps_do_not_accumulate_error() {
    let mut p = pulses(16, 4, 1);
    p.tempo = Tempo::from_bpm(137.0);
    let mut r = Rig::new(p).song_mode(1, 1);
    r.seq.loop_range = Some((0, 3840));
    r.play(0);
    let on = ons(&r.run(SR as u64 * 600, &[128]));
    for (i, t) in on.iter().enumerate() {
        let err = (*t as i128 * 137 - i as i128 * 2_880_000).abs();
        assert!(err <= 137, "beat {i}");
    }
}

#[test]
fn t04_tempo_change_lands_on_the_bar() {
    let mut p = pulses(16, 4, 1);
    p.tempo_marks = vec![TempoMark {
        bar: 1,
        tempo: Tempo::from_bpm(150.0),
    }];
    for b in [127, 128, 512] {
        let mut r = Rig::new(p.clone()).song_mode(3, 1);
        r.play(0);
        let ev = r.run(300_000, &[b]);
        let on = ons(&ev);
        assert_eq!(on[..5], [0, 24_000, 48_000, 72_000, 96_000]);
        assert_eq!(on[8], 96_000 + 76_800);
        assert_eq!(on.len(), 12);
        assert!(!r.seq.is_playing());
        balanced(&ev);
        assert_eq!(r.song.song_sample(3840 * 3, SR), 96_000 + 2 * 76_800);
    }
}

#[test]
fn t04_live_tempo_edit_keeps_past_events() {
    let mut r = Rig::new(pulses(16, 4, 1));
    r.play(0);
    let mut on = ons(&r.run(96_000, &[128]));
    r.p.tempo = Tempo::from_bpm(150.0);
    r.song = PlaySong::compile(&r.p);
    r.seq.song_changed(&r.song);
    on.extend(ons(&r.run(76_800, &[128])));
    assert_eq!(
        on,
        [0, 24_000, 48_000, 72_000, 96_000, 115_200, 134_400, 153_600]
    );
}

#[test]
fn t04_swing_moves_offbeats_not_bars() {
    let mut p = pulses(16, 1, 1);
    p.swing.permille = 667;
    let mut r = Rig::new(p);
    r.play(0);
    let on = ons(&r.run(96_000 * 2, &[128]));
    assert_eq!(on.len(), 32);
    for i in 0..16 {
        assert_eq!(on[i * 2], i as u64 * 12_000);
        assert!(on[i * 2 + 1] > i as u64 * 12_000 + 7_900);
    }
}

#[test]
fn t04_offs_precede_ons_and_seek_is_clean() {
    let mut r = Rig::new(pulses(16, 1, 2));
    r.play(0);
    let mut ev = r.run(50_000, &[128]);
    for w in ev.windows(2) {
        assert!((w[0].t, w[0].on) <= (w[1].t, w[1].on));
    }
    let mut buf = Vec::with_capacity(MAX_EVENTS);
    r.seq.release_all(0, &mut buf);
    let now = r.seq.now();
    ev.extend(buf.iter().map(|e| Ev {
        t: now,
        on: false,
        track: e.track,
        pitch: 0,
        id: e.id,
    }));
    balanced(&ev);
    r.seq.seek(&r.song, 3 * STEP as u64);
    assert_eq!(ons(&r.run(6_001, &[128]))[..3], [now, now, now + 6_000]);
}

#[test]
fn t05_polymeter_realigns_every_fifteen_steps() {
    let mut p = pulses(3, 3, 1);
    let q = pulses(5, 5, 1).tracks.remove(0);
    let t = p.add_track("five", q.instrument).unwrap();
    let pid = p.track(t).unwrap().patterns[0].id;
    p.track_mut(t).unwrap().patterns[0].steps = 5;
    p.add_note(t, pid, Note::new(0, STEP, 60)).unwrap();
    for b in [127, 6_000] {
        let mut r = Rig::new(p.clone());
        r.play(0);
        let ev = r.run(6_000 * 60, &[b]);
        let of = |k: u16| {
            ev.iter()
                .filter(|e| e.on && e.track == k)
                .map(|e| e.t / 6_000)
                .collect::<Vec<_>>()
        };
        assert_eq!(of(0), (0..60).step_by(3).collect::<Vec<_>>());
        assert_eq!(of(1), (0..60).step_by(5).collect::<Vec<_>>());
        let both: Vec<u64> = of(0).into_iter().filter(|t| of(1).contains(t)).collect();
        assert_eq!(both, [0, 15, 30, 45]);
    }
}

#[test]
fn microtiming_never_duplicates_or_drops_at_loop_points() {
    for micro in [-120i16, -7, 0, 7, 120] {
        for permille in [500, 750] {
            let mut p = pulses(16, 1, 1);
            p.swing.permille = permille;
            for n in &mut p.tracks[0].patterns[0].notes {
                n.micro = micro;
            }
            let mut r = Rig::new(p.clone());
            r.play(0);
            let end = 96_000 * 4;
            // 25 samples per tick at 120 BPM; the very first note cannot start before zero.
            let expect: Vec<u64> = (0..80u64)
                .map(|i| {
                    (p.swing.warp(i * STEP as u64, 3840) as i64 + micro as i64).max(0) as u64 * 25
                })
                .filter(|t| *t < end)
                .collect();
            assert_eq!(
                ons(&r.run(end, &[128])),
                expect,
                "micro {micro} swing {permille}"
            );
            // Song loop of one bar in the middle of a three-bar song.
            let mut r = Rig::new(p).song_mode(3, 1);
            r.seq.loop_range = Some((3840, 7680));
            r.play(3840);
            let ev = r.run(96_000 * 5, &[128]);
            assert_eq!(ons(&ev).len(), 80, "micro {micro} swing {permille}");
        }
    }
}

#[test]
fn chance_is_reproducible_and_varies_per_pass() {
    let mut p = pulses(16, 1, 1);
    for n in &mut p.tracks[0].patterns[0].notes {
        n.prob = 50;
    }
    let go = |p: &Project| {
        let mut r = Rig::new(p.clone());
        r.play(0);
        ons(&r.run(96_000 * 16, &[128]))
    };
    let a = go(&p);
    assert_eq!(a, go(&p));
    assert!((90..166).contains(&a.len()), "{}", a.len());
    let bar = |k: u64| {
        a.iter()
            .filter(|t| **t / 96_000 == k)
            .map(|t| t % 96_000)
            .collect::<Vec<_>>()
    };
    assert_ne!(bar(0), bar(1));
    p.vary_chance = false;
    let b = go(&p);
    let bar = |k: u64| {
        b.iter()
            .filter(|t| **t / 96_000 == k)
            .map(|t| t % 96_000)
            .collect::<Vec<_>>()
    };
    assert_eq!(bar(0), bar(7));
    p.seed = 43;
    assert_ne!(b, go(&p));
}

#[test]
fn ratchets_and_arps_expand_on_time() {
    let mut p = pulses(16, 16, 1);
    p.tracks[0].patterns[0].notes[0].ratchet = 4;
    let mut r = Rig::new(p.clone());
    r.play(0);
    assert_eq!(ons(&r.run(96_000, &[128])), [0, 1500, 3000, 4500]);

    let (t, pid) = (p.tracks[0].id, p.tracks[0].patterns[0].id);
    p.tracks[0].patterns[0].notes.clear();
    for pitch in [60, 64, 67] {
        p.add_note(t, pid, Note::new(0, 16 * STEP, pitch)).unwrap();
    }
    p.tracks[0].arp = Arp {
        on: true,
        mode: ArpMode::UpDown,
        rate: STEP,
        octaves: 1,
        gate: 50,
    };
    let mut r = Rig::new(p);
    r.play(0);
    let ev = r.run(36_000, &[128]);
    let pitches: Vec<u8> = ev.iter().filter(|e| e.on).map(|e| e.pitch).collect();
    assert_eq!(pitches, [60, 64, 67, 64, 60, 64]);
    assert_eq!(ev.iter().find(|e| !e.on).unwrap().t, 3_000);
}

#[test]
fn scene_launch_waits_for_the_boundary() {
    let mut p = pulses(32, 1, 1);
    let mut s = p.scenes[0].clone();
    s.id = SceneId(p.fresh());
    s.slots.clear();
    p.scenes.push(s);
    for (q, last) in [
        (Quant::Now, 1),
        (Quant::Beat, 4),
        (Quant::Bar, 16),
        (Quant::PatternEnd, 32),
    ] {
        let mut r = Rig::new(p.clone());
        r.play(0);
        let mut ev = r.run(3_000, &[128]);
        r.seq.launch(&r.song, 1, q);
        ev.extend(r.run(400_000, &[128]));
        assert_eq!(ons(&ev).len(), last, "{q:?}");
        assert_eq!(r.seq.scene(), 1);
        balanced(&ev);
    }
}

#[test]
fn count_in_delays_the_start_by_whole_bars() {
    let mut r = Rig::new(pulses(16, 4, 1));
    r.seq.play(&r.song, 0, 1);
    assert_eq!(ons(&r.run(96_000 * 2, &[100]))[..2], [96_000, 120_000]);
}
