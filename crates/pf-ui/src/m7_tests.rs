//! MIDI in the interface: assigning controls, recording, outputs, settings.
use crate::actions::Action;
use crate::app::*;
use crate::controls::*;
use crate::prefs::Prefs;
use crate::tracker::Entry;
use crate::ui_tests::*;
use egui::Key;
use egui::vec2;
use egui_kittest::kittest::Queryable;
use pf_engine::Played;
use pf_midi_io::*;
use pf_model::*;
use std::any::Any;

const CC: Source = Source::Control { channel: 0, number: 21 };
const PAD: Source = Source::Note { channel: 9, note: 40 };
const DEVICE: u32 = 0x8001_0000;

fn bass() -> Project {
    let mut p = starting_project();
    p.add_track("Bass", Instrument::new(InstrumentKind::Bass)).unwrap();
    p
}
fn send(h: &mut H, source: Source, values: &[u8]) {
    h.state_mut().control_events(values.iter().map(|v| InEvent { source, value: *v }).collect());
    h.run_steps(2);
}
fn cutoff(h: &H, track: usize) -> f32 {
    h.state().project().tracks[track].instrument.params[synth::CUTOFF]
}

#[test]
fn a_knob_learns_its_control_from_the_context_menu() {
    let mut h = open(bass());
    let id = h.state().project().tracks[1].id;
    h.state_mut().select_track(id);
    h.run_steps(3);
    let knob = |n: &egui_kittest::kittest::AccessKitNode<'_>| n.label().is_some_and(|l| l.starts_with("Cutoff"));
    h.query_all_by(knob).next().expect("knob").click_secondary();
    h.run_steps(3);
    h.get_by_label("Control by MIDI").click();
    h.run_steps(3);
    h.get_by_label("On whichever track is selected").click();
    h.run_steps(3);
    shot(&mut h, "m7-learn");
    assert!(h.state().controls.learn.is_some());
    // Keys play notes; they cannot turn a knob.
    send(&mut h, PAD, &[100, 0]);
    assert!(h.state().controls.learn.is_some());
    send(&mut h, CC, &[10]);
    assert!(h.state().controls.learn.is_none());
    assert_eq!(h.state().prefs.controls.len(), 1);
    let (rest, undo) = (cutoff(&h, 1), h.state().doc.undo_label().map(str::to_owned));
    let spec = &InstrumentKind::Bass.specs()[synth::CUTOFF];
    send(&mut h, CC, &[20, 90, 127]);
    assert_eq!(cutoff(&h, 1), spec.max);
    send(&mut h, CC, &[64]);
    assert!((spec.to_norm(cutoff(&h, 1)) - 0.5).abs() < 1e-3, "64 is the middle");
    h.key_press_modifiers(egui::Modifiers::COMMAND, Key::Z);
    h.run_steps(2);
    assert_eq!(cutoff(&h, 1), rest, "a sweep is one undo step");
    assert_eq!(h.state().doc.undo_label(), undo.as_deref());
    // The drum track has no such knob, so nothing happens there.
    let id = h.state().project().tracks[0].id;
    h.state_mut().select_track(id);
    let before = h.state().project().clone();
    send(&mut h, CC, &[5]);
    assert!(*h.state().project() == before);
}

#[test]
fn escape_cancels_learning_and_stops_nothing_else() {
    let mut h = open(bass());
    h.state_mut().learn(Some(Dest::Macro(0)));
    h.run_steps(2);
    h.key_press(Key::Escape);
    h.run_steps(2);
    assert!(h.state().controls.learn.is_none() && h.state().prefs.controls.is_empty());
}

#[test]
fn endless_knobs_pick_up_and_buttons() {
    let mut h = open(bass());
    let set = |h: &mut H, to: Dest, turn: Turn, source: Source| {
        h.state_mut().prefs.controls = vec![Mapping { source, to, turn }];
    };
    let at = |h: &H| h.state().live.position(h.state().project());
    set(&mut h, Dest::Macro(2), Turn::Steps, CC);
    send(&mut h, CC, &[64, 1, 1, 127, 10]);
    assert_eq!(at(&h).macros[2], 0.0, "far back, then a little forward, counted together");
    send(&mut h, CC, &[10, 6]);
    assert!((at(&h).macros[2] - 0.125).abs() < 1e-6);
    set(&mut h, Dest::Macro(2), Turn::StepsAround64, CC);
    send(&mut h, CC, &[56]);
    assert!((at(&h).macros[2] - 0.0625).abs() < 1e-6);
    // Pick-up: nothing until the knob has passed the value.
    set(&mut h, Dest::Filter, Turn::Position, CC);
    h.state_mut().prefs.pick_up = true;
    send(&mut h, CC, &[10]);
    send(&mut h, CC, &[40]);
    assert_eq!(at(&h).filter, 0.0);
    send(&mut h, CC, &[80]);
    assert!(at(&h).filter > 0.2);
    send(&mut h, CC, &[127]);
    assert_eq!(at(&h).filter, 1.0);
    // Pads.
    set(&mut h, Dest::Repeat(3), Turn::Position, PAD);
    send(&mut h, PAD, &[90]);
    assert!(h.state().live.repeating && at(&h).division == 3);
    send(&mut h, PAD, &[0]);
    assert!(!h.state().live.repeating);
    set(&mut h, Dest::Mute(1), Turn::Position, PAD);
    send(&mut h, PAD, &[90, 0]);
    let t = h.state().project().tracks[1].clone();
    assert!(h.state().live.mute(&t).0 && !t.mute, "muted live, not in the project");
    set(&mut h, Dest::Action(Action::Record), Turn::Position, CC);
    send(&mut h, CC, &[127, 0]);
    assert!(h.state().view.record);
}

fn played(id: u32, track: u16, pitch: u8, vel: u8, at: Option<(PatternId, i32)>, tick: u64) -> Played {
    Played { id: DEVICE | id, track, pitch, vel, at, tick, waited: 0.0 }
}

#[test]
fn played_notes_are_recorded() {
    let mut h = open(bass());
    let id = h.state().project().tracks[1].id;
    h.state_mut().select_track(id);
    let pat = h.state().pattern_id().unwrap();
    let notes = |h: &H| -> Vec<(u32, u32, u8, u8)> {
        h.state().project().tracks[1].patterns[0].notes.iter().map(|n| (n.start, n.len, n.pitch, n.vel)).collect()
    };
    let play = |h: &mut H, m: Played| h.state_mut().note_played(m, Entry::Play);
    play(&mut h, played(1, 1, 40, 80, Some((pat, 250)), 5_000));
    play(&mut h, played(1, 0, 0, 0, None, 5_300));
    assert!(notes(&h).is_empty(), "not recording");
    h.state_mut().view.record = true;
    play(&mut h, played(1, 1, 40, 80, Some((pat, 250)), 5_000));
    play(&mut h, played(2, 1, 43, 90, Some((pat, 730)), 5_480));
    play(&mut h, played(1, 0, 0, 0, None, 5_500));
    play(&mut h, played(2, 0, 0, 0, None, 5_960));
    assert_eq!(notes(&h), [(240, 480, 40, 80), (720, 480, 43, 90)]);
    // Released before the step it belongs to has come: written afterwards.
    play(&mut h, played(3, 1, 45, 70, Some((pat, 1_600)), 9_000));
    play(&mut h, played(3, 0, 0, 0, None, 9_010));
    assert_eq!(notes(&h).len(), 2);
    std::thread::sleep(std::time::Duration::from_millis(150));
    h.run_steps(1);
    assert_eq!(notes(&h).last(), Some(&(1_680, 240, 45, 70)));
    // Stopped: a chord shares a step and the next key takes the next one.
    h.state_mut().view.cursor = (0, 9);
    for (i, k) in [60, 64, 67].into_iter().enumerate() {
        play(&mut h, played(10 + i as u32, 1, k, 100, None, 0));
    }
    for i in 0..3 {
        play(&mut h, played(10 + i, 0, 0, 0, None, 0));
    }
    play(&mut h, played(20, 1, 72, 100, None, 0));
    let steps: Vec<_> = notes(&h).iter().skip(3).map(|n| (n.0 / STEP, n.2)).collect();
    assert_eq!(steps, [(9, 60), (9, 64), (9, 67), (10, 72)]);
    h.state().project().validate().unwrap();
}

/// Ports without devices behind them.
struct Shelf;
impl Backend for Shelf {
    fn scan(&mut self) -> Result<Ports, String> {
        let own = |n: &[&str]| n.iter().map(|s| Port::from(*s)).collect();
        Ok(Ports {
            inputs: own(&["KeyStep 37", "Launch Control XL", "Midi Through Port-0"]),
            outputs: own(&["KeyStep 37", "Synth module", "Midi Through Port-0"]),
        })
    }
    fn open_input(&mut self, name: &str, _: InputHandler) -> Result<Box<dyn Any + Send>, String> {
        if name.starts_with("Launch") { Err("used by another program".into()) } else { Ok(Box::new(())) }
    }
    fn open_output(&mut self, _: &str) -> Result<Box<dyn Sink>, String> {
        struct Nowhere;
        impl Sink for Nowhere {
            fn send(&mut self, _: &[u8]) -> Result<(), String> {
                Ok(())
            }
        }
        Ok(Box::new(Nowhere))
    }
}

#[test]
fn devices_and_outputs_are_set_up_in_the_interface() {
    let mut h = open(bass());
    h.set_size(vec2(1440.0, 1000.0));
    // As in the program, but with a silent output instead of a sound card.
    let config = h.state().prefs.midi.clone();
    h.state_mut().audio.midi = Some(Midi::new(Shelf, config, || {}));
    h.state_mut().view.bottom = Bottom::Sound;
    let id = h.state().project().tracks[0].id;
    h.state_mut().select_track(id);
    h.run_steps(3);
    let on = |h: &H| h.query_all_by_label("Send this track's notes to external equipment or another program").count();
    assert_eq!(on(&h), 1);
    let send = "Send this track's notes to external equipment or another program";
    h.get_by_label(send).scroll_to_me();
    h.run_steps(20);
    h.get_by_label(send).click();
    h.run_steps(3);
    assert_eq!(h.state().project().tracks[0].midi, Some(MidiSend { port: 0, channel: 9, sound: true }));
    shot(&mut h, "m7-track-output");
    let end = std::time::Instant::now() + std::time::Duration::from_secs(5);
    while h.state().audio.midi.as_ref().unwrap().info().inputs.is_empty() {
        assert!(std::time::Instant::now() < end);
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    h.state_mut().prefs.controls = vec![
        Mapping { source: CC, to: Dest::Macro(0), turn: Turn::Position },
        Mapping { source: PAD, to: Dest::Action(Action::PlayPause), turn: Turn::Position },
    ];
    h.state_mut().dialog = Some(Dialog::Settings);
    h.run_steps(4);
    h.get_by_label("Device of port A").scroll_to_me();
    h.run_steps(20);
    h.get_by_label("Device of port A").click();
    h.run_steps(3);
    h.get_all_by_label("Synth module").next().unwrap().click();
    h.run_steps(3);
    shot(&mut h, "m7-settings");
    assert_eq!(h.state().prefs.midi.outputs[0].as_deref(), Some("Synth module"));
    h.get_by_label("KeyStep 37").click();
    h.run_steps(3);
    assert!(!h.state().prefs.midi.input("KeyStep 37").on);
    h.get_by_label("+ Control").scroll_to_me();
    h.run_steps(20);
    shot(&mut h, "m7-settings-controls");
}

#[test]
fn settings_survive_a_restart_and_unknown_controls() {
    let mut p = Prefs::default();
    p.midi.outputs[1] = Some("Synth".into());
    p.midi.clock_in = Some("Clock".into());
    p.midi.set_input(InputConfig { name: "Keys".into(), on: false, channel: Some(3) });
    p.controls = vec![
        Mapping { source: CC, to: Dest::Knob(Where::Selected, Knob::Sound("cutoff".into())), turn: Turn::Steps },
        Mapping { source: PAD, to: Dest::Scene(2), turn: Turn::Position },
    ];
    p.save().unwrap();
    assert_eq!(Prefs::load(), p);
    let mut json = serde_json::to_value(&p).unwrap();
    json["controls"][0]["to"] = serde_json::json!({ "Hologram": 3 });
    json["midi"]["delay_ms"] = serde_json::json!(1e9);
    let q: Prefs = serde_json::from_value(json).unwrap();
    assert_eq!((q.controls.len(), &q.midi.outputs), (1, &p.midi.outputs));
    // Settings written before MIDI existed.
    assert!(serde_json::from_str::<Prefs>(r#"{"zoom":1.5}"#).unwrap().controls.is_empty());
}

/// Another MIDI program, connected through the system, plays the part of the
/// equipment and measures what this one does. Prints its findings.
#[cfg(unix)]
#[test]
#[ignore = "needs a sound card and a MIDI system"]
fn live_midi() {
    use midir::os::unix::{VirtualInput, VirtualOutput};
    use midir::{MidiInput, MidiInputConnection, MidiOutput};
    use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
    use std::sync::{Arc, Mutex};
    use std::time::{Duration, Instant};

    type Heard = Arc<Mutex<Vec<(Instant, Vec<u8>)>>>;
    fn synth(heard: &Heard) -> MidiInputConnection<()> {
        let h = heard.clone();
        let hear = move |_: u64, b: &[u8], _: &mut ()| h.lock().unwrap().push((Instant::now(), b.to_vec()));
        MidiInput::new("Tester").unwrap().create_virtual("synth", hear, ()).unwrap()
    }
    let spread = |name: &str, mut ms: Vec<f64>| {
        ms.sort_by(f64::total_cmp);
        let at = |q: f64| ms[((ms.len() - 1) as f64 * q) as usize];
        let (mid, lo, hi) = (at(0.5), at(0.005), at(0.995));
        println!(
            "{name}: {} values, median {mid:.2} ms, 99 % within {lo:.2} to {hi:.2}, all within {:.2} to {:.2}",
            ms.len(),
            ms[0],
            at(1.0)
        );
        (mid, lo, hi)
    };
    let frames = |h: &mut H, s: f64, done: &mut dyn FnMut(&mut App) -> bool| {
        let end = Instant::now() + Duration::from_secs_f64(s);
        while Instant::now() < end {
            h.step();
            h.state_mut().sync();
            if done(h.state_mut()) {
                return true;
            }
            std::thread::sleep(Duration::from_millis(8));
        }
        false
    };

    let heard: Heard = Arc::default();
    let equipment = synth(&heard);
    let keys = MidiOutput::new("Tester").unwrap().create_virtual("keys").unwrap();
    let keys = Arc::new(Mutex::new(Some(keys)));
    let press = |b: &[u8]| keys.lock().unwrap().as_mut().unwrap().send(b).unwrap();

    // A closed hat on every sixteenth, sent out as well.
    let mut p = Project::empty();
    let d = p.add_track("Hats", Instrument::new(InstrumentKind::Drum)).unwrap();
    let pat = p.tracks[0].patterns[0].id;
    for s in 0..16 {
        p.add_note(d, pat, Note::new(s * STEP, STEP / 2, 3)).unwrap();
    }
    p.tracks[0].midi = Some(MidiSend { port: 0, channel: 9, sound: true });
    let var = |n: &str, d: u32| std::env::var(n).ok().and_then(|v| v.parse().ok()).unwrap_or(d);
    let prefs = Prefs { monitor_db: -40.0, buffer: Some(var("SOAK_BUFFER", 256)), ..Default::default() };
    let mut h = egui_kittest::Harness::builder()
        .with_size(vec2(1440.0, 900.0))
        .build_ui_state(|ui, app: &mut App| app.frame(ui), App::with_project(p.clone(), prefs));
    crate::theme::install(&h.ctx);
    let mut c = MidiConfig::default();
    c.outputs[0] = Some("Tester:synth".into());
    c.clock_out[0] = true;
    h.state_mut().audio.midi = Some(Midi::new(System::new(), c.clone(), || {}));
    h.state_mut().set_midi_config(c.clone());
    h.state_mut().audio.open(&p);
    let ready = |a: &mut App| {
        let i = a.audio.midi.as_ref().unwrap().info();
        i.inputs.iter().any(|p| p.open && p.name == "Tester:keys") && i.outputs.iter().any(|p| p.open)
    };
    assert!(frames(&mut h, 5.0, &mut |a| ready(a)), "{:?}", h.state().audio.midi.as_ref().unwrap().info());

    // 1. Keep our own time and send clock and notes.
    frames(&mut h, 1.0, &mut |_| false);
    heard.lock().unwrap().clear();
    h.state_mut().play(0);
    frames(&mut h, 12.0, &mut |_| false);
    h.state_mut().run(Action::Stop);
    frames(&mut h, 0.3, &mut |_| false);
    let all = std::mem::take(&mut *heard.lock().unwrap());
    let start = all.iter().position(|m| m.1 == [0xFA]).expect("start");
    let clock: Vec<Instant> = all[start..].iter().filter(|m| m.1 == [0xF8]).map(|m| m.0).collect();
    let clock = &clock[..clock.len().min(24 * 22)];
    let ms = |a: Instant, b: Instant| if a > b { (a - b).as_secs_f64() * 1e3 } else { -(b - a).as_secs_f64() * 1e3 };
    let even = |k: usize| 60_000.0 / (24.0 * 120.0) * k as f64;
    let (_, lo, hi) = spread(
        "clock sent, against an even one",
        clock.iter().enumerate().map(|(k, t)| ms(*t, clock[0]) - even(k)).collect(),
    );
    let each: Vec<_> =
        clock.iter().enumerate().step_by(48).map(|(k, t)| format!("{:.2}", ms(*t, clock[0]) - even(k))).collect();
    println!("  once a second: {}", each.join(" "));
    assert!(hi - lo < 6.0);
    let on: Vec<Instant> = all[start..].iter().filter(|m| m.1[0] == 0x99).map(|m| m.0).collect();
    let (mid, ..) = spread(
        "notes sent, against the clock sent",
        on.iter().enumerate().filter(|(k, _)| k * 6 < clock.len()).map(|(k, t)| ms(*t, clock[k * 6])).collect(),
    );
    assert!(mid.abs() < 1.0);
    let count = |st: u8| all.iter().filter(|m| m.1[0] == st).count();
    assert_eq!((count(0x99), count(0xFC)), (count(0x89), 1), "every note ends");

    if std::env::var_os("ONLY_CLOCK").is_some() {
        return;
    }

    // 2. Follow somebody else's clock.
    c.clock_in = Some("Tester:keys".into());
    c.clock_out[0] = false;
    h.state_mut().set_midi_config(c.clone());
    let (run, beats) = (Arc::new(AtomicBool::new(true)), Arc::new(Mutex::new(Vec::new())));
    let master = {
        let (run, beats, keys) = (run.clone(), beats.clone(), keys.clone());
        std::thread::spawn(move || {
            let send = |b: u8| keys.lock().unwrap().as_mut().unwrap().send(&[b]).unwrap();
            let (mut due, mut k) = (Instant::now(), 0i64 - 48);
            while run.load(Relaxed) {
                std::thread::sleep(due.saturating_duration_since(Instant::now()));
                if k == 0 {
                    send(0xFA);
                }
                send(0xF8);
                if k >= 0 && k % 6 == 0 {
                    beats.lock().unwrap().push(due);
                }
                k += 1;
                // Two tempos, changing without a warning.
                let bpm = if k < 24 * 30 { 133.0 } else { 141.0 };
                due += Duration::from_secs_f64(60.0 / (24.0 * bpm));
            }
            send(0xFC);
        })
    };
    let mut errors = vec![];
    frames(&mut h, 26.0, &mut |a| {
        let m = &a.audio.telemetry().unwrap().midi;
        errors.push((m.error_ms.get(), m.jitter_ms.get(), m.bpm.get()));
        false
    });
    run.store(false, Relaxed);
    master.join().unwrap();
    frames(&mut h, 0.5, &mut |_| false);
    assert!(!h.state().audio.playing(), "stop is followed");
    let all = std::mem::take(&mut *heard.lock().unwrap());
    let beats = beats.lock().unwrap().clone();
    let on: Vec<Instant> = all.iter().filter(|m| m.1[0] == 0x99).map(|m| m.0).collect();
    let nearest = |t: Instant| beats.iter().map(|b| ms(t, *b)).min_by(|a, b| a.abs().total_cmp(&b.abs())).unwrap();
    // The first two seconds and those after the change are for settling.
    let steady = |t: &&Instant| {
        let s = ms(**t, beats[0]) / 1e3;
        (2.0..13.0).contains(&s) || s > 15.5
    };
    let (mid, lo, hi) = spread(
        "notes sent while following, against the other clock",
        on.iter().filter(steady).map(|t| nearest(*t)).collect(),
    );
    assert!(mid.abs() < 5.0 && hi - lo < 8.0);
    let (e, j, bpm) = errors[errors.len() - 1];
    println!("shown at the end: {bpm:.1} BPM, off by {e:.2} ms, pulses uneven by {j:.2} ms");
    println!("notes: {} of {} sixteenths", on.len(), beats.len());
    assert!(on.len().abs_diff(beats.len()) <= 2 && (bpm - 141.0).abs() < 0.5);

    // 3. Play through, and lose the keyboard with a key held.
    c.clock_in = None;
    h.state_mut().set_midi_config(c.clone());
    frames(&mut h, 0.3, &mut |_| false);
    let mut trip = vec![];
    for _ in 0..60 {
        heard.lock().unwrap().clear();
        let t = Instant::now();
        press(&[0x90, 38, 90]);
        frames(&mut h, 0.06, &mut |_| false);
        press(&[0x80, 38, 0]);
        let first = heard.lock().unwrap().iter().find(|m| m.1[0] == 0x99).map(|m| m.0);
        trip.push(ms(first.expect("passed on"), t));
        frames(&mut h, 0.02, &mut |_| false);
    }
    spread("key pressed to note passed on", trip);
    press(&[0x90, 38, 90]);
    frames(&mut h, 0.1, &mut |_| false);
    heard.lock().unwrap().clear();
    let t = Instant::now();
    keys.lock().unwrap().take();
    let gone = |a: &mut App| !a.audio.midi.as_ref().unwrap().info().inputs.iter().any(|p| p.name == "Tester:keys");
    assert!(frames(&mut h, 4.0, &mut { gone }));
    println!("keyboard unplugged: noticed after {:.0} ms", ms(Instant::now(), t));
    frames(&mut h, 0.1, &mut |_| false);
    assert!(heard.lock().unwrap().iter().any(|m| m.1 == [0x89, 38, 0]), "the held note ended");
    *keys.lock().unwrap() = Some(MidiOutput::new("Tester").unwrap().create_virtual("keys").unwrap());
    let t = Instant::now();
    assert!(frames(&mut h, 4.0, &mut |a| ready(a)));
    println!("plugged in again: usable after {:.0} ms", ms(Instant::now(), t));

    // 4. Closing the program with a note held.
    press(&[0x90, 38, 90]);
    frames(&mut h, 0.1, &mut |_| false);
    heard.lock().unwrap().clear();
    let s = h.state().audio.output().unwrap().stats.report();
    println!(
        "{} to {} frames, load p99 {:.1} %, missed deadlines {}, xruns {}",
        s.min_frames,
        s.max_frames,
        s.p99 * 100.0,
        s.missed_deadlines,
        s.xruns
    );
    drop(h);
    std::thread::sleep(Duration::from_millis(50));
    assert!(heard.lock().unwrap().iter().any(|m| m.1 == [0x89, 38, 0]), "closing ends the note");
    assert_eq!(pf_rtcheck::violations(), 0, "the audio callback used the heap");
    drop(equipment);
}
