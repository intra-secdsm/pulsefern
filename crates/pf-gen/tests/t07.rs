//! T07: deterministic generation, protection, scales, ranges and genre rules.
use pf_gen::*;
use pf_model::*;
use std::collections::{BTreeMap, BTreeSet, HashSet};

fn instrument(role: Role) -> Instrument {
    Instrument::new(match role {
        Role::Drums => InstrumentKind::Drum,
        Role::Bass => InstrumentKind::Bass,
        _ => InstrumentKind::Poly,
    })
}

fn project(role: Role, steps: u32) -> (Project, TrackId, PatternId) {
    let mut p = Project::empty();
    let t = p.add_track(role.name(), instrument(role)).unwrap();
    let pat = &mut p.tracks[0].patterns[0];
    pat.steps = steps;
    let id = pat.id;
    (p, t, id)
}

fn notes(p: &Project) -> &[Note] {
    &p.tracks[0].patterns[0].notes
}

/// Everything about the notes except their ids.
fn music(p: &Project) -> Vec<Note> {
    notes(p).iter().cloned().map(|n| Note { id: NoteId(0), ..n }).collect()
}

/// Only what is plainly audible: which notes play when.
fn tune(p: &Project) -> Vec<(u32, u8)> {
    notes(p).iter().map(|n| (n.start, n.pitch)).collect()
}

fn make(role: Role, steps: u32, s: &GenSettings) -> Project {
    let (mut p, t, pat) = project(role, steps);
    generate(&mut p, t, pat, s, &Keep::default()).unwrap();
    p.validate().unwrap();
    p
}

fn all() -> impl Iterator<Item = (Genre, Role)> {
    Genre::ALL.iter().flat_map(|g| Role::ALL.map(|r| (*g, r)))
}

fn may_be_empty(g: Genre, r: Role) -> bool {
    (g, r) == (Genre::Ambient, Role::Drums)
}

#[test]
fn same_seed_gives_the_same_notes_whatever_the_id_counter() {
    for (g, role) in all() {
        let s = GenSettings::new(g, role, 42);
        let a = make(role, 64, &s);
        let (mut b, t, pat) = project(role, 64);
        for _ in 0..1000 {
            b.fresh();
        }
        // Earlier contents must not matter either.
        generate(&mut b, t, pat, &GenSettings { seed: 7, ..s }, &Keep::default()).unwrap();
        generate(&mut b, t, pat, &s, &Keep::default()).unwrap();
        assert_eq!(music(&a), music(&b), "{g:?} {role:?}");
    }
}

#[test]
fn different_seeds_give_different_tunes() {
    for (g, role) in all().filter(|(g, r)| !may_be_empty(*g, *r)) {
        for steps in [16, 64] {
            let tunes: HashSet<_> =
                (0..24).map(|seed| tune(&make(role, steps, &GenSettings::new(g, role, seed)))).collect();
            // One bar of an ambient drone leaves little to vary.
            let least = match (steps, g) {
                (16, Genre::Ambient) => 6,
                (16, _) => 10,
                _ => 18,
            };
            assert!(tunes.len() >= least, "{g:?} {role:?} {steps}: only {} distinct of 24", tunes.len());
        }
        let [a, b] = [42, 43].map(|seed| tune(&make(role, 32, &GenSettings::new(g, role, seed))));
        assert_ne!(a, b, "{g:?} {role:?}");
    }
}

#[test]
fn locked_notes_and_ranges_survive_untouched() {
    for (g, role) in all() {
        let (mut p, t, pat) = project(role, 32);
        let s = GenSettings { density: 0.8, ..GenSettings::new(g, role, 1) };
        generate(&mut p, t, pat, &s, &Keep::default()).unwrap();
        let ranges = vec![(5 * STEP, 9 * STEP), (20 * STEP + 7, 22 * STEP + 100), (300, 300), (900, 10)];
        let keep = Keep { notes: notes(&p).iter().step_by(5).map(|n| n.id).collect(), ranges };
        let inside = |n: &Note| keep.ranges.iter().any(|(a, b)| a < b && n.start < *b && n.end() > *a);
        for round in 0..6 {
            let before = notes(&p).to_vec();
            let report = if round % 2 == 0 {
                generate(&mut p, t, pat, &GenSettings { seed: 100 + round, ..s }, &keep).unwrap()
            } else {
                mutate(&mut p, t, pat, 1.0, round, &keep).unwrap()
            };
            p.validate().unwrap();
            let after = notes(&p);
            for n in before.iter().filter(|n| keep.notes.contains(&n.id) || inside(n)) {
                assert!(after.contains(n), "{g:?} {role:?} lost {n:?}");
            }
            for n in after.iter().filter(|n| inside(n)) {
                assert!(before.contains(n), "{g:?} {role:?} added {n:?}");
            }
            assert_eq!(report.kept + report.removed + report.changed, before.len());
            assert_eq!(report.kept + report.added + report.changed, after.len());
        }
    }
}

#[test]
fn refusals_explain_themselves_and_change_nothing() {
    let (mut p, t, pat) = project(Role::Bass, 16);
    let s = GenSettings::new(Genre::Trance, Role::Bass, 1);
    generate(&mut p, t, pat, &s, &Keep::default()).unwrap();
    p.tracks[0].gen_lock = true;
    let before = p.clone();
    let none = Keep::default();
    let e = Euclid { pulses: 3, steps: 8, rotation: 0 };
    let locked = GenError::Locked("Bass".into());
    assert_eq!(generate(&mut p, t, pat, &s, &none), Err(locked.clone()));
    assert_eq!(mutate(&mut p, t, pat, 1.0, 1, &none), Err(locked.clone()));
    assert_eq!(fill_euclid(&mut p, t, pat, 40, e, &none), Err(locked.clone()));
    assert_eq!(generate_scene(&mut p, before.scenes[0].id, Genre::Trance, 1, 0.5, 0.5, 0.5), Ok(vec![]));
    assert!(locked.to_string().contains("\"Bass\" is locked"));
    assert_eq!(p, before);

    p.tracks[0].gen_lock = false;
    let before = p.clone();
    let drums = GenSettings { role: Role::Drums, ..s };
    assert!(matches!(generate(&mut p, t, pat, &drums, &none), Err(GenError::WrongInstrument { .. })));
    assert_eq!(generate(&mut p, TrackId(999), pat, &s, &none), Err(GenError::MissingTrack));
    assert_eq!(generate(&mut p, t, PatternId(999), &s, &none), Err(GenError::MissingPattern));
    assert_eq!(generate_scene(&mut p, SceneId(999), Genre::Idm, 1, 0.5, 0.5, 0.5), Err(GenError::MissingScene));
    assert_eq!(p, before);
}

#[test]
fn a_locked_track_is_skipped_by_scene_generation() {
    let mut p = band(&[32; 4]);
    let scene = p.scenes[0].id;
    generate_scene(&mut p, scene, Genre::DeepHouse, 1, 0.5, 0.5, 0.5).unwrap();
    p.tracks[2].gen_lock = true;
    let before = p.clone();
    let reports = generate_scene(&mut p, scene, Genre::DeepHouse, 2, 0.5, 0.5, 0.5).unwrap();
    assert_eq!(reports.len(), 3);
    assert_eq!(p.tracks[2], before.tracks[2]);
    assert_ne!(p.tracks[1].patterns[0].notes, before.tracks[1].patterns[0].notes);
}

#[test]
fn melodic_notes_fit_every_key_and_register() {
    let limits = BTreeMap::from([(Role::Bass, 24..=60), (Role::Chords, 45..=84), (Role::Melody, 52..=96)]);
    for root in 0..12 {
        for scale in Scale::ALL {
            let key = Key { root, scale };
            for (i, (g, role)) in all().filter(|x| x.1 != Role::Drums).enumerate() {
                let (mut p, t, pat) = project(role, 64);
                p.key = key;
                let s = GenSettings { complexity: 0.9, density: 0.8, ..GenSettings::new(g, role, i as u64) };
                generate(&mut p, t, pat, &s, &Keep::default()).unwrap();
                mutate(&mut p, t, pat, 1.0, 3, &Keep::default()).unwrap();
                assert!(!notes(&p).is_empty());
                for n in notes(&p) {
                    assert!(key.contains(n.pitch), "{g:?} {role:?} {key:?}: {}", note_name(n.pitch));
                    // Mutation may stretch the register a little.
                    let r = &limits[&role];
                    assert!((r.start() - 5..=r.end() + 5).contains(&n.pitch), "{g:?} {role:?} {}", n.pitch);
                }
            }
        }
    }
}

/// Steps on which any lane of `model` plays in each bar, ignoring ghosts.
fn steps(p: &Project, model: DrumModel) -> Vec<BTreeSet<u32>> {
    let lanes = &p.tracks[0].instrument.lanes;
    let mut bars = vec![BTreeSet::new(); p.tracks[0].patterns[0].len_ticks().div_ceil(3840) as usize];
    for n in notes(p).iter().filter(|n| lanes[n.pitch as usize].model == model && n.vel > 66) {
        bars[n.start as usize / 3840].insert(n.start % 3840 / STEP);
    }
    bars
}

#[test]
fn genre_rhythm_rules_hold_at_every_setting() {
    use Genre::*;
    let four = [
        DetroitTechno,
        AcidTechno,
        ChicagoHouse,
        DeepHouse,
        Trance,
        ProgressiveHouse,
        Industrial,
        MinimalTechno,
        Hardcore,
    ];
    let broken = [Electro, DrumAndBass, Jungle, Dubstep, UkGarage, Breakbeat, Idm, Downtempo, TripHop];
    let backbeat = [ChicagoHouse, Trance, Electro, DrumAndBass, UkGarage, Breakbeat, Synthwave, Industrial];
    for &g in Genre::ALL {
        for seed in 0..40 {
            for level in [0.0, 0.5, 1.0] {
                let s = GenSettings { density: level, complexity: level, ..GenSettings::new(g, Role::Drums, seed) };
                let p = make(Role::Drums, 64, &s);
                let (kick, snare, clap) =
                    (steps(&p, DrumModel::Kick), steps(&p, DrumModel::Snare), steps(&p, DrumModel::Clap));
                for bar in 0..4 {
                    let ctx = format!("{g:?} seed {seed} level {level} bar {bar}: {:?} {:?}", kick[bar], snare[bar]);
                    let has = |k: &BTreeSet<u32>, want: &[u32]| want.iter().all(|s| k.contains(s));
                    if four.contains(&g) {
                        assert!(has(&kick[bar], &[0, 4, 8, 12]), "{ctx}");
                    }
                    // Fills may add kicks to the last bar.
                    if broken.contains(&g) && bar < 3 && (g != Idm || bar % 2 == 0) {
                        assert!(kick[bar].contains(&0) && !has(&kick[bar], &[0, 4, 8, 12]), "{ctx}");
                    }
                    if backbeat.contains(&g) {
                        assert!(has(&snare[bar], &[4, 12]) || has(&clap[bar], &[4, 12]), "{ctx}");
                    }
                    match g {
                        Dubstep => {
                            assert!(snare[bar].contains(&8) && !snare[bar].contains(&4), "{ctx}");
                            assert!(bar == 3 || !snare[bar].contains(&12), "{ctx}");
                        }
                        UkGarage => {
                            assert!(!kick[bar].contains(&4) && !kick[bar].contains(&8), "{ctx}");
                            assert!(kick[bar].contains(&10), "{ctx}");
                        }
                        Ambient => assert!(kick[bar].is_empty() && snare[bar].is_empty(), "{ctx}"),
                        _ => {}
                    }
                }
            }
        }
    }
    let silent =
        (0..40).filter(|seed| notes(&make(Role::Drums, 64, &GenSettings::new(Ambient, Role::Drums, *seed))).is_empty());
    assert!(silent.count() > 5);
}

#[test]
fn trance_and_hardcore_bass_stay_off_the_kick() {
    for g in [Genre::Trance, Genre::Hardcore] {
        for seed in 0..30 {
            let density = seed as f32 / 29.0;
            let p = make(Role::Bass, 32, &GenSettings { density, ..GenSettings::new(g, Role::Bass, seed) });
            assert!(notes(&p).iter().all(|n| n.start % PPQ != 0), "{g:?} {seed}");
        }
    }
}

#[test]
fn acid_bass_slides_and_accents() {
    let count = |g: Genre, f: fn(&Note) -> bool| -> usize {
        (0..20)
            .map(|seed| {
                notes(&make(Role::Bass, 32, &GenSettings::new(g, Role::Bass, seed))).iter().filter(|n| f(n)).count()
            })
            .sum()
    };
    assert!(count(Genre::AcidTechno, |n| n.glide) > 60);
    assert!(count(Genre::AcidTechno, |n| n.accent) > 60);
    assert_eq!(count(Genre::Trance, |n| n.glide), 0);
    // A slide only ties when the note before it is still held.
    let p = make(Role::Bass, 32, &GenSettings::new(Genre::AcidTechno, Role::Bass, 42));
    for w in notes(&p).windows(2).filter(|w| w[1].glide) {
        assert!(w[0].end() as i32 + w[0].micro as i32 >= w[1].start as i32 + w[1].micro as i32);
    }
}

#[test]
fn density_only_adds_drum_hits_and_variation_zero_repeats_bars() {
    for &g in Genre::ALL {
        for seed in 0..10 {
            let s = GenSettings { complexity: 0.0, ..GenSettings::new(g, Role::Drums, seed) };
            let hits = |density| {
                let p = make(Role::Drums, 16, &GenSettings { density, ..s });
                let lanes = &p.tracks[0].instrument.lanes;
                let open: Vec<u32> = notes(&p)
                    .iter()
                    .filter(|n| lanes[n.pitch as usize].model == DrumModel::OpenHat)
                    .map(|n| n.start)
                    .collect();
                // An open hat replaces the closed one, so count them together.
                let hat = |n: &Note| if open.contains(&n.start) && n.pitch == 4 { 3 } else { n.pitch };
                notes(&p).iter().map(|n| (n.start, hat(n))).collect::<BTreeSet<_>>()
            };
            let mut last = BTreeSet::new();
            for density in [0.0, 0.3, 0.5, 0.8, 1.0] {
                let now = hits(density);
                assert!(now.is_superset(&last), "{g:?} {seed} {density}");
                last = now;
            }
        }
        let s = GenSettings { variation: 0.0, complexity: 0.0, ..GenSettings::new(g, Role::Drums, 5) };
        let p = make(Role::Drums, 64, &s);
        let half = |a: u32| -> Vec<_> {
            // Euclidean percussion may run in its own cycle.
            tune(&p).into_iter().filter(|(t, lane)| t / 7680 == a && *lane <= 4).map(|(t, l)| (t % 7680, l)).collect()
        };
        assert_eq!(half(0), half(1), "{g:?}");
    }
}

/// Every genre, role, seed and awkward pattern shape gives a valid project.
#[test]
fn sweep_of_meters_grids_and_extreme_settings() {
    let sig = |num, den| TimeSig { num, den };
    let shapes = [
        (16, STEP, sig(4, 4)),
        (64, STEP, sig(4, 4)),
        (14, STEP, sig(7, 8)),
        (28, STEP, sig(7, 8)),
        (3, STEP, sig(4, 4)),
        (5, STEP, sig(5, 4)),
        (12, STEP, sig(3, 4)),
        (24, STEP, sig(6, 8)),
        (12, 320, sig(4, 4)),
        (24, 160, sig(4, 4)),
        (4, PPQ, sig(4, 4)),
        (256, 30, sig(4, 4)),
        (256, 3840, sig(12, 8)),
        (256, STEP, sig(2, 4)),
        (1, 30, sig(1, 16)),
        (37, 77, sig(11, 16)),
        (1, 3840, sig(16, 2)),
    ];
    let levels = [0.0, 0.5, 1.0, -3.0, f32::NAN, f32::INFINITY];
    for (g, role) in all() {
        let (mut p, t, pat) = project(role, 16);
        for seed in 0..340u64 {
            let (steps, step_ticks, sig) = shapes[seed as usize % shapes.len()];
            p.sig = sig;
            p.swing.permille = [500, 620, 750][seed as usize % 3];
            p.key = Key { root: (seed % 12) as u8, scale: Scale::ALL[seed as usize / 3 % 12] };
            let q = &mut p.tracks[0].patterns[0];
            (q.steps, q.step_ticks) = (steps, step_ticks);
            q.notes.clear();
            let pick = |k: u64| levels[(hash64(&[seed, k]) % 6) as usize];
            let s = GenSettings { genre: g, role, seed, density: pick(0), complexity: pick(1), variation: pick(2) };
            generate(&mut p, t, pat, &s, &Keep::default()).unwrap();
            p.validate().unwrap_or_else(|e| panic!("{s:?} {steps}x{step_ticks} {sig:?}: {e}"));
            let len = steps * step_ticks;
            assert!(role == Role::Drums || !notes(&p).is_empty(), "{s:?}");
            for n in notes(&p) {
                assert!(n.start % step_ticks == 0 && n.end() <= len, "{s:?} {n:?}");
            }
            let mut seen = HashSet::new();
            assert!(notes(&p).iter().all(|n| seen.insert((n.start, n.pitch))), "{s:?} doubled a note");
            mutate(&mut p, t, pat, pick(3), seed, &Keep::default()).unwrap();
            p.validate().unwrap();
        }
    }
}

#[test]
fn odd_meters_keep_the_beat() {
    let kicks = |num, den, steps, step_ticks| -> Vec<u32> {
        let (mut p, t, pat) = project(Role::Drums, steps);
        p.sig = TimeSig { num, den };
        p.tracks[0].patterns[0].step_ticks = step_ticks;
        let s = GenSettings { density: 0.0, ..GenSettings::new(Genre::Trance, Role::Drums, 1) };
        generate(&mut p, t, pat, &s, &Keep::default()).unwrap();
        notes(&p).iter().filter(|n| n.pitch == 0).map(|n| n.start / step_ticks).collect()
    };
    // The short last beat of 7/8 restarts the count at the bar line.
    assert_eq!(kicks(7, 8, 28, STEP), [0, 4, 8, 12, 14, 18, 22, 26]);
    assert_eq!(kicks(5, 4, 20, STEP), [0, 4, 8, 12, 16]);
    assert_eq!(kicks(6, 8, 24, STEP), [0, 6, 12, 18]);
    assert_eq!(kicks(4, 4, 12, 320), [0, 3, 6, 9]);
    assert_eq!(kicks(4, 4, 3, STEP), [0]);

    // Two-beat bars are paired, so a half-time snare still arrives.
    let (mut p, t, pat) = project(Role::Drums, 16);
    p.sig = TimeSig { num: 2, den: 4 };
    let s = GenSettings::new(Genre::Dubstep, Role::Drums, 1);
    generate(&mut p, t, pat, &s, &Keep::default()).unwrap();
    assert!(steps(&p, DrumModel::Snare)[0].contains(&8));
}

#[test]
fn custom_kits_only_receive_lanes_they_have() {
    use DrumModel::*;
    for &g in Genre::ALL {
        for models in [&[ClosedHat, Snare, Kick][..], &[Kick], &[Clap, Kick, Tom, Tom, Tom], &[Cowbell]] {
            for seed in 0..20 {
                let (mut p, t, pat) = project(Role::Drums, 32);
                p.tracks[0].instrument.lanes = models.iter().map(|m| DrumLane::new(m.name(), *m, &[])).collect();
                let s = GenSettings { density: 0.9, complexity: 0.9, ..GenSettings::new(g, Role::Drums, seed) };
                generate(&mut p, t, pat, &s, &Keep::default()).unwrap();
                p.validate().unwrap();
                assert!(notes(&p).iter().all(|n| (n.pitch as usize) < models.len()));
                // The kick lane is found by what it is, not where it is.
                if g != Genre::Ambient && models.contains(&Kick) {
                    assert!(steps(&p, Kick)[0].contains(&0), "{g:?}");
                }
            }
        }
    }
}

#[test]
fn genres_differ_measurably() {
    // Average onset profile per part, plus articulation, over many seeds.
    let features = |g: Genre| -> Vec<f32> {
        let mut v = vec![0.0; 16 * 14];
        for role in Role::ALL {
            for seed in 0..30 {
                let p = make(role, 32, &GenSettings::new(g, role, seed));
                for n in notes(&p) {
                    let row = if role == Role::Drums { n.pitch as usize } else { 11 + role as usize - 1 };
                    v[row * 16 + (n.start / STEP % 16) as usize] += 1.0 / 60.0;
                }
            }
        }
        v
    };
    let all: Vec<_> = Genre::ALL.iter().map(|g| (g, features(*g))).collect();
    let mut closest = (f32::MAX, String::new());
    for (i, (a, x)) in all.iter().enumerate() {
        for (b, y) in &all[..i] {
            let d = x.iter().zip(y).map(|(x, y)| (x - y).powi(2)).sum::<f32>().sqrt();
            if d < closest.0 {
                closest = (d, format!("{a:?} / {b:?}"));
            }
        }
    }
    println!("closest genres: {closest:?}");
    assert!(closest.0 > 1.0, "{closest:?}");
}

/// Drums, bass, chords and melody with the given pattern lengths.
fn band(steps: &[u32; 4]) -> Project {
    let mut p = Project::empty();
    for (role, steps) in Role::ALL.into_iter().zip(steps) {
        p.add_track(role.name(), instrument(role));
        p.tracks.last_mut().unwrap().patterns[0].steps = *steps;
    }
    p
}

#[test]
fn scene_parts_agree_on_harmony_even_with_different_loop_lengths() {
    for lengths in [[16, 64, 64, 64], [16, 16, 64, 32], [16, 32, 64, 64], [16, 12, 16, 64]] {
        for &g in Genre::ALL {
            for seed in 0..12 {
                let mut p = band(&lengths);
                let scene = p.scenes[0].id;
                let reports = generate_scene(&mut p, scene, g, seed, 0.6, 0.6, 0.5).unwrap();
                p.validate().unwrap();
                assert_eq!(reports.len(), 4);
                let part = |i: usize| &p.tracks[i].patterns[0];
                let sounding = |i: usize, t: u32| {
                    let len = part(i).len_ticks();
                    part(i).notes.iter().filter(move |n| (n.start..n.end()).contains(&(t % len)))
                };
                // Where a bass note starts on a downbeat, it is a root the
                // chord track can sound together with: never a semitone clash
                // against more than its own chord colour.
                for bar in 0..4 {
                    let t = bar * 3840;
                    let len = part(1).len_ticks();
                    let Some(b) = part(1).notes.iter().find(|n| n.start == t % len && t % len % 3840 == 0) else {
                        continue;
                    };
                    let pcs: Vec<u8> = sounding(2, t).map(|n| n.pitch % 12).collect();
                    assert!(
                        pcs.is_empty() || pcs.contains(&(b.pitch % 12)),
                        "{g:?} {seed} {lengths:?} bar {bar}: bass {} under {pcs:?}",
                        note_name(b.pitch)
                    );
                }
            }
        }
    }
}

#[test]
fn bass_follows_the_kick_of_a_locked_drum_track() {
    let spots = [5, 7, 10, 13];
    let bass_on_spots = |kicks: &[u32]| -> usize {
        let count = |seed| {
            let mut p = band(&[16; 4]);
            let (t, pat, scene) = (p.tracks[0].id, p.tracks[0].patterns[0].id, p.scenes[0].id);
            for k in kicks {
                p.add_note(t, pat, Note::new(k * STEP, STEP, 0)).unwrap();
            }
            p.tracks[0].gen_lock = true;
            generate_scene(&mut p, scene, Genre::Breakbeat, seed, 0.5, 0.5, 0.5).unwrap();
            p.tracks[1].patterns[0].notes.iter().filter(|n| spots.contains(&(n.start / STEP))).count()
        };
        (0..60).map(count).sum()
    };
    let (with, without) = (bass_on_spots(&spots), bass_on_spots(&[0]));
    assert!(with > without + 10, "{with} against {without}");
}

#[test]
fn separately_generated_parts_match_the_scene() {
    let mut whole = band(&[64; 4]);
    let scene = whole.scenes[0].id;
    generate_scene(&mut whole, scene, Genre::Synthwave, 9, 0.5, 0.5, 0.5).unwrap();
    let mut single = band(&[64; 4]);
    for (i, role) in Role::ALL.into_iter().enumerate() {
        let (t, pat) = (single.tracks[i].id, single.tracks[i].patterns[0].id);
        generate(&mut single, t, pat, &GenSettings::new(Genre::Synthwave, role, 9), &Keep::default()).unwrap();
    }
    let bare = |p: &Project| -> Vec<Vec<(u32, u32, u8)>> {
        p.tracks.iter().map(|t| t.patterns[0].notes.iter().map(|n| (n.start, n.len, n.pitch)).collect()).collect()
    };
    assert_eq!(bare(&whole), bare(&single));
}

#[test]
fn doubled_tracks_get_different_parts() {
    let mut p = band(&[32; 4]);
    for role in [Role::Drums, Role::Melody] {
        p.add_track(role.name(), instrument(role));
        p.tracks.last_mut().unwrap().patterns[0].steps = 32;
    }
    let scene = p.scenes[0].id;
    generate_scene(&mut p, scene, Genre::DetroitTechno, 3, 0.7, 0.7, 0.5).unwrap();
    p.validate().unwrap();
    let kicks = |i: usize| p.tracks[i].patterns[0].notes.iter().filter(|n| n.pitch == 0).count();
    assert!(kicks(0) >= 8);
    assert_eq!(kicks(4), 0, "a second kit must not double the kick");
    assert_ne!(p.tracks[3].patterns[0].notes, p.tracks[5].patterns[0].notes);
}

#[test]
fn mutation_is_repeatable_and_keeps_identity() {
    for (g, role) in all().filter(|(g, r)| !may_be_empty(*g, *r)) {
        let (mut p, t, pat) = project(role, 64);
        let s = GenSettings { density: 0.7, ..GenSettings::new(g, role, 5) };
        generate(&mut p, t, pat, &s, &Keep::default()).unwrap();
        let original = p.clone();
        let run = |amount, seed| {
            let mut q = original.clone();
            let r = mutate(&mut q, t, pat, amount, seed, &Keep::default()).unwrap();
            q.validate().unwrap();
            (q, r)
        };
        let (still, r) = run(0.0, 1);
        assert_eq!((notes(&still), r.kept), (notes(&original), notes(&original).len()));
        let (a, r) = run(0.3, 1);
        assert_eq!(music(&a), music(&run(0.3, 1).0));
        assert_ne!(music(&a), music(&original), "{g:?} {role:?}");
        assert!((r.kept + 1) * 10 >= notes(&original).len() * 6, "{g:?} {role:?} {r:?}");
        assert_ne!(music(&a), music(&run(0.3, 2).0), "{g:?} {role:?}");
        let (b, _) = run(1.0, 1);
        if role == Role::Drums {
            let on =
                |p: &Project, m| steps(p, m).iter().map(|b| b.iter().filter(|s| **s % 4 == 0).count()).sum::<usize>();
            assert_eq!(on(&b, DrumModel::Kick), on(&original, DrumModel::Kick), "{g:?}");
        }
    }
}

#[test]
fn hidden_notes_survive() {
    let (mut p, t, pat) = project(Role::Bass, 16);
    let hidden = p.add_note(t, pat, Note::new(20 * STEP, STEP, 40)).unwrap();
    let s = GenSettings::new(Genre::Electro, Role::Bass, 1);
    let r = generate(&mut p, t, pat, &s, &Keep::default()).unwrap();
    assert_eq!((r.kept, r.removed), (1, 0));
    mutate(&mut p, t, pat, 1.0, 1, &Keep::default()).unwrap();
    assert_eq!(p.tracks[0].patterns[0].note(hidden).unwrap().start, 20 * STEP);
}

#[test]
fn euclid_matches_published_patterns() {
    let show = |k, n| euclid(k, n, 0).iter().map(|h| if *h { 'x' } else { '.' }).collect::<String>();
    // Toussaint, "The Euclidean Algorithm Generates Traditional Musical Rhythms".
    for (k, n, want) in [
        (1, 4, "x..."),
        (2, 3, "x.x"),
        (2, 5, "x.x.."),
        (3, 4, "x.xx"),
        (3, 5, "x.x.x"),
        (3, 7, "x.x.x.."),
        (3, 8, "x..x..x."),
        (4, 7, "x.x.x.x"),
        (4, 9, "x.x.x.x.."),
        (4, 11, "x..x..x..x."),
        (5, 6, "x.xxxx"),
        (5, 7, "x.xx.xx"),
        (5, 8, "x.xx.xx."),
        (5, 9, "x.x.x.x.x"),
        (5, 11, "x.x.x.x.x.."),
        (5, 16, "x..x..x..x..x..."),
        (7, 8, "x.xxxxxx"),
        (4, 16, "x...x...x...x..."),
    ] {
        assert_eq!(show(k, n), want, "E({k},{n})");
    }
    assert_eq!(
        (show(0, 4), show(4, 4), show(9, 4), show(0, 0)),
        ("....".into(), "xxxx".into(), "xxxx".into(), "".into())
    );
    let mut later = euclid(3, 8, 0);
    later.rotate_right(2);
    assert_eq!(euclid(3, 8, 2), later);
    assert_eq!(euclid(3, 8, -6), later);
    for n in 1..33 {
        for k in 0..=n {
            let e = euclid(k, n, 5);
            assert_eq!((e.len(), e.iter().filter(|h| **h).count()), (n as usize, k as usize));
        }
    }
}

#[test]
fn euclidean_fill_replaces_one_lane() {
    let (mut p, t, pat) = project(Role::Drums, 16);
    generate(&mut p, t, pat, &GenSettings::new(Genre::Trance, Role::Drums, 1), &Keep::default()).unwrap();
    let others = |p: &Project| notes(p).iter().filter(|n| n.pitch != 5).cloned().collect::<Vec<_>>();
    let before = others(&p);
    let e = Euclid { pulses: 3, steps: 8, rotation: 1 };
    let r = fill_euclid(&mut p, t, pat, 5, e, &Keep::default()).unwrap();
    let hits = |p: &Project| notes(p).iter().filter(|n| n.pitch == 5).map(|n| n.start / STEP).collect::<Vec<_>>();
    assert_eq!((hits(&p), r.added), (vec![1, 4, 7, 9, 12, 15], 6));
    assert_eq!(others(&p), before);
    let keep = Keep { notes: vec![], ranges: vec![(0, 8 * STEP)] };
    fill_euclid(&mut p, t, pat, 5, Euclid { pulses: 1, steps: 4, rotation: 0 }, &keep).unwrap();
    assert_eq!(hits(&p), [1, 4, 7, 8, 12]);
    assert_eq!(fill_euclid(&mut p, t, pat, 12, e, &keep), Err(GenError::MissingLane(12)));
    fill_euclid(&mut p, t, pat, 5, Euclid { pulses: 0, steps: 0, rotation: 3 }, &Keep::default()).unwrap();
    assert!(hits(&p).is_empty());
    p.validate().unwrap();
}

#[test]
fn roles_are_guessed_from_kind_name_and_content() {
    let guess = |kind, name: &str| {
        let mut p = Project::empty();
        p.add_track(name, Instrument::new(kind));
        guess_role(&p.tracks[0])
    };
    assert_eq!(guess(InstrumentKind::Drum, "Bass drum"), Role::Drums);
    assert_eq!(guess(InstrumentKind::Bass, "Track 2"), Role::Bass);
    assert_eq!(guess(InstrumentKind::Bass, "Lead"), Role::Melody);
    assert_eq!(guess(InstrumentKind::Poly, "Sub bass"), Role::Bass);
    assert_eq!(guess(InstrumentKind::Poly, "Warm pad"), Role::Chords);
    assert_eq!(guess(InstrumentKind::Sampler, "Pluck"), Role::Melody);
    assert_eq!(guess(InstrumentKind::Poly, "Track 5"), Role::Chords);

    let mut p = Project::empty();
    let t = p.add_track("Track 5", Instrument::new(InstrumentKind::Poly)).unwrap();
    let pat = p.tracks[0].patterns[0].id;
    for i in 0..4 {
        p.add_note(t, pat, Note::new(i * STEP, STEP, 60)).unwrap();
    }
    assert_eq!(guess_role(&p.tracks[0]), Role::Melody);
    p.tracks[0].arp.on = true;
    assert_eq!(guess_role(&p.tracks[0]), Role::Chords);
}
