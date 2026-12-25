//! Every starter is checked as notes and as sound.
mod common;

use common::*;
use pf_model::*;
use std::collections::{BTreeMap, BTreeSet, HashSet};

/// Run a check on every starter and report all problems at once.
fn each_starter(check: impl Fn(&str, &Project) -> Vec<String> + Sync) {
    let bad: Vec<String> = parallel(&all_starters(), |(name, p)| {
        check(name, p).into_iter().map(|m| format!("{name}: {m}")).collect::<Vec<_>>()
    })
    .concat();
    assert!(bad.is_empty(), "\n{}", bad.join("\n"));
}

fn patterns<'a>(p: &'a Project, s: &'a Scene) -> impl Iterator<Item = (&'a Track, &'a Pattern)> {
    s.slots.iter().filter_map(|(t, x)| p.track(*t).and_then(|t| Some((t, t.pattern(*x)?))))
}

/// Where in the first two bars each track (or drum lane) starts a note.
fn onsets(p: &Project, s: &Scene, drums_only: bool) -> BTreeSet<(u64, u8, u32)> {
    let mut out = BTreeSet::new();
    let end = p.sig.bar_ticks() * 2;
    for (t, x) in patterns(p, s) {
        let break_track = t.instrument.preset.contains("Chops");
        if drums_only && !t.instrument.is_drum() && !break_track {
            continue;
        }
        for k in 0..end.div_ceil(x.len_ticks()) {
            for n in x.notes.iter().filter(|n| n.start < x.len_ticks()) {
                let at = n.start + k * x.len_ticks();
                if at < end {
                    out.insert((if drums_only { 0 } else { t.id.0 }, n.pitch, at / 60));
                }
            }
        }
    }
    out
}

/// Share of elements the two sets do not have in common.
fn distance<T: Ord>(a: &BTreeSet<T>, b: &BTreeSet<T>) -> f64 {
    1.0 - a.intersection(b).count() as f64 / a.union(b).count().max(1) as f64
}

#[test]
fn songs_are_arranged_from_distinct_scenes() {
    each_starter(|name, p| {
        let mut bad = vec![];
        if let Err(e) = p.validate() {
            bad.push(e);
        }
        let genre = Genre::from_name(&p.genre);
        if name != "Demo" && genre.map(|g| g.bpm()) != Some(p.tempo.bpm()) {
            bad.push("wrong genre or tempo".into());
        }
        let used: HashSet<_> = p.song.iter().map(|s| s.scene).collect();
        if used.len() < 4 || used.len() != p.scenes.len() {
            bad.push(format!("song uses {} of {} scenes", used.len(), p.scenes.len()));
        }
        let kinds: HashSet<_> = p.song.iter().map(|s| s.kind.name()).collect();
        for k in ["Intro", "Breakdown"] {
            if !kinds.contains(k) {
                bad.push(format!("no {k}"));
            }
        }
        let bar = p.sig.bar_ticks();
        let seconds = p.song_bars() as f64 * bar as f64 / PPQ as f64 * 60.0 / p.tempo.bpm();
        if !(60.0..=125.0).contains(&seconds) {
            bad.push(format!("lasts {seconds:.0} s"));
        }
        // Patterns of whole bars should not be cut off by the end of a section.
        for s in &p.song {
            for (t, x) in p.scene(s.scene).into_iter().flat_map(|c| patterns(p, c)) {
                let len = x.len_ticks();
                if len % bar == 0 && s.bars * bar % len != 0 {
                    bad.push(format!("{} {} is cut off after {} bars", t.name, x.name, s.bars));
                }
            }
        }
        for (i, a) in p.scenes.iter().enumerate() {
            for b in &p.scenes[i + 1..] {
                let d = distance(&onsets(p, a, false), &onsets(p, b, false));
                if d < 0.3 {
                    bad.push(format!("scenes {} and {} differ by only {d:.2}", a.name, b.name));
                }
            }
        }
        for t in &p.tracks {
            for x in t.patterns.iter().filter(|x| p.pattern_uses(x.id) == 0) {
                bad.push(format!("{} {} is never used", t.name, x.name));
            }
        }
        bad
    });
}

#[test]
fn genres_differ_in_rhythm() {
    // The busiest beat of each starter, compared as positions, not in time.
    let beats: Vec<_> = all_starters()
        .iter()
        .map(|(n, p)| {
            let busiest = p.scenes.iter().map(|s| onsets(p, s, true)).max_by_key(BTreeSet::len);
            (n.clone(), busiest.unwrap_or_default())
        })
        .collect();
    for (i, (a, x)) in beats.iter().enumerate() {
        for (b, y) in &beats[i + 1..] {
            let d = distance(x, y);
            assert!(d > 0.25, "{a} and {b} share a drum pattern ({d:.2})");
        }
    }
}

/// Ticks for which two notes sound a minor ninth (or its compounds) apart.
fn clashes(p: &Project, s: &Scene) -> BTreeMap<(String, String), u32> {
    let end = p.scene_bars(s.id) * p.sig.bar_ticks();
    let mut notes = vec![];
    for (t, x) in patterns(p, s).filter(|(t, _)| t.instrument.sample.is_none() && !t.instrument.is_drum()) {
        for k in 0..end.div_ceil(x.len_ticks()) {
            let at = k * x.len_ticks();
            notes.extend(x.notes.iter().map(|n| (at + n.start, at + n.end().min(x.len_ticks()), n.pitch, &t.name)));
        }
    }
    let mut out = BTreeMap::new();
    for (a, b, low, x) in &notes {
        for (c, d, high, y) in &notes {
            let together = b.min(d).saturating_sub(*a.max(c));
            if high > low && high - low > 1 && (high - low) % 12 == 1 && together > 0 {
                *out.entry((x.to_string(), y.to_string())).or_default() += together;
            }
        }
    }
    out
}

#[test]
fn harmony_has_no_long_clashes() {
    each_starter(|name, p| {
        let mut bad = vec![];
        // The dominant of the trip-hop progression is a G7b9 on purpose.
        let limit = if name == "Trip-hop" { PPQ } else { PPQ / 2 };
        for s in &p.scenes {
            let bars = p.scene_bars(s.id);
            for ((a, b), ticks) in clashes(p, s) {
                // Passing notes are fine; more than an eighth per bar is not.
                if ticks > bars * limit {
                    let beats = ticks as f32 / PPQ as f32;
                    bad.push(format!("{}: {a} against {b} for {beats} beats in {bars} bars", s.name));
                }
            }
        }
        bad
    });
}

/// Song without its limiter, so that nothing hides behind it.
fn unlimited(p: &Project) -> Project {
    let mut p = p.clone();
    p.master.effects.retain(|e| e.kind != EffectKind::Limiter);
    p
}

#[test]
fn songs_sound_balanced() {
    each_starter(|name, p| {
        let mut bad = vec![];
        let out = peak_db(&play(p, 0.0).frames);
        if out > -0.2 {
            bad.push(format!("the limited output peaks at {out:.2} dB"));
        }
        let r = play(&unlimited(p), 6.0);
        if r.faults > 0 || r.dropped > 0 || r.frames.iter().flatten().any(|x| !x.is_finite()) {
            bad.push(format!("{} faults, {} dropped notes", r.faults, r.dropped));
        }
        let song = &r.frames[..r.music_frames as usize];
        let level = loudness(song);
        if !(-19.0..=-13.0).contains(&level) {
            bad.push(format!("loudness {level:.1}"));
        }
        // Peaks above the limiter's ceiling must be rare and small.
        let over = song.iter().filter(|x| x[0].abs().max(x[1].abs()) > 0.966).count() as f64 / song.len() as f64;
        if over > 0.001 || peak_db(song) > 4.0 {
            bad.push(format!("peak {:.1} dB, {:.3} % of the time over", peak_db(song), over * 100.0));
        }
        let b = bands(song);
        let bass = b[0].max(b[1]).max(b[2]);
        let mids = b[4].max(b[5]);
        if bass - mids < if name == "Ambient" { -6.0 } else { 3.0 } {
            bad.push(format!("thin: bass {bass:.0} dB, mids {mids:.0} dB"));
        }
        if b[8] < -56.0 || b[8] > -25.0 {
            bad.push(format!("treble at {:.0} dB", b[8]));
        }
        let mean = |c: usize| song.iter().map(|x| x[c] as f64).sum::<f64>() / song.len() as f64;
        if mean(0).abs().max(mean(1).abs()) > 0.01 {
            bad.push("has a constant offset".into());
        }
        let tail = peak_db(&r.frames[r.frames.len() - RATE as usize / 4..]);
        if tail > if name == "Ambient" { -30.0 } else { -45.0 } {
            bad.push(format!("still at {tail:.0} dB after the end"));
        }
        bad
    });
}

#[test]
fn every_track_and_scene_can_be_heard() {
    each_starter(|_, p| {
        let mut bad = vec![];
        let m = medley(&unlimited(p));
        let all = play(&m, 0.0).frames;
        let level = loudness(&all);
        let bars = all.len() / m.scenes.len();
        let mut prints = vec![];
        for (s, f) in m.scenes.iter().zip(all.chunks(bars)) {
            let d = loudness(f) - level;
            if !(-11.0..=4.0).contains(&d) {
                bad.push(format!("scene {} is {d:+.1} LU from the average", s.name));
            }
            let mut print = bands(f).to_vec();
            print.extend(f.chunks(bars / 64).map(rms_db));
            prints.push(print);
        }
        for i in 0..prints.len() {
            for j in i + 1..prints.len() {
                let d =
                    prints[i].iter().zip(&prints[j]).map(|(a, b)| (a - b).abs()).sum::<f64>() / prints[i].len() as f64;
                if d < 1.0 {
                    bad.push(format!("scenes {} and {} sound alike ({d:.1} dB)", m.scenes[i].name, m.scenes[j].name));
                }
            }
        }
        for t in &m.tracks {
            let d = loudness(&play(&only(&m, t.id), 0.0).frames) - level;
            // Surface noise and distant textures may sit far back.
            let floor = if t.instrument.preset == "Vinyl Bed" { -28.0 } else { -19.0 };
            if !(floor..=0.5).contains(&d) {
                bad.push(format!("{} is {d:+.1} LU against the mix", t.name));
            }
        }
        bad
    });
}

/// The macros every song comes with rest at zero, do something when turned,
/// and stay within the limits even all together.
#[test]
fn macros_are_ready_to_play() {
    each_starter(|_, p| {
        let mut bad = vec![];
        let mut m = medley(p);
        // The two fullest scenes, where most tracks play.
        m.song.sort_by_key(|s| std::cmp::Reverse(p.scene(s.scene).map_or(0, |x| x.slots.len())));
        m.song.truncate(2);
        if p.performance.position != Position::default() {
            bad.push("macros do not rest at zero".into());
        }
        let rest = play(&m, 0.0).frames;
        let n = p.performance.macros.iter().filter(|m| !m.routes.is_empty()).count();
        for i in (0..=n).filter(|_| n == 4) {
            // The last round turns all of them up.
            for k in 0..n {
                m.performance.position.macros[k] = if i == n || i == k { 1.0 } else { 0.0 };
            }
            let r = play(&m, 0.0);
            let change = r.frames.iter().zip(&rest).map(|(a, b)| [a[0] - b[0], a[1] - b[1]]).collect::<Vec<_>>();
            let (d, name) = (rms_db(&change) - rms_db(&rest), p.performance.macros.get(i).map_or("all", |m| &m.name));
            if d < -30.0 || peak_db(&r.frames) > 0.0 || r.faults > 0 {
                bad.push(format!("{name}: change {d:.0} dB, peak {:.1} dB", peak_db(&r.frames)));
            }
        }
        if n != 4 {
            bad.push(format!("{n} macros are set up"));
        }
        bad
    });
}

#[test]
fn starters_are_reproducible() {
    for g in [Genre::Jungle, Genre::Idm] {
        let (a, b) = (pf_content::starter(g), pf_content::starter(g));
        assert!(a == b, "{}", g.name());
        assert!(play(&medley(&a), 0.0).frames == play(&medley(&b), 0.0).frames, "{}", g.name());
    }
}

#[test]
fn scenes_leave_room() {
    each_starter(|_, p| {
        let mut bad = vec![];
        for s in &p.scenes {
            let c = crowding(p, s);
            // Three parts may each go their own way, but only if none rushes.
            if c.irregular.len() > 3 || (c.irregular.len() == 3 && c.attacks > 23.0) {
                bad.push(format!("{} is crowded, {:.0} attacks a bar: {}", s.name, c.attacks, c.irregular.join(", ")));
            }
            let beat = s.slots.iter().filter_map(|(t, x)| p.track(*t)?.pattern(*x).map(|x| (t, x)));
            let beat = beat.filter(|(t, _)| p.track(**t).is_some_and(|t| t.instrument.is_drum()));
            let kicks = beat.flat_map(|(_, x)| &x.notes).filter(|n| n.pitch == 0).count();
            if kicks > 0 && c.backbeat < 0.75 {
                bad.push(format!("{} keeps a backbeat in {:.0} % of its bars", s.name, c.backbeat * 100.0));
            }
        }
        bad
    });
}

/// Odd loop lengths may move a part against the bar, but never halfway between
/// two sixteenths, where every hit sounds late. Triplets and rolls are fine.
#[test]
fn loops_stay_on_the_grid() {
    each_starter(|_, p| {
        let mut bad = vec![];
        for s in &p.scenes {
            let end = p.scene_bars(s.id) * p.sig.bar_ticks();
            for (t, x) in patterns(p, s) {
                let passes = (0..end.div_ceil(x.len_ticks())).map(|k| k * x.len_ticks());
                let hits = passes.flat_map(|at| x.notes.iter().map(move |n| at + n.start));
                let between = hits.filter(|at| *at < end && at % STEP == STEP / 2).count();
                if between > 0 {
                    bad.push(format!("{}: {between} hits of {} fall between the sixteenths", s.name, t.name));
                }
            }
        }
        bad
    });
}

/// Repeats of an echo keep to the sixteenths too. Only the IDM song, with its
/// triplets, may put them in between.
#[test]
fn echoes_stay_on_the_grid() {
    each_starter(|name, p| {
        let returns = p.returns.iter().flat_map(|b| &b.effects);
        let delays = returns.chain(p.tracks.iter().flat_map(|t| &t.effects)).filter(|e| e.kind == EffectKind::Delay);
        let div = EffectKind::Delay.specs().iter().position(|s| s.key == "div").unwrap();
        let names = delays.map(|e| params::DIVISIONS[e.params[div] as usize]);
        let off = names.filter(|d| d.1 % STEP != 0 && name != "IDM");
        off.map(|d| format!("an echo of {} falls between the sixteenths", d.0)).collect()
    });
}

/// Every hit inside a break slice sounds where the song's own grid has it,
/// swing included, whatever tempo the break was made at.
#[test]
fn breaks_follow_the_grid() {
    each_starter(|_, p| {
        let mut bad = vec![];
        let bar = p.sig.bar_ticks();
        let at = |t: u32| p.swing.warp(t as u64, bar) as f64;
        for t in &p.tracks {
            let asset = p.assets.iter().find(|a| Some(a.id) == t.instrument.sample);
            let Some(b) = asset.and_then(|a| pf_content::break_rhythm(&a.name)) else { continue };
            let tune = t.instrument.params[sampler::TUNE] as f64;
            // Ticks that one sixteenth of the sample lasts in this song.
            let step = STEP as f64 * p.tempo.bpm() / (b.bpm * 2f64.powf(tune / 12.0));
            for x in &t.patterns {
                let locked = |n: &Note, i: usize| n.lock(Target::Inst(i as u16)).is_some();
                for n in x.notes.iter().filter(|n| n.ratchet <= 1 && !locked(n, sampler::REVERSE)) {
                    let first = (n.lock(Target::Inst(sampler::OFFSET as u16)).unwrap_or(0.0) * 32.0).round() as usize;
                    let (start, end) = (at(n.start), at(n.end()));
                    for k in 0..=(n.len / STEP) as usize {
                        let sounds = start + k as f64 * step;
                        let late = (sounds - at(n.start + k as u32 * STEP)) * 60_000.0 / (p.tempo.bpm() * PPQ as f64);
                        if (0..4).any(|r| b.at(r, first + k) > 0) && sounds < end - 1.0 && late.abs() > 2.0 {
                            bad.push(format!(
                                "{} {}: step {} is {late:+.0} ms off",
                                t.name,
                                x.name,
                                n.start / STEP + k as u32
                            ));
                        }
                    }
                }
            }
        }
        bad
    });
}
