//! T16 for M7, without devices: what the engine sends and how it follows.
use pf_engine::*;
use pf_model::*;
use pf_rtcheck::{section, violations};
use std::time::{Duration, Instant};

#[global_allocator]
static ALLOC: pf_rtcheck::CheckedAlloc = pf_rtcheck::CheckedAlloc;

const SR: u32 = 48_000;
const BLOCK: usize = 128;

/// An engine with a clock that only moves when it renders.
struct Rig {
    e: Engine,
    r: Remote,
    link: MidiLink,
    zero: Instant,
    frame: u64,
}

impl Rig {
    fn new(p: &Project, setup: MidiSetup) -> Self {
        let (mut e, mut r) = Engine::new(p, SR);
        e.handle(Command::Midi(setup));
        let link = r.midi.take().unwrap();
        Self { e, r, link, zero: Instant::now(), frame: 0 }
    }
    fn at(&self, frame: f64) -> Instant {
        self.zero + Duration::from_secs_f64(frame / SR as f64)
    }
    fn block(&mut self) {
        let mut out = [0.0; BLOCK * 2];
        let now = self.at(self.frame as f64);
        section(|| self.e.process_at(&mut out, Some(Due { at: now, block: BLOCK as u32 })));
        assert_eq!(violations(), 0, "the callback used the heap");
        self.frame += BLOCK as u64;
    }
    /// Render `frames` and return what was sent.
    fn run(&mut self, frames: u64) -> Vec<(u64, OutPort, Vec<u8>)> {
        let end = self.frame + frames;
        let mut sent = vec![];
        while self.frame < end {
            self.block();
            while let Ok(m) = self.link.out.pop() {
                match m {
                    OutMsg::Send { frame, to, len, data } => sent.push((frame, to, data[..len as usize].to_vec())),
                    OutMsg::Mark { frame, at, .. } => assert_eq!(at, self.at(frame as f64)),
                    OutMsg::Panic => sent.push((0, OutPort::Clock, vec![])),
                }
            }
        }
        sent
    }
    fn live(&mut self, msg: LiveMsg) {
        let at = self.at(self.frame as f64);
        self.link.live.push(Received { at, msg }).unwrap();
    }
}

/// A kick on every beat and a bass note on every second sixteenth.
fn song() -> (Project, TrackId, TrackId) {
    let mut p = Project::empty();
    let d = p.add_track("Drums", Instrument::new(InstrumentKind::Drum)).unwrap();
    let b = p.add_track("Bass", Instrument::new(InstrumentKind::Bass)).unwrap();
    let ids: Vec<_> = p.tracks.iter().map(|t| t.patterns[0].id).collect();
    for s in 0..4 {
        p.add_note(d, ids[0], Note::new(s * 4 * STEP, STEP, 0));
    }
    for s in 0..8 {
        p.add_note(b, ids[1], Note::new(s * 2 * STEP, STEP, 40 + s as u8));
    }
    let (id, scene) = (SectionId(p.fresh()), p.scenes[0].id);
    p.song.push(Section { id, scene, kind: SectionKind::Main, bars: 1, repeats: 4 });
    p.tracks[0].midi = Some(MidiSend { port: 1, channel: 9, sound: true });
    p.tracks[1].midi = Some(MidiSend { port: 0, channel: 2, sound: false });
    p.validate().unwrap();
    (p, d, b)
}

const SEND: MidiSetup = MidiSetup { notes: true, clock: true, follow: false, ahead: 0.0 };
const FOLLOW: MidiSetup = MidiSetup { notes: false, clock: false, follow: true, ahead: 0.0 };

fn ends_match(sent: &[(u64, OutPort, Vec<u8>)]) -> bool {
    let mut held = std::collections::HashSet::new();
    for (_, to, b) in sent.iter().filter(|m| m.2.len() == 3) {
        let OutPort::Notes(port) = to else { continue };
        let key = (*port, b[0] & 15, b[1]);
        match b[0] & 0xf0 {
            0x90 => assert!(held.insert(key), "{key:?} starts twice"),
            0x80 => assert!(held.remove(&key), "{key:?} ends twice"),
            _ => {}
        }
    }
    held.is_empty()
}

#[test]
fn notes_and_clock_leave_on_the_sample() {
    let (p, ..) = song();
    let mut r = Rig::new(&p, SEND);
    // Clock runs before the start, 1000 frames apart at 120 BPM.
    let idle = r.run(12_800);
    assert!((12..=13).contains(&idle.len()) && idle.iter().all(|m| m.2 == [0xF8]), "{idle:?}");
    let from = r.frame;
    r.r.commands.push(Command::Play { tick: 0, count_in: 0 }).ok().unwrap();
    let sent = r.run(96_000);
    let clock: Vec<_> = sent.iter().filter(|m| m.1 == OutPort::Clock).collect();
    assert_eq!((clock[0].0, &clock[0].2[..]), (from, &[0xFA][..]));
    for (k, c) in clock[1..].iter().enumerate() {
        assert_eq!((c.0, &c.2[..]), (from + k as u64 * 1_000, &[0xF8][..]));
    }
    assert_eq!(clock.len(), 97);
    let notes = |port, status| -> Vec<(u64, u8)> {
        let of = sent.iter().filter(|m| m.1 == OutPort::Notes(port) && m.2[0] == status);
        of.map(|m| (m.0 - from, m.2[1])).collect()
    };
    assert_eq!(notes(1, 0x99), (0..4).map(|b| (b * 24_000, 36)).collect::<Vec<_>>());
    assert_eq!(notes(0, 0x92), (0..8).map(|s| (s * 12_000, 40 + s as u8)).collect::<Vec<_>>());
    assert_eq!(notes(0, 0x82), (0..8).map(|s| (s * 12_000 + 6_000, 40 + s as u8)).collect::<Vec<_>>());
    // Pausing in the middle of a note ends it and stops the receivers;
    // going on starts them at the next sixteenth.
    r.run(2_560);
    r.r.commands.push(Command::Pause).ok().unwrap();
    let end = r.run(1_280);
    assert!(end.iter().any(|m| m.2 == [0xFC]) && end.iter().any(|m| m.2 == [0x82, 40, 0]), "{end:?}");
    let tick = r.r.telemetry.tick.load(std::sync::atomic::Ordering::Relaxed);
    r.r.commands.push(Command::Play { tick, count_in: 0 }).ok().unwrap();
    let on: Vec<_> = r.run(12_000).into_iter().filter(|m| m.1 == OutPort::Clock).collect();
    let unit = tick.div_ceil(240) as u8;
    let spp = on.iter().position(|m| m.2 == [0xF2, unit, 0]).unwrap();
    let go = on.iter().position(|m| m.2 == [0xFB]).unwrap();
    assert!(spp < go && on[go + 1].2 == [0xF8] && on[go + 1].0 == on[go].0, "{on:?}");
}

#[test]
fn mute_removal_and_loops_leave_no_note_behind() {
    let (mut p, d, b) = song();
    let mut sync = {
        let (mut e, mut r) = Engine::new(&p, SR);
        e.handle(Command::Midi(SEND));
        let link = r.midi.take().unwrap();
        (e, Syncer::new(r, &p, SR), link)
    };
    let (e, s, link) = (&mut sync.0, &mut sync.1, &mut sync.2);
    let mut all = vec![];
    let mut run = |e: &mut Engine, blocks: usize| {
        let mut out = [0.0; BLOCK * 2];
        for _ in 0..blocks {
            section(|| e.process(&mut out));
            while let Ok(m) = link.out.pop() {
                if let OutMsg::Send { frame, to, len, data } = m {
                    all.push((frame, to, data[..len as usize].to_vec()));
                }
            }
        }
        all.len()
    };
    s.send(Command::Play { tick: 0, count_in: 0 });
    run(e, 400);
    // A muted track sends nothing more.
    p.track_mut(d).unwrap().mute = true;
    s.sync(&p);
    let n = run(e, 2);
    let m = run(e, 1_000);
    // Taken away while its note sounds; the other track moves up.
    p.track_mut(b).unwrap().patterns[0].notes[0].len = 16 * STEP;
    s.sync(&p);
    run(e, 800);
    p.scenes[0].slots.remove(&b);
    p.tracks.retain(|t| t.id != b);
    p.track_mut(d).unwrap().mute = false;
    s.sync(&p);
    run(e, 200);
    s.send(Command::Stop);
    run(e, 10);
    assert!(all[n..m].iter().all(|x| x.2[0] != 0x99), "only the end of its last note may follow");
    assert!(ends_match(&all));
}

#[test]
fn tracks_without_their_own_sound_stay_silent_but_send() {
    let (mut p, d, _) = song();
    p.master.effects.clear();
    p.track_mut(d).unwrap().mute = true;
    let r = render(&p, &RenderOptions { scene_bars: 1, ..Default::default() }, |_| true).unwrap();
    assert!(r.frames.iter().flatten().all(|x| *x == 0.0));
    let mut r = Rig::new(&p, SEND);
    r.r.commands.push(Command::Play { tick: 0, count_in: 0 }).ok().unwrap();
    assert!(r.run(4_800).iter().any(|m| m.2.starts_with(&[0x92])));
}

#[test]
fn playing_by_hand_sounds_is_reported_and_passed_on() {
    let (mut p, _, b) = song();
    p.track_mut(b).unwrap().midi.as_mut().unwrap().sound = true;
    let mut r = Rig::new(&p, MidiSetup { clock: false, ..SEND });
    let on = |id, not_to| LiveMsg::NoteOn { id, track: 1, pitch: 50, vel: 77, not_to };
    r.live(on(1 << 31, None));
    let sent = r.run(1_280);
    assert_eq!(sent.iter().map(|m| m.2.clone()).collect::<Vec<_>>(), [[0x92, 50, 77]]);
    assert!(r.r.telemetry.tracks[1].l.get() > 0.01);
    let got = r.link.played.pop().unwrap();
    assert_eq!((got.track, got.pitch, got.vel, got.at), (1, 50, 77, None));
    r.live(LiveMsg::Bend { track: 1, semitones: 2.0, raw: 0x3FFF, not_to: None });
    r.live(LiveMsg::Pass { track: 1, status: 0xB5, data: [1, 64], not_to: None });
    r.live(LiveMsg::NoteOff { id: 1 << 31 });
    let sent: Vec<_> = r.run(1_280).into_iter().map(|m| m.2).collect();
    assert_eq!(sent, [vec![0xE2, 0x7F, 0x7F], vec![0xB2, 1, 64], vec![0x82, 50, 0]]);
    assert_eq!(r.link.played.pop().unwrap().vel, 0);
    // A synthesizer whose own keys were pressed does not get them back.
    r.live(on(5, Some(0)));
    r.live(LiveMsg::NoteOff { id: 5 });
    assert!(r.run(1_280).is_empty());
    // While playing, the position in the pattern comes along.
    r.r.commands.push(Command::Play { tick: 0, count_in: 0 }).ok().unwrap();
    r.run(48_000 + 96_000);
    while r.link.played.pop().is_ok() {}
    r.live(on(6, None));
    r.run(1_280);
    let (pat, tick) = r.link.played.pop().unwrap().at.unwrap();
    assert_eq!(pat, p.tracks[1].patterns[0].id);
    assert!(tick.abs_diff(1_920) < 6, "one bar and two beats in: {tick}");
    // Half a beat before the end of a count-in.
    r.r.commands.push(Command::Play { tick: 0, count_in: 1 }).ok().unwrap();
    r.run(84_096);
    while r.link.played.pop().is_ok() {}
    r.live(on(7, None));
    r.run(1_280);
    let (_, tick) = r.link.played.pop().unwrap().at.unwrap();
    assert!((tick + 480).abs() < 12, "{tick}");
}

#[test]
fn pitch_bend_changes_the_pitch() {
    let mut p = Project::empty();
    p.master.effects.clear();
    p.add_track("t", Instrument::new(InstrumentKind::Poly)).unwrap();
    let count = |semitones: f32| {
        let mut r = Rig::new(&p, MidiSetup::default());
        r.live(LiveMsg::NoteOn { id: 9, track: 0, pitch: 69, vel: 100, not_to: None });
        r.live(LiveMsg::Bend { track: 0, semitones, raw: 0, not_to: None });
        r.run(9_600);
        let mut out = vec![0.0; 2 * 24_000];
        r.e.process(&mut out);
        let x: Vec<f32> = out.iter().step_by(2).copied().collect();
        // Strongest period near the expected one.
        let score = |hz: f64| {
            let (mut a, mut b) = (0.0, 0.0);
            for (k, v) in x.iter().enumerate() {
                let w = std::f64::consts::TAU * hz * k as f64 / SR as f64;
                a += w.sin() * *v as f64;
                b += w.cos() * *v as f64;
            }
            a * a + b * b
        };
        (380..540).map(|h| h as f64).max_by(|a, b| score(*a).total_cmp(&score(*b))).unwrap()
    };
    let (a, up, down) = (count(0.0), count(2.0), count(-2.0));
    assert!((up / a - 1.122).abs() < 0.01 && (down / a - 0.891).abs() < 0.01, "{down} {a} {up}");
}

/// Sends pulses at `bpm` until `end`, each up to `jitter` ms late.
struct Master {
    next: f64,
    bpm: f64,
    jitter: f64,
    rng: Rng,
    ticks: f64,
}

impl Master {
    fn drive(&mut self, r: &mut Rig, end: u64) {
        while r.frame < end {
            // Everything that arrives before this block is due.
            while self.next + self.jitter * 48.0 < r.frame as f64 {
                let late = self.rng.unit() as f64 * self.jitter * 48.0;
                let at = r.at(self.next + late);
                r.link.live.push(Received { at, msg: LiveMsg::Clock }).unwrap();
                self.next += SR as f64 * 60.0 / (24.0 * self.bpm);
                self.ticks += 40.0;
            }
            r.block();
            while r.link.out.pop().is_ok() {}
        }
    }
    /// Where the master is at a frame.
    fn tick(&self, frame: f64) -> f64 {
        self.ticks - 40.0
            + 40.0 * (frame - (self.next - SR as f64 * 60.0 / (24.0 * self.bpm)))
                / (SR as f64 * 60.0 / (24.0 * self.bpm))
    }
}

/// Milliseconds this program is behind the master.
fn behind(m: &Master, r: &Rig) -> f64 {
    let ms = 60_000.0 / (960.0 * m.bpm);
    (m.tick(r.frame as f64) - r.e.seq.exact_position().unwrap()) * ms
}

#[test]
fn an_external_clock_leads() {
    let (p, ..) = song();
    let mut r = Rig::new(&p, FOLLOW);
    assert_eq!(r.r.telemetry.midi.state(), SyncState::Off);
    r.run(1_280);
    assert_eq!(r.r.telemetry.midi.state(), SyncState::NoClock);
    let mut m = Master { next: 2_000.0, bpm: 133.0, jitter: 1.0, rng: Rng::new(3), ticks: 0.0 };
    m.drive(&mut r, 48_000);
    assert_eq!(r.r.telemetry.midi.state(), SyncState::Ready);
    assert!(!r.e.seq.is_playing(), "clock alone does not start playback");
    r.live(LiveMsg::Start);
    m.ticks = 0.0;
    let from = r.frame;
    m.drive(&mut r, from + 48_000);
    assert_eq!(r.r.telemetry.midi.state(), SyncState::Running);
    // Settled within a second, and then never far away.
    let mut worst = 0.0f64;
    for k in 0..400 {
        m.drive(&mut r, from + 48_000 + k * 1_200);
        worst = worst.max(behind(&m, &r).abs());
    }
    assert!(worst < 2.0, "{worst:.2} ms");
    // The other side changes its tempo.
    m.bpm = 141.0;
    m.drive(&mut r, from + 48_000 * 13);
    assert!(behind(&m, &r).abs() < 2.0, "{}", behind(&m, &r));
    assert!((r.r.telemetry.midi.bpm.get() - 141.0).abs() < 0.5);
    // Pause, move and go on.
    r.live(LiveMsg::Stop);
    m.drive(&mut r, from + 48_000 * 14);
    assert!(!r.e.seq.is_playing());
    r.live(LiveMsg::Position(12));
    r.live(LiveMsg::Continue);
    m.ticks = 12.0 * 240.0;
    m.drive(&mut r, from + 48_000 * 17);
    assert!(behind(&m, &r).abs() < 2.0, "{}", behind(&m, &r));
    // The cable is pulled.
    r.run(48_000);
    assert!(!r.e.seq.is_playing() && r.e.seq.active_notes() == 0);
    assert_eq!(r.r.telemetry.midi.state(), SyncState::NoClock);
    assert_eq!(r.r.telemetry.dropped.load(std::sync::atomic::Ordering::Relaxed), 0);
}

#[test]
fn the_first_notes_are_played_and_latency_is_made_up_for() {
    let (p, ..) = song();
    let mut r = Rig::new(&p, MidiSetup { ahead: 0.03, notes: true, ..FOLLOW });
    let mut m = Master { next: 0.0, bpm: 120.0, jitter: 0.0, rng: Rng::new(3), ticks: 0.0 };
    // Start arrives together with the very first pulse.
    r.live(LiveMsg::Start);
    m.next = 100.0;
    let mut first = vec![];
    for _ in 0..400 {
        let end = r.frame + 128;
        while m.next < r.frame as f64 {
            let at = r.at(m.next);
            r.link.live.push(Received { at, msg: LiveMsg::Clock }).unwrap();
            m.next += 1_000.0;
            m.ticks += 40.0;
        }
        first.extend(r.run(end - r.frame));
    }
    assert!(first.iter().any(|x| x.2.starts_with(&[0x99, 36])), "the first kick must not be skipped");
    m.drive(&mut r, 48_000 * 6);
    let ahead = -behind(&m, &r);
    assert!((ahead - 30.0).abs() < 1.0, "{ahead}");
    // Play pressed here waits for a pulse and then follows as well.
    r.r.commands.push(Command::Stop).ok().unwrap();
    m.drive(&mut r, 48_000 * 7);
    assert!(!r.e.seq.is_playing());
    r.r.commands.push(Command::Play { tick: 960, count_in: 1 }).ok().unwrap();
    m.drive(&mut r, 48_000 * 8);
    assert!(r.e.seq.is_playing() && r.e.seq.position() > 960 + 1_500);
    // Back on its own feet the project's tempo counts again.
    r.r.commands.push(Command::Midi(MidiSetup::default())).ok().unwrap();
    r.run(1_280);
    assert_eq!(r.e.seq.tempo(), p.tempo);
}

/// Settled on the beat of the other side for the next two seconds.
fn stays_close(m: &mut Master, r: &mut Rig, ahead: f64, what: &str) {
    let from = r.frame;
    for k in 1..80 {
        m.drive(r, from + k * 1_200);
        let off = behind(m, r) + ahead;
        assert!(r.e.seq.is_playing() && off.abs() < 3.0, "{what}: {off:.2} ms after {k}");
    }
}

#[test]
fn a_clock_held_up_on_its_way_does_no_harm() {
    let (p, ..) = song();
    for song_mode in [false, true] {
        let mut r = Rig::new(&p, FOLLOW);
        if song_mode {
            r.r.commands.push(Command::SetMode(Mode::Song)).ok().unwrap();
            r.r.commands.push(Command::Loop(Some((0, 3_840)))).ok().unwrap();
        }
        let mut m = Master { next: 0.0, bpm: 120.0, jitter: 0.5, rng: Rng::new(3), ticks: 0.0 };
        m.drive(&mut r, 24_000);
        r.live(LiveMsg::Start);
        m.ticks = 0.0;
        m.drive(&mut r, 96_000 + 24_000);
        // Six pulses are kept back and then arrive at once.
        let end = m.next + 6_000.0;
        while (r.frame as f64) < end {
            r.block();
        }
        while m.next < end {
            r.live(LiveMsg::Clock);
            m.next += 1_000.0;
            m.ticks += 40.0;
        }
        let looped = |r: &Rig, m: &Master| {
            let d = (m.tick(r.frame as f64) - r.e.seq.exact_position().unwrap()).rem_euclid(3_840.0);
            (if d > 1_920.0 { d - 3_840.0 } else { d }) * 60_000.0 / (960.0 * 120.0)
        };
        let from = r.frame;
        for k in 1..400 {
            m.drive(&mut r, from + k * 600);
            assert!(r.e.seq.is_playing(), "song mode {song_mode}: stopped after {k}");
            let off = looped(&r, &m);
            assert!(off.abs() < if k < 40 { 25.0 } else { 3.0 }, "song mode {song_mode}: {off:.2} ms after {k}");
        }
    }
}

#[test]
fn stopping_and_going_on_many_times_adds_no_error() {
    let (p, ..) = song();
    for ahead in [0.0f32, 0.05] {
        let mut r = Rig::new(&p, MidiSetup { ahead, ..FOLLOW });
        let mut m = Master { next: 0.0, bpm: 120.0, jitter: 0.3, rng: Rng::new(8), ticks: 0.0 };
        m.drive(&mut r, 48_000);
        r.live(LiveMsg::Start);
        m.ticks = 0.0;
        for k in 0..16 {
            let end = r.frame + 60_000 + k * 517;
            m.drive(&mut r, end);
            r.live(LiveMsg::Stop);
            let next = m.ticks;
            m.drive(&mut r, end + 9_000);
            assert!(!r.e.seq.is_playing());
            assert_eq!(r.e.seq.position() as f64, next, "waits at the pulse to come");
            r.live(LiveMsg::Continue);
            m.ticks = next;
        }
        let end = r.frame + 48_000;
        m.drive(&mut r, end);
        stays_close(&mut m, &mut r, ahead as f64 * 1e3, "after 16 stops");
    }
}

#[test]
fn a_new_engine_finds_its_place_again() {
    let (p, ..) = song();
    let mut r = Rig::new(&p, FOLLOW);
    let mut m = Master { next: 0.0, bpm: 133.0, jitter: 0.5, rng: Rng::new(4), ticks: 0.0 };
    m.drive(&mut r, 24_000);
    assert_eq!(r.r.telemetry.midi.place(), None);
    r.live(LiveMsg::Start);
    m.ticks = 0.0;
    m.drive(&mut r, 200_000);
    let (_, tick) = r.r.telemetry.midi.place().unwrap();
    assert_eq!(tick as f64, m.ticks - 40.0);
    // Seven pulses pass while there is no engine, and three before the new
    // one gets to know that it has to follow.
    let gap = SR as f64 * 60.0 / (24.0 * m.bpm);
    m.next += 7.0 * gap;
    m.ticks += 7.0 * 40.0;
    let mut new = Rig::new(&p, MidiSetup::default());
    (new.zero, new.frame) = (r.zero, 0);
    // Its frames count from zero again.
    let zero = m.next - 100.0;
    m.next -= zero;
    m.drive(&mut new, 3_600);
    new.r.commands.push(Command::Midi(FOLLOW)).ok().unwrap();
    new.r.commands.push(Command::Rejoin { tick: tick + 7 * CLOCK_TICKS }).ok().unwrap();
    m.drive(&mut new, 48_000);
    stays_close(&mut m, &mut new, 0.0, "after a new engine");
}

#[test]
fn receivers_start_even_if_the_loop_ends_before_the_next_sixteenth() {
    let (p, ..) = song();
    for tick in [3_500, 3_700, 3_839] {
        let mut r = Rig::new(&p, SEND);
        r.r.commands.push(Command::SetMode(Mode::Song)).ok().unwrap();
        r.r.commands.push(Command::Loop(Some((1_920, 3_840)))).ok().unwrap();
        r.r.commands.push(Command::Play { tick, count_in: 0 }).ok().unwrap();
        let sent: Vec<_> = r.run(48_000).into_iter().filter(|m| m.1 == OutPort::Clock).map(|m| m.2).collect();
        let go = sent.iter().position(|m| m[..] == [0xFB]).expect("a start");
        assert_eq!(sent.iter().filter(|m| m[..] == [0xFB]).count(), 1);
        let told = sent[..go].iter().rev().find(|m| m[0] == 0xF2).unwrap();
        assert_eq!(told[1], if tick == 3_500 { 15 } else { 8 }, "{tick}: {sent:?}");
    }
}
