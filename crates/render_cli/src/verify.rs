//! Acceptance checks that need neither a device nor a listener.
use crate::fixtures;
use crate::host;
use crate::trace::{Ev, Rig, ons, pcm_hash, play};
use pf_engine::{RenderOptions, music_frames, render, render_stems};
use pf_model::*;
use pf_project::{MidiNote, MidiScope, WavFormat, export_midi, import_sample, read_midi, write_wav};
use serde_json::{Value, json};
use std::collections::HashMap;

const RATE: u32 = 48_000;
const BLOCKS: [u32; 4] = [127, 128, 256, 512];

/// A failed check says why; a passed one gives its measurements.
type Check = Result<(String, Value), String>;

macro_rules! ensure {
    ($ok:expr, $($why:tt)+) => {
        let ok: bool = $ok;
        if !ok {
            return Err(format!($($why)+));
        }
    };
}

/// Every trigger has exactly one later release, and nothing is left sounding.
fn balanced(events: &[Ev]) -> Result<(), String> {
    let mut open = HashMap::new();
    for e in events {
        if e.on.is_some() {
            ensure!(open.insert(e.id, e.sample).is_none(), "note {} triggered twice", e.id);
        } else {
            let on = open.remove(&e.id);
            ensure!(on.is_some_and(|s| s <= e.sample), "release without trigger at {}", e.sample);
        }
    }
    ensure!(open.is_empty(), "{} notes never released", open.len());
    Ok(())
}

fn onsets(events: &[Ev]) -> Vec<u64> {
    ons(events).map(|e| e.sample).collect()
}

fn t02() -> Check {
    let p = fixtures::open("timing")?.project;
    let frames = music_frames(&p, &RenderOptions { rate: RATE, ..Default::default() });
    ensure!(frames == 4 * 96_000, "four bars last {frames} samples");
    let ideal: Vec<u64> = (0..64).map(|i| i * 6_000).collect();
    let mut first: Option<(Vec<Ev>, String)> = None;
    for b in BLOCKS {
        let mut r = Rig::new(&p, RATE);
        r.run(frames, b);
        r.run(1, 1);
        ensure!(onsets(&r.events) == ideal, "wrong event times with blocks of {b}");
        balanced(&r.events)?;
        let audio = play(&p, RATE, frames as usize, b as usize);
        // The rendered impulses must sit where the trace says they are.
        let heard: Vec<u64> = (0..audio.len())
            .filter(|&i| {
                audio[i][0].abs() > 1e-4 && audio[i.saturating_sub(2_000)..i].iter().all(|f| f[0].abs() <= 1e-4)
            })
            .map(|i| i as u64)
            .collect();
        ensure!(heard.len() == 64, "{} impulses heard instead of 64", heard.len());
        ensure!(heard.iter().zip(&ideal).all(|(h, i)| h.abs_diff(*i) <= 1), "impulses displaced with blocks of {b}");
        let now = (r.events, pcm_hash(&audio));
        ensure!(*first.get_or_insert_with(|| now.clone()) == now, "blocks of {b} change the result");
    }
    let hash = first.map(|f| f.1);
    Ok((
        "64 events at multiples of 6000; events and audio identical at every block size".into(),
        json!({ "block_sizes": BLOCKS, "events": 64, "audio_sha256": hash }),
    ))
}

fn t03() -> Check {
    let mut p = fixtures::open("timing")?.project;
    p.song.clear();
    p.tempo = Tempo::from_bpm(137.0);
    let total = RATE as u64 * 3_600;
    let mut r = Rig::new(&p, RATE);
    r.run(total, 512);
    let on = onsets(&r.events);
    // Step i belongs at i * 60 * 48000 / (137 * 4) samples.
    let (num, den) = (60 * RATE as u64, 137 * 4);
    let expected = (total * den).div_ceil(num);
    ensure!(on.len() as u64 == expected, "{} events instead of {expected}", on.len());
    let err = |(i, t): (usize, &u64)| (t * den).abs_diff(i as u64 * num) as f64 / den as f64;
    let worst = on.iter().enumerate().map(err).fold(0.0, f64::max);
    ensure!(worst <= 1.0, "an event is {worst:.3} samples off");
    r.release();
    balanced(&r.events)?;
    Ok((
        format!("{} events in one hour at 137 BPM; largest error {worst:.3} samples", on.len()),
        json!({ "events": on.len(), "expected_events": expected, "max_error_samples": worst }),
    ))
}

fn t04() -> Check {
    let timing = fixtures::open("timing")?.project;
    let mut p = timing.clone();
    p.tempo_marks = vec![TempoMark { bar: 1, tempo: Tempo::from_bpm(150.0) }];
    let mut bars = vec![];
    for b in BLOCKS {
        let mut r = Rig::new(&p, RATE);
        r.run(400_000, b);
        let on = onsets(&r.events);
        ensure!(on.len() == 64, "{} events after the tempo change instead of 64", on.len());
        bars = [0, 16, 32, 48].map(|i| on[i]).to_vec();
        ensure!(bars == [0, 96_000, 172_800, 249_600], "bars start at {bars:?} with blocks of {b}");
        balanced(&r.events)?;
    }

    let straight: Vec<u64> = (0..64).map(|i| i * 6_000).collect();
    p = timing.clone();
    for permille in [500, 580, 667, 750] {
        p.swing.permille = permille;
        let mut r = Rig::new(&p, RATE);
        r.run(400_000, 128);
        let on = onsets(&r.events);
        ensure!(on.len() == 64, "swing changes the number of events");
        for (i, (t, s)) in on.iter().zip(&straight).enumerate() {
            let moved = if i % 2 == 0 { 0 } else { 12_000 * permille as u64 / 1_000 - 6_000 };
            ensure!(t.abs_diff(s + moved) <= 25, "swing {permille}: event {i} at {t}");
        }
        ensure!(music_frames(&p, &RenderOptions::default()) == 384_000, "swing changes the song length");
        balanced(&r.events)?;
    }

    // Loop bar two five times, then jump into the middle of a bar.
    let bar = timing.sig.bar_ticks() as u64;
    let mut r = Rig::new(&timing, RATE);
    r.engine.seq.loop_range = Some((bar, 2 * bar));
    r.seek(bar);
    r.run(5 * 96_000, 127);
    let expected: Vec<u64> = (0..80).map(|i| i * 6_000).collect();
    ensure!(onsets(&r.events) == expected, "looping drops, repeats or shifts events");
    r.engine.seq.loop_range = None;
    let (from, seen) = (r.now, r.events.len());
    r.seek(3 * bar + 6 * STEP as u64);
    r.run(100_000, 128);
    let after = onsets(&r.events[seen..]);
    let expected: Vec<u64> = (0..10).map(|i| from + i * 6_000).collect();
    ensure!(after == expected, "wrong events after seeking: {after:?}");
    balanced(&r.events)?;
    for w in r.events.windows(2).filter(|w| w[0].sample == w[1].sample) {
        ensure!(w[0].on.is_none() || w[1].on.is_some(), "a trigger precedes a release at {}", w[0].sample);
    }
    Ok((
        "120 to 150 BPM on the bar line; swing keeps bars; loop, seek and release order clean".into(),
        json!({ "bar_starts": bars, "swing_permille": [500, 580, 667, 750] }),
    ))
}

fn t05() -> Check {
    let mut p = fixtures::open("timing")?.project;
    p.song.clear();
    let five = p.duplicate_track(p.tracks[0].id).ok_or("no room for a second track")?;
    for (t, steps) in p.tracks.iter_mut().zip([3, 5]) {
        t.patterns[0].steps = steps;
        t.patterns[0].notes.truncate(1);
    }
    ensure!(p.tracks[1].id == five, "tracks out of order");
    let steps = 15 * 40;
    for b in BLOCKS {
        let mut r = Rig::new(&p, RATE);
        r.run(steps * 6_000, b);
        let of = |k: u16| ons(&r.events).filter(|e| e.track == k).map(|e| e.sample).collect::<Vec<_>>();
        let every = |n: u64| (0..steps / n).map(|i| i * n * 6_000).collect::<Vec<_>>();
        ensure!(of(0) == every(3) && of(1) == every(5), "a pattern drifts with blocks of {b}");
        let both: Vec<u64> = of(0).into_iter().filter(|t| of(1).contains(t)).collect();
        ensure!(both == every(15), "the patterns do not meet every 15 steps");
        r.release();
        balanced(&r.events)?;
    }
    Ok(("3 and 5 steps repeat exactly and meet every 15 steps, 40 times".into(), json!({ "steps": steps })))
}

fn t12() -> Check {
    let p = fixtures::open("reference")?.project;
    let o = RenderOptions { rate: RATE, tail_seconds: 2.0, ..Default::default() };
    let a = render(&p, &o, |_| true).ok_or("rendering stopped")?;
    let b = render(&p, &o, |_| true).ok_or("rendering stopped")?;
    let events = |r: &pf_engine::Rendered| r.trace.iter().map(Ev::from).collect::<Vec<_>>();
    ensure!(events(&a) == events(&b), "event traces differ");
    ensure!(pcm_hash(&a.frames) == pcm_hash(&b.frames), "audio differs");
    balanced(&events(&a))?;
    ensure!((a.dropped, a.faults) == (0, 0), "{} events dropped, {} faults", a.dropped, a.faults);
    ensure!(a.music_frames == 8 * 96_000, "eight bars last {} samples", a.music_frames);
    let expected = 8 * 96_000 + 2 * RATE as usize;
    ensure!(a.frames.len() == expected, "{} frames instead of {expected}", a.frames.len());
    ensure!(play(&p, RATE, expected, 127) == a.frames, "live playback differs from the export");

    let path = std::env::temp_dir().join(format!("render_cli-t12-{}.wav", std::process::id()));
    let checked = check_wav(&path, &a.frames);
    let _ = std::fs::remove_file(&path);
    let peak = checked?;
    Ok((
        format!("events and audio bit-identical, equal to live playback; 18 s WAV verified, peak {peak:.3}"),
        json!({
            "events": a.trace.len(), "frames": expected, "peak": peak, "tolerance": 0.0,
            "audio_sha256": pcm_hash(&a.frames),
        }),
    ))
}

/// Read the exported header byte by byte rather than with the library that wrote it.
fn check_wav(path: &std::path::Path, frames: &[[f32; 2]]) -> Result<f32, String> {
    let text = |e: pf_project::ProjectError| e.to_string();
    let mut peak = 0.0;
    for (format, bits) in [(WavFormat::Pcm16, 16u16), (WavFormat::Pcm24, 24)] {
        let r = write_wav(path, frames, RATE, format, false).map_err(text)?;
        ensure!(r.clipped == 0, "{} samples clipped", r.clipped);
        peak = r.peak;
        let bytes = std::fs::read(path).map_err(|e| e.to_string())?;
        let half = |i: usize| u16::from_le_bytes([bytes[i], bytes[i + 1]]);
        let word = |i: usize| u32::from_le_bytes([bytes[i], bytes[i + 1], bytes[i + 2], bytes[i + 3]]);
        ensure!(bytes.len() > 68 && bytes.starts_with(b"RIFF") && &bytes[8..16] == b"WAVEfmt ", "not a WAV header");
        ensure!((half(22), word(24), half(34)) == (2, RATE, bits), "wrong channels, rate or depth in the header");
        let data = 20 + word(16) as usize;
        let size = frames.len() * 2 * (bits as usize / 8);
        ensure!(&bytes[data..data + 4] == b"data" && word(data + 4) as usize == size, "wrong data length");
        ensure!(bytes.len() == data + 8 + size && word(4) as usize == bytes.len() - 8, "wrong file length");
        let back = import_sample(path).map_err(text)?.data.ok_or("no audio read back")?;
        // Half a step of rounding, and one more because full scale is written as
        // 32767 but read as 32768.
        let step = 1.5 * 2f32.powi(1 - bits as i32) + 1e-6;
        let same = |a: &[f32; 2], b: &[f32; 2]| (a[0] - b[0]).abs() <= step && (a[1] - b[1]).abs() <= step;
        ensure!(back.frames.len() == frames.len(), "length changed on reading back");
        ensure!(back.frames.iter().zip(frames).all(|(a, b)| same(a, b)), "audio changed on reading back");
    }
    Ok(peak)
}

/// Milestone 6: stems add up to the mix, and a MIDI file brings the notes back.
/// The digital engines of milestone 5 are covered by `cargo test`.
fn t16() -> Check {
    let p = fixtures::open("reference")?.project;
    let o = RenderOptions { rate: RATE, tail_seconds: 1.0, ..Default::default() };
    let whole = render(&p, &o, |_| true).ok_or("render stopped")?;
    let (mut at, mut worst, mut mix) = (0usize, 0.0f32, vec![]);
    let s = render_stems(
        &p,
        &o,
        |_| true,
        |part| {
            for i in 0..part.mix.len() {
                for c in 0..2 {
                    let sum: f32 = part.tracks.iter().chain(part.returns).map(|t| t[i][c]).sum();
                    worst = worst.max((sum - part.mix[i][c]).abs());
                }
            }
            at += part.mix.len();
            mix.extend_from_slice(part.mix);
            true
        },
    )
    .ok_or("stem render stopped")?;
    // This fixture's master channel is neutral, so the sum has to be the mix.
    ensure!(at as u64 == s.total_frames && mix == whole.frames, "the stem render gives another mix");
    ensure!(worst < 1e-5, "stems differ from the mix by {worst}");

    let text = |e: pf_project::ProjectError| e.to_string();
    let first = export_midi(&p, MidiScope::Song, true).map_err(text)?;
    let file = read_midi(&first.bytes).map_err(text)?;
    let (q, lost) = file.to_project(|_, k| Instrument::new(k));
    ensure!(lost.is_empty(), "lost on import: {lost:?}");
    ensure!((q.tempo, q.sig, q.tracks.len()) == (p.tempo, p.sig, p.tracks.len()), "tempo, metre or tracks changed");
    let again = export_midi(&q, MidiScope::Song, true).map_err(text)?;
    let notes = |b: &[u8]| -> Result<Vec<Vec<MidiNote>>, String> {
        Ok(read_midi(b).map_err(text)?.tracks.into_iter().map(|t| t.notes).collect())
    };
    ensure!(notes(&again.bytes)? == notes(&first.bytes)?, "notes changed in the MIDI round trip");
    let parts = p.tracks.len() + p.returns.len();
    Ok((
        format!("{parts} stems equal the mix within {worst:.1e}; {} notes survive a MIDI round trip", first.notes),
        json!({ "stems": parts, "largest_difference": worst, "midi_notes": first.notes, "midi_bytes": first.bytes.len() }),
    ))
}

const NOT_RUN: [(&str, &str); 10] = [
    ("T01", "clean build and lints: run cargo build, clippy and fmt"),
    ("T06", "cross-view integrity: see cargo test -p pf-ui"),
    ("T07", "deterministic generation: see cargo test -p pf-gen"),
    ("T08", "DSP correctness: see cargo test -p pf-dsp and -p pf-instruments"),
    ("T09", "voice lifecycle: see cargo test -p pf-engine"),
    ("T10", "persistence: see cargo test -p pf-project"),
    ("T11", "song workflow: see cargo test -p pf-ui; listening needs a person"),
    ("T13", "device recovery: see live_recovery in pf-ui, which needs a sound card"),
    ("T14", "real-time stress: see live_soak in pf-ui and the benchmark command"),
    ("T15", "UI behaviour: see cargo test -p pf-ui"),
];

/// Run the checks, print a table, and return the report and overall success.
pub fn verify() -> (Value, bool) {
    type Run = fn() -> Check;
    let checks: [(&str, Run); 6] = [("T02", t02), ("T03", t03), ("T04", t04), ("T05", t05), ("T12", t12), ("T16", t16)];
    let mut rows: Vec<(&str, &str, String, Value)> = checks
        .into_iter()
        .map(|(id, f)| match f() {
            Ok((detail, data)) => (id, "passed", detail, data),
            Err(why) => (id, "failed", why, Value::Null),
        })
        .collect();
    let ok = rows.iter().all(|r| r.1 == "passed");
    rows.extend(NOT_RUN.map(|(id, why)| (id, "not run", why.to_string(), Value::Null)));
    rows.sort_by_key(|r| r.0);
    println!("{:<5}{:<9}Detail", "ID", "Result");
    for (id, result, detail, _) in &rows {
        println!("{id:<5}{result:<9}{detail}");
    }
    let list: Vec<Value> = rows
        .into_iter()
        .map(|(id, result, detail, data)| json!({ "id": id, "result": result, "detail": detail, "data": data }))
        .collect();
    (json!({ "host": host::describe(), "fixture_version": fixtures::VERSION, "checks": list }), ok)
}
