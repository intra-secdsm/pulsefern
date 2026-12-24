//! Whole-engine behaviour: determinism (T12), real-time safety (part of T09
//! and T14), parameter precedence, mixing and live edits.
use pf_engine::*;
use pf_model::*;
use pf_rtcheck::{CheckedAlloc, section, violations};

#[global_allocator]
static ALLOC: CheckedAlloc = CheckedAlloc;

const SR: u32 = 48_000;

fn rms(x: &[[f32; 2]]) -> f32 {
    (x.iter().map(|f| f[0] * f[0] + f[1] * f[1]).sum::<f32>() / (2 * x.len().max(1)) as f32).sqrt()
}

/// Drums, bass, chords and every effect: busy enough to exercise all paths.
fn busy() -> Project {
    let mut p = Project::empty();
    let d = p.add_track("Drums", Instrument::new(InstrumentKind::Drum)).unwrap();
    let b = p.add_track("Bass", Instrument::new(InstrumentKind::Bass)).unwrap();
    let c = p.add_track("Chords", Instrument::new(InstrumentKind::Poly)).unwrap();
    let ids: Vec<_> = p.tracks.iter().map(|t| t.patterns[0].id).collect();
    for s in 0..16 {
        if s % 4 == 0 {
            p.add_note(d, ids[0], Note::new(s * STEP, STEP, 0));
        }
        p.add_note(d, ids[0], Note::new(s * STEP, STEP, 3 + (s % 2) as u8));
        let mut n = Note::new(s * STEP, STEP, 36 + (s % 5) as u8);
        n.glide = s % 3 == 0;
        n.prob = 80;
        n.set_lock(Target::Inst(synth::CUTOFF as u16), Some(300.0 + 200.0 * s as f32));
        n.set_lock(Target::Strip(strip::SEND_B as u8), Some(0.5));
        p.add_note(b, ids[1], n);
    }
    for k in [60, 63, 67, 70] {
        p.add_note(c, ids[2], Note::new(0, 12 * STEP, k));
    }
    for (i, k) in EffectKind::ALL.into_iter().enumerate() {
        let mut e = Effect::new(SlotId(p.fresh()), k);
        e.key = (k == EffectKind::Sidechain).then_some(d);
        p.tracks[i % 3].effects.push(e);
    }
    p.tracks[2].strip[strip::SEND_A] = 0.4;
    p.tracks[2].patterns[0].automation.push(AutoLane {
        target: Target::Inst(synth::CUTOFF as u16),
        points: vec![AutoPoint { tick: 0, value: 200.0 }, AutoPoint { tick: 3839, value: 6_000.0 }],
    });
    // The newer synths, each with every kind of modulator at work.
    let sample = AssetId(p.fresh());
    let frames = (0..24_000).map(|i| [(i as f32 * 0.03).sin() * 0.5; 2]).collect();
    let data = Some(std::sync::Arc::new(SampleData { rate: SR, frames }));
    p.assets.push(Asset { id: sample, name: "s".into(), source: String::new(), hash: String::new(), data });
    for kind in [InstrumentKind::Fm, InstrumentKind::Wavetable, InstrumentKind::Granular] {
        let mut i = Instrument::new(kind);
        i.sample = kind.uses_sample().then_some(sample);
        use modulation::source::*;
        let own = voice::OWN + 1;
        for (s, (from, to)) in
            [(LFO, voice::CUTOFF), (ENV, own), (VELOCITY, voice::RESONANCE), (RANDOM, voice::TUNE), (MACRO1, own)]
                .into_iter()
                .enumerate()
        {
            i.route(s, from, to, 0.1, true);
        }
        let t = p.add_track(kind.name(), i).unwrap();
        let pat = p.track(t).unwrap().patterns[0].id;
        for s in 0..8 {
            let mut n = Note::new(s * 2 * STEP, 3 * STEP, 48 + 5 * (s % 4) as u8);
            n.set_lock(Target::Inst((voice::MOD + modulation::ROUTES + modulation::AMOUNT) as u16), Some(0.4));
            p.add_note(t, pat, n);
        }
        let lane = AutoLane {
            target: Target::Inst(voice::OWN as u16 + 2),
            points: vec![AutoPoint { tick: 0, value: 0.0 }, AutoPoint { tick: 3_000, value: 1.0 }],
        };
        p.track_mut(t).unwrap().patterns[0].automation.push(lane);
    }
    p.validate().unwrap();
    p
}

fn one_note(kind: InstrumentKind) -> (Project, TrackId, PatternId) {
    let mut p = Project::empty();
    p.master.effects.clear();
    let t = p.add_track("t", Instrument::new(kind)).unwrap();
    let pid = p.tracks[0].patterns[0].id;
    p.add_note(t, pid, Note::new(0, 16 * STEP, 57)).unwrap();
    (p, t, pid)
}

fn play(e: &mut Engine, frames: usize, block: usize) -> Vec<[f32; 2]> {
    let mut out = vec![0.0; frames * 2];
    for b in out.chunks_mut(block * 2) {
        section(|| e.process(b));
    }
    out.as_chunks::<2>().0.iter().map(|f| [f[0], f[1]]).collect()
}

#[test]
fn t12_renders_repeat_exactly_and_ignore_block_size() {
    let p = busy();
    let o = RenderOptions { scene_bars: 4, ..Default::default() };
    let a = render(&p, &o, |_| true).unwrap();
    let b = render(&p, &o, |_| true).unwrap();
    assert!(a.frames == b.frames);
    assert_eq!(a.frames.len(), 4 * 96_000 + 96_000);
    assert_eq!((a.dropped, a.faults), (0, 0));
    assert!(rms(&a.frames) > 0.02);
    let live = |block| {
        let (mut e, _r) = Engine::new(&p, SR);
        e.handle(Command::Play { tick: 0, count_in: 0 });
        play(&mut e, 96_000, block)
    };
    let reference = live(128);
    for block in [127, 256, 512, 1] {
        assert!(live(block) == reference, "block {block}");
    }
    assert!(
        reference[pf_dsp::LIMITER_LATENCY..] == a.frames[..96_000 - pf_dsp::LIMITER_LATENCY],
        "offline differs from live"
    );
}

#[test]
fn callback_never_touches_the_heap() {
    let mut p = busy();
    let (mut e, r) = Engine::new(&p, SR);
    let mut s = Syncer::new(r, &p, SR);
    s.send(Command::Play { tick: 0, count_in: 1 });
    s.send(Command::Metronome(true));
    let before = violations();
    let mut rng = Rng::new(1);
    for i in 0..400 {
        // Every kind of edit, as fast as the interface could send them.
        match rng.below(12) {
            8 => {
                let id = p.tracks[i % p.tracks.len()].id;
                let all = p.tracks.iter_mut().flat_map(|t| &mut t.effects);
                all.filter(|e| e.kind == EffectKind::Sidechain).for_each(|e| e.key = Some(id));
            }
            9 => {
                let t = &mut p.tracks[i % 6].instrument;
                let to = rng.below(t.kind.specs().len());
                t.route(rng.below(6), rng.below(14), to, rng.unit() * 2.0 - 1.0, rng.chance(0.5));
            }
            10 => {
                let t = &mut p.tracks[3 + i % 3].instrument;
                let id = rng.below(t.params.len());
                let v = t.kind.specs()[id].from_norm(rng.unit());
                t.set_param(id as u16, v);
            }
            0 => p.tracks[1].instrument.set_param(synth::CUTOFF as u16, 100.0 + i as f32 * 10.0),
            1 => p.tracks[0].mute ^= true,
            2 => p.tracks[2].solo ^= true,
            3 => p.tempo = Tempo::from_bpm(60.0 + rng.unit() as f64 * 200.0),
            4 => {
                let (t, pid) = (p.tracks[0].id, p.tracks[0].patterns[0].id);
                p.add_note(t, pid, Note::new(rng.below(16) as u32 * STEP, STEP, rng.below(12) as u8));
            }
            5 => p.tracks.swap(0, 1),
            6 => p.tracks[0].effects.reverse(),
            7 => {
                if p.tracks.len() > 6 {
                    let id = p.tracks[6].id;
                    p.remove_track(id);
                } else {
                    let id = p.tracks[1].id;
                    p.duplicate_track(id);
                }
            }
            _ => {
                s.send(Command::NoteOn { track: 1, pitch: 50, vel: 100 });
                s.send(Command::Seek(rng.below(3840) as u64));
            }
        }
        assert!(s.sync(&p));
        let y = play(&mut e, 700, 128);
        assert!(y.iter().flatten().all(|x| x.is_finite() && x.abs() <= 1.0));
    }
    s.send(Command::Panic);
    play(&mut e, 700, 128);
    assert_eq!(violations() - before, 0, "heap use inside the callback");
}

#[test]
fn t09_stop_and_seek_leave_no_stuck_notes() {
    let p = busy();
    for how in 0..3 {
        let (mut e, _r) = Engine::new(&p, SR);
        e.handle(Command::Play { tick: 0, count_in: 0 });
        play(&mut e, 30_011, 128);
        assert!(e.active_voices() > 0);
        match how {
            0 => e.handle(Command::Stop),
            1 => e.handle(Command::Pause),
            _ => {
                e.handle(Command::Seek(1_000));
                play(&mut e, 5_000, 128);
                e.handle(Command::Stop);
            }
        }
        play(&mut e, SR as usize * 4, 128);
        assert_eq!((e.active_voices(), e.seq.active_notes()), (0, 0), "case {how}");
    }
}

#[test]
fn panic_silences_everything_quickly() {
    let (mut e, _r) = Engine::new(&busy(), SR);
    e.handle(Command::Play { tick: 0, count_in: 0 });
    play(&mut e, 60_000, 128);
    e.handle(Command::Stop);
    e.handle(Command::Panic);
    play(&mut e, 2_400, 128);
    assert!(rms(&play(&mut e, 4_800, 128)) < 1e-4);
}

#[test]
fn precedence_is_lock_then_automation_then_base() {
    let (mut p, _, _) = one_note(InstrumentKind::Poly);
    let vol = Target::Strip(strip::VOLUME as u8);
    let level = |p: &Project| {
        let r = render(p, &RenderOptions { scene_bars: 2, ..Default::default() }, |_| true).unwrap();
        20.0 * rms(&r.frames[48_000..90_000]).log10()
    };
    let base = level(&p);
    p.tracks[0].patterns[0]
        .automation
        .push(AutoLane { target: vol, points: vec![AutoPoint { tick: 0, value: -12.0 }] });
    let auto = level(&p);
    assert!((base - auto - 12.0).abs() < 0.2, "{base} {auto}");
    p.tracks[0].patterns[0].notes[0].set_lock(vol, Some(-6.0));
    let lock = level(&p);
    assert!((base - lock - 6.0).abs() < 0.2);
    p.tracks[0].patterns[0].automation.clear();
    p.tracks[0].patterns[0].notes[0].locks.clear();
    assert!((level(&p) - base).abs() < 0.01);
    assert_eq!(p.tracks[0].strip[strip::VOLUME], 0.0, "playback must not rewrite the project");
}

#[test]
fn mixer_controls_do_what_they_say() {
    let (mut p, t, _) = one_note(InstrumentKind::Bass);
    let go = |p: &Project| {
        render(p, &RenderOptions { scene_bars: 1, tail_seconds: 0.0, ..Default::default() }, |_| true).unwrap()
    };
    let dry = go(&p);
    p.track_mut(t).unwrap().strip[strip::VOLUME] = -6.0;
    let ratio = rms(&dry.frames) / rms(&go(&p).frames);
    assert!((ratio - 1.995).abs() < 0.02, "{ratio}");
    p.track_mut(t).unwrap().strip[strip::PAN] = -1.0;
    let y = go(&p);
    assert!(y.frames.iter().all(|f| f[1].abs() < 1e-6) && rms(&y.frames) > 0.01);
    p.track_mut(t).unwrap().mute = true;
    // Gates start open and close smoothly, so skip the first moments.
    assert!(rms(&go(&p).frames[4_800..]) < 1e-5);
    p.track_mut(t).unwrap().mute = false;
    p.add_track("other", Instrument::new(InstrumentKind::Poly)).unwrap();
    p.tracks[1].solo = true;
    assert!(rms(&go(&p).frames[4_800..]) < 1e-5);
    p.tracks[0].solo = true;
    assert!(rms(&go(&p).frames) > 0.01);
}

#[test]
fn sends_are_post_fader() {
    let (mut p, ..) = one_note(InstrumentKind::Poly);
    p.tracks[0].strip[strip::SEND_A] = 1.0;
    p.tracks[0].strip[strip::VOLUME] = -60.0;
    let r = render(&p, &RenderOptions { scene_bars: 1, ..Default::default() }, |_| true).unwrap();
    assert!(rms(&r.frames[4_800..]) < 1e-5);
}

#[test]
fn edits_during_playback_match_a_fresh_start() {
    // After arbitrary edits the synced engine must agree with one built anew.
    let mut p = busy();
    let (mut e, r) = Engine::new(&p, SR);
    let mut s = Syncer::new(r, &p, SR);
    p.tracks.swap(0, 2);
    p.tracks[1].mute = true;
    p.tracks[0].instrument.set_param(synth::CUTOFF as u16, 900.0);
    p.tracks[2].instrument.set_param(drum::TUNE as u16, 5.0);
    p.master.strip[strip::VOLUME] = -3.0;
    assert!(s.sync(&p));
    let level = |e: &mut Engine| {
        e.handle(Command::Stop);
        play(e, SR as usize * 6, 256);
        e.handle(Command::Play { tick: 0, count_in: 0 });
        rms(&play(e, 96_000, 256))
    };
    let a = level(&mut e);
    let (mut f, _r) = Engine::new(&p, SR);
    let b = level(&mut f);
    assert!((a / b - 1.0).abs() < 0.02, "{a} vs {b}");
}

#[test]
fn song_render_length_matches_the_arrangement() {
    let mut p = busy();
    let scene = p.scenes[0].id;
    for bars in [1, 2] {
        let id = SectionId(p.fresh());
        p.song.push(Section { id, scene, kind: SectionKind::Main, bars, repeats: 2 });
    }
    p.tempo_marks.push(TempoMark { bar: 3, tempo: Tempo::from_bpm(150.0) });
    let r = render(&p, &RenderOptions { tail_seconds: 1.0, ..Default::default() }, |_| true).unwrap();
    assert_eq!(r.music_frames, 3 * 96_000 + 3 * 76_800);
    assert_eq!(r.frames.len() as u64, r.music_frames + 48_000);
    assert!(r.trace.iter().filter(|t| t.on.is_some()).all(|t| t.sample < r.music_frames));
    let ons = r.trace.iter().filter(|t| t.on.is_some()).count();
    assert_eq!(ons, r.trace.len() - ons, "every note must be released");
}

/// A kick on every beat and a held bass with a sidechain listening to it.
fn pumping() -> (Project, TrackId, TrackId) {
    let mut p = Project::empty();
    p.master.effects.clear();
    let kick = p.add_track("Kick", Instrument::new(InstrumentKind::Drum)).unwrap();
    let bass = p.add_track("Bass", Instrument::new(InstrumentKind::Bass)).unwrap();
    let ids: Vec<_> = p.tracks.iter().map(|t| t.patterns[0].id).collect();
    for b in 0..4 {
        p.add_note(kick, ids[0], Note::new(b * PPQ, STEP, 0));
    }
    p.add_note(bass, ids[1], Note::new(0, 16 * STEP, 45));
    p.tracks[1].instrument.set_param(synth::A_SUSTAIN as u16, 1.0);
    let mut e = Effect::new(SlotId(p.fresh()), EffectKind::Sidechain);
    e.key = Some(kick);
    p.tracks[1].effects.push(e);
    (p, kick, bass)
}
fn bar(p: &Project) -> Vec<[f32; 2]> {
    render(p, &RenderOptions { scene_bars: 1, tail_seconds: 0.0, ..Default::default() }, |_| true).unwrap().frames
}
/// How far the bass drops shortly after the second beat, against just before it.
fn dip(p: &Project) -> f32 {
    let y = bar(p);
    20.0 * (rms(&y[25_000..26_400]) / rms(&y[21_600..23_900])).log10()
}

#[test]
fn a_sidechain_hears_its_track_wherever_that_is() {
    let (mut p, kick, bass) = pumping();
    // The kick drives the bass even while it is muted itself.
    p.track_mut(kick).unwrap().mute = true;
    let first = bar(&p);
    assert!(dip(&p) < -4.0, "{}", dip(&p));
    p.tracks.swap(0, 1);
    assert!(bar(&p) == first, "the order of the tracks must not matter");
    p.track_mut(bass).unwrap().effects[0].key = None;
    assert!(dip(&p).abs() < 1.0);
}

#[test]
fn sidechains_follow_edits_during_playback() {
    let (mut p, kick, bass) = pumping();
    p.track_mut(kick).unwrap().mute = true;
    let (mut e, r) = Engine::new(&p, SR);
    let mut s = Syncer::new(r, &p, SR);
    let mut now = |p: &Project| {
        assert!(s.sync(p));
        e.handle(Command::Stop);
        play(&mut e, 48_000, 128);
        e.handle(Command::Play { tick: 0, count_in: 0 });
        let y = play(&mut e, 96_000, 128);
        20.0 * (rms(&y[25_000..26_400]) / rms(&y[21_600..23_900])).log10()
    };
    assert!(now(&p) < -4.0);
    p.track_mut(bass).unwrap().effects[0].key = None;
    assert!(now(&p).abs() < 1.0, "the source was taken away");
    p.track_mut(bass).unwrap().effects[0].key = Some(kick);
    p.tracks.insert(0, p.tracks[0].clone());
    p.remove_track(kick);
    assert!(p.track(bass).unwrap().effects[0].key.is_none(), "deleting a track disconnects its listeners");
    let (q, ..) = pumping();
    p = q;
    p.track_mut(kick).unwrap().mute = true;
    p.add_track("More", Instrument::new(InstrumentKind::Fm)).unwrap();
    p.tracks.rotate_right(1);
    assert!(now(&p) < -4.0, "tracks moved");
    // On the return and master busses too.
    p.track_mut(bass).unwrap().effects.clear();
    let mut fx = Effect::new(SlotId(p.fresh()), EffectKind::Sidechain);
    fx.key = Some(kick);
    p.master.effects.push(fx);
    p.validate().unwrap();
    assert!(now(&p) < -4.0, "master");
}
