//! M6 at engine level: stems, parts of a song, recording to samples, macros
//! and the controls that act on the whole mix.
use pf_engine::*;
use pf_model::*;
use pf_rtcheck::{CheckedAlloc, section, violations};
use std::sync::Arc;
use std::sync::atomic::Ordering::Relaxed;

#[global_allocator]
static ALLOC: CheckedAlloc = CheckedAlloc;

const SR: u32 = 48_000;
type Frames = Vec<[f32; 2]>;

fn opts(scene_bars: u32, tail_seconds: f32) -> RenderOptions {
    RenderOptions { rate: SR, tail_seconds, scene_bars, part: None }
}
/// Largest difference between two recordings, in dB below full scale.
fn apart(a: &[[f32; 2]], b: &[[f32; 2]]) -> f32 {
    assert_eq!(a.len(), b.len());
    let d = a.iter().flatten().zip(b.iter().flatten()).map(|(a, b)| (a - b).abs()).fold(0.0, f32::max);
    20.0 * d.max(1e-9).log10()
}
fn rms(x: &[[f32; 2]]) -> f32 {
    (x.iter().flatten().map(|v| v * v).sum::<f32>() / (2 * x.len().max(1)) as f32).sqrt()
}

/// Drums, bass and chords with sends, an insert and a sidechain.
fn song() -> Project {
    let mut p = Project::empty();
    let d = p.add_track("Drums", Instrument::new(InstrumentKind::Drum)).unwrap();
    let b = p.add_track("Bass", Instrument::new(InstrumentKind::Bass)).unwrap();
    let c = p.add_track("Chords", Instrument::new(InstrumentKind::Poly)).unwrap();
    let ids: Vec<_> = p.tracks.iter().map(|t| t.patterns[0].id).collect();
    for s in 0..16 {
        p.add_note(d, ids[0], Note::new(s * STEP, STEP, [0, 3, 1, 3][s as usize % 4]));
        p.add_note(b, ids[1], Note::new(s * STEP, STEP, 36 + (s % 5) as u8));
    }
    for k in [60, 63, 67] {
        p.add_note(c, ids[2], Note::new(0, 12 * STEP, k));
    }
    p.tracks[2].strip[strip::SEND_A] = 0.4;
    p.tracks[1].strip[strip::SEND_B] = 0.3;
    p.tracks[1].strip[strip::PAN] = -0.4;
    let e = Effect::new(SlotId(p.fresh()), EffectKind::Chorus);
    p.tracks[2].effects.push(e);
    let mut e = Effect::new(SlotId(p.fresh()), EffectKind::Sidechain);
    e.key = Some(d);
    p.tracks[1].effects.push(e);
    let scene = p.scenes[0].id;
    for (bars, repeats) in [(1, 2), (2, 1), (1, 3)] {
        let id = SectionId(p.fresh());
        p.song.push(Section { id, scene, kind: SectionKind::Main, bars, repeats });
    }
    p.validate().unwrap();
    p
}

struct Stems {
    tracks: Vec<Frames>,
    returns: Vec<Frames>,
    mix: Frames,
}
fn stems(p: &Project, o: &RenderOptions) -> Stems {
    let mut s = Stems { tracks: vec![vec![]; p.tracks.len()], returns: vec![vec![]; NUM_RETURNS], mix: vec![] };
    let r = render_stems(
        p,
        o,
        |_| true,
        |x| {
            s.tracks.iter_mut().zip(x.tracks).for_each(|(v, t)| v.extend(t));
            s.returns.iter_mut().zip(x.returns).for_each(|(v, t)| v.extend(t));
            s.mix.extend(x.mix);
            true
        },
    )
    .unwrap();
    for v in s.tracks.iter().chain(&s.returns).chain([&s.mix]) {
        assert_eq!(v.len() as u64, r.total_frames);
    }
    s
}
fn sum(s: &Stems) -> Frames {
    let mut out = vec![[0.0; 2]; s.mix.len()];
    for v in s.tracks.iter().chain(&s.returns) {
        for (o, x) in out.iter_mut().zip(v) {
            *o = [o[0] + x[0], o[1] + x[1]];
        }
    }
    out
}

#[test]
fn t16_stems_add_up_to_what_enters_the_master() {
    let mut p = song();
    // With the master doing nothing, that is the mix itself.
    p.master.effects.clear();
    let s = stems(&p, &opts(1, 1.0));
    assert!(s.tracks.iter().chain(&s.returns).all(|t| rms(t) > 1e-3), "every stem has sound");
    assert!(apart(&sum(&s), &s.mix) < -120.0, "{}", apart(&sum(&s), &s.mix));
    // The limiter is not linear and looks ahead, so then they differ, but
    // stay aligned: at a low level it has nothing to do.
    let mut p = song();
    p.tracks.iter_mut().for_each(|t| t.strip[strip::VOLUME] -= 24.0);
    let s = stems(&p, &opts(1, 1.0));
    assert!(apart(&sum(&s), &s.mix) < -100.0, "{}", apart(&sum(&s), &s.mix));
    let mut p = song();
    p.tracks.iter_mut().for_each(|t| t.strip[strip::VOLUME] = 6.0);
    let s = stems(&p, &opts(1, 1.0));
    assert!(apart(&sum(&s), &s.mix) > -20.0, "a working limiter does change the sum");
}

#[test]
fn a_stem_render_contains_the_ordinary_mix() {
    let mut p = song();
    p.tracks[0].mute = true;
    p.performance.position.filter = -0.3;
    for o in [opts(1, 0.7), RenderOptions { part: Some((1, 2)), ..opts(1, 0.0) }] {
        let s = stems(&p, &o);
        assert!(s.mix == render(&p, &o, |_| true).unwrap().frames);
        assert!(s.tracks[0].iter().flatten().all(|x| *x == 0.0), "muted tracks are silent");
    }
    let mut n = 0;
    let stopped = render_stems(
        &p,
        &opts(1, 0.0),
        |_| true,
        |_| {
            n += 1;
            n < 2
        },
    );
    assert!(stopped.is_none() && n == 2, "can be canceled");
}

#[test]
fn part_of_a_song_is_cut_out_of_the_whole() {
    // Short dry sounds, so nothing rings into the part from before it.
    let mut p = Project::empty();
    p.master.effects.clear();
    let t = p.add_track("Hats", Instrument::new(InstrumentKind::Drum)).unwrap();
    for name in ["A", "B"] {
        let id = PatternId(p.fresh());
        p.tracks[0].patterns.push(Pattern::new(id, name, 16));
    }
    let ids: Vec<_> = p.tracks[0].patterns.iter().map(|p| p.id).collect();
    for (i, id) in ids.iter().enumerate() {
        for s in (0..12).step_by(i + 2) {
            p.add_note(t, *id, Note::new(s * STEP, STEP, 3));
        }
        let scene = SceneId(p.fresh());
        p.scenes.push(Scene { id: scene, name: "s".into(), slots: [(t, *id)].into() });
        let section = SectionId(p.fresh());
        let (bars, repeats) = [(1, 3), (2, 2), (3, 1)][i];
        p.song.push(Section { id: section, scene, kind: SectionKind::Main, bars, repeats });
    }
    p.tempo_marks =
        vec![TempoMark { bar: 2, tempo: Tempo::from_bpm(90.0) }, TempoMark { bar: 6, tempo: Tempo::from_bpm(133.3) }];
    p.validate().unwrap();
    let whole = render(&p, &opts(1, 0.0), |_| true).unwrap();
    let song = PlaySong::compile(&p);
    let bar = |b: u32| song.song_sample(b as u64 * p.sig.bar_ticks() as u64, SR) as usize;
    assert_eq!(whole.frames.len(), bar(10));
    for (from, n) in [(0, 10), (0, 1), (1, 1), (2, 3), (4, 2), (5, 4), (8, 2), (9, 50)] {
        let o = RenderOptions { part: Some((from, n)), ..opts(1, 0.0) };
        let r = render(&p, &o, |_| true).unwrap();
        let (a, b) = (bar(from), bar((from + n).min(10)));
        assert!((r.frames.len() as i64 - (b - a) as i64).abs() <= 1, "{from} {n}");
        assert_eq!(r.music_frames, music_frames(&p, &o));
        // Hits agree to a sample; only noise differs, so compare the events.
        let hits = |t: &[Traced], from: u64, to: u64| -> Vec<u64> {
            t.iter().filter(|t| t.on.is_some() && (from..to).contains(&t.sample)).map(|t| t.sample - from).collect()
        };
        let (x, y) = (hits(&r.trace, 0, u64::MAX), hits(&whole.trace, a as u64, b as u64));
        assert_eq!(x.len(), y.len(), "{from} {n}");
        assert!(x.iter().zip(&y).all(|(x, y)| x.abs_diff(*y) <= 1), "{from} {n}");
    }
    let o = RenderOptions { part: Some((10, 4)), ..opts(1, 0.0) };
    assert!(render(&p, &o, |_| true).unwrap().frames.is_empty(), "past the end there is nothing");
}

#[test]
fn a_recorded_track_plays_back_as_it_was() {
    let p = song();
    let (scene, bass) = (p.scenes[0].id, p.tracks[1].id);
    let mut dry = p.clone();
    dry.tracks[1].effects.clear();
    let ticks = dry.tracks[1].patterns[0].len_ticks() as u64;
    let data = bounce(&dry, scene, Bounce::Track(bass), ticks, SR, 1.0).unwrap();
    assert_eq!(data.frames.len(), 96_000 + 48_000);
    // Muting or soloing something does not matter to the recording.
    let mut quiet = dry.clone();
    quiet.tracks[1].mute = true;
    quiet.tracks[0].solo = true;
    assert!(bounce(&quiet, scene, Bounce::Track(bass), ticks, SR, 1.0).unwrap().frames == data.frames);

    let mut q = dry.clone();
    q.song.clear();
    let asset = Asset { id: AssetId(0), name: "Bass".into(), source: String::new(), hash: String::new(), data: None };
    let new = q.add_recording(scene, Some(bass), Asset { data: Some(Arc::new(data)), ..asset }).unwrap();
    q.validate().unwrap();
    assert_eq!(q.track(bass), dry.track(bass), "the original is kept as it was");
    let slots = &q.scene(scene).unwrap().slots;
    assert!(!slots.contains_key(&bass) && slots.contains_key(&new) && slots.len() == 3);
    let only = |p: &Project, t: TrackId| {
        let mut p = p.clone();
        p.song.clear();
        p.tracks.iter_mut().for_each(|x| {
            x.mute = false;
            x.solo = x.id == t;
        });
        render(&p, &opts(2, 0.0), |_| true).unwrap().frames
    };
    let (a, b) = (only(&dry, bass), only(&q, new));
    assert!(rms(&a) > 0.01);
    // The first pass; later ones start free-running oscillators elsewhere.
    assert!(apart(&a[..95_000], &b[..95_000]) < -45.0, "{}", apart(&a[..95_000], &b[..95_000]));
    // Everything together contains more than one track.
    let all = bounce(&p, scene, Bounce::Mix, ticks, SR, 0.0).unwrap();
    assert!(rms(&all.frames) > rms(&a));
    assert!(bounce(&p, scene, Bounce::Track(TrackId(999)), ticks, SR, 0.0).is_none());
    assert!(bounce(&p, scene, Bounce::Mix, ticks, SR, 700.0).is_none(), "longer than a sample may be");
}

fn play(e: &mut Engine, frames: usize) -> Frames {
    let mut out = vec![0.0; frames * 2];
    for b in out.chunks_mut(256) {
        section(|| e.process(b));
    }
    out.as_chunks::<2>().0.to_vec()
}

#[test]
fn performance_controls_work_live_without_touching_the_heap() {
    let mut p = song();
    p.song.clear();
    let bass = Place::Track(p.tracks[1].id);
    for (place, target, amount) in [
        (bass, Target::Inst(synth::CUTOFF as u16), 0.6),
        (bass, Target::Fx { slot: 0, param: 0 }, 0.5),
        (Place::Return(0), Target::Fx { slot: 0, param: 1 }, 0.3),
        (Place::Master, Target::Strip(strip::VOLUME as u8), -0.2),
    ] {
        assert!(p.performance.set_route(0, Route { place, target, amount }));
    }
    let (mut e, r) = Engine::new(&p, SR);
    let mut s = Syncer::new(r, &p, SR);
    let mut live = Live::default();
    e.handle(Command::Play { tick: 0, count_in: 0 });
    let before = violations();
    let mut set = |live: &Live, e: &mut Engine| {
        assert!(s.sync(&live.apply(&p)));
        play(e, 48_000)
    };
    let plain = set(&live, &mut e);
    let mut v = live.position(&p);
    v.filter = -0.8;
    live.set_position(&p, v);
    let dull = set(&live, &mut e);
    assert!(rms(&dull) < rms(&plain) * 0.8);
    live.bypass = true;
    let back = set(&live, &mut e);
    assert!((rms(&back[24_000..]) / rms(&plain[24_000..]) - 1.0).abs() < 0.2, "bypass restores the sound");
    live.bypass = false;
    live.reset();
    for i in 0..20 {
        let mut v = live.position(&p);
        v.macros[0] = i as f32 / 19.0;
        v.filter = (i as f32).sin();
        v.division = i % DIVISIONS.len() as u8;
        live.set_position(&p, v);
        live.repeating = i % 3 != 0;
        live.set_mute(&p.tracks[0], (i % 2 == 0, false));
        let y = set(&live, &mut e);
        assert!(y.iter().flatten().all(|x| x.is_finite() && x.abs() <= 1.0));
    }
    assert_eq!(violations(), before);
}

#[test]
fn a_macro_sounds_the_same_live_in_a_new_engine_and_in_a_render() {
    let mut p = song();
    p.song.clear();
    let r = Route { place: Place::Track(p.tracks[2].id), target: Target::Inst(synth::CUTOFF as u16), amount: -0.4 };
    p.performance.set_route(3, r);
    let still = render(&p, &opts(1, 0.0), |_| true).unwrap().frames;
    p.performance.position.macros[3] = 0.8;
    let turned = render(&p, &opts(1, 0.0), |_| true).unwrap().frames;
    assert!(still != turned);
    // By hand: the same position of the knob itself.
    let mut q = p.clone();
    q.performance.position.macros[3] = 0.0;
    let spec = q.spec_at(r.place, r.target).unwrap();
    let v = spec.from_norm(spec.to_norm(q.value_at(r.place, r.target).unwrap()) - 0.32);
    q.set_at(r.place, r.target, v);
    assert!(apart(&render(&q, &opts(1, 0.0), |_| true).unwrap().frames, &turned) < -80.0);
}

#[test]
fn repeats_of_the_mix_stay_on_the_beat() {
    // One kick per beat; repeating a sixteenth turns it into four.
    let mut p = Project::empty();
    p.master.effects.clear();
    let t = p.add_track("Kick", Instrument::new(InstrumentKind::Drum)).unwrap();
    let id = p.tracks[0].patterns[0].id;
    for b in 0..4 {
        p.add_note(t, id, Note::new(b * PPQ, STEP, 5));
    }
    let (mut e, r) = Engine::new(&p, SR);
    let mut s = Syncer::new(r, &p, SR);
    e.handle(Command::Play { tick: 0, count_in: 0 });
    play(&mut e, 24_000 + 1_500);
    let mut live = Live::default();
    live.repeating = true;
    assert!(s.sync(&live.apply(&p)));
    let y = play(&mut e, 40_000);
    let loud = |from: usize| rms(&y[from - 1_500..from - 1_500 + 1_000]);
    for n in 1..6 {
        assert!(loud(n * 6_000) > 0.05, "a hit on sixteenth {n}");
        assert!(rms(&y[n * 6_000 - 1_500 - 900..n * 6_000 - 1_500 - 100]) < loud(n * 6_000) * 0.2);
    }
}

#[test]
fn the_display_gets_the_output_only_when_it_asks() {
    let mut p = song();
    p.song.clear();
    for rate in [44_100, 96_000, 192_000] {
        let (mut e, _r) = Engine::new(&p, rate);
        e.handle(Command::Play { tick: 0, count_in: 0 });
        play(&mut e, 9_600);
        let t = e.telemetry.clone();
        let mut x = vec![[1.0; 2]; 1_024];
        t.scope.latest(&mut x);
        assert!(x.iter().flatten().all(|v| *v == 0.0));
        t.scope.wanted.store(true, Relaxed);
        let y = play(&mut e, 9_600);
        t.scope.latest(&mut x);
        assert!(t.scope.rate() <= 48_000);
        if rate == 44_100 {
            assert!(x[..] == y[9_600 - 1_024..], "the newest frames, in order");
        } else {
            assert!((rms(&x) / rms(&y[9_600 - 1_024 * (rate as usize / 48_000)..]) - 1.0).abs() < 0.1);
        }
    }
}
