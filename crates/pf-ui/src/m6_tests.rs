//! Performance controls, exports, MIDI and recording, used as a person would.
use crate::app::*;
use crate::export::{Kind, MidiImport, Range, Resample};
use crate::ui_tests::*;
use egui::{Key, Modifiers, pos2, vec2};
use egui_kittest::kittest::Queryable;
use pf_model::*;
use std::path::PathBuf;
use std::time::{Duration, Instant};

const CUTOFF: Target = Target::Inst(synth::CUTOFF as u16);

fn performing(p: Project) -> H {
    let mut h = open(p);
    h.set_size(vec2(1900.0, 1000.0));
    h.state_mut().view.bottom = Bottom::Perform;
    h.run_steps(5);
    h
}
/// Turn the only knob whose name begins with `name` by dragging it upwards.
fn turn(h: &mut H, name: &str, up: f32) {
    let c = h.query_all_by(|n| n.label().is_some_and(|l| l.starts_with(name))).next().expect(name).rect().center();
    drag(h, &[c, c - vec2(0.0, up * 0.5), c - vec2(0.0, up)], Modifiers::NONE);
}
fn sound(h: &H) -> Project {
    let a = h.state();
    a.live.apply(a.project()).performed().into_owned()
}
/// Bring a control into view and click it.
fn press(h: &mut H, label: &str) {
    h.get_by_label(label).scroll_to_me();
    h.run_steps(20);
    h.get_by_label(label).click();
    h.run_steps(2);
}
struct Dir(PathBuf);
impl Dir {
    fn new(name: &str) -> Self {
        let d = std::env::temp_dir().join(format!("pulsefern-m6-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).expect("temp dir");
        Self(d)
    }
}
impl Drop for Dir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}
/// Wait for the running job and let the interface take its result.
fn finish(h: &mut H) {
    let t = Instant::now();
    while h.state().job.is_some() {
        assert!(t.elapsed() < Duration::from_secs(60), "the job hangs");
        std::thread::sleep(Duration::from_millis(5));
        h.step();
    }
    h.run_steps(2);
}

#[test]
fn a_macro_is_connected_played_saved_and_undone() {
    let mut p = Project::empty();
    p.add_track("Lead", Instrument::new(InstrumentKind::Poly)).expect("room");
    p.tracks[0].set_base(CUTOFF, 500.0);
    let mut h = performing(p);
    h.get_by_label("+ Destination").click();
    h.run_steps(3);
    let button = egui::accesskit::Role::Button;
    let lead = h.query_all_by(|n| n.role() == button && n.label().is_some_and(|l| l.starts_with("Lead"))).last();
    lead.expect("the track is offered").click();
    h.run_steps(4);
    shot(&mut h, "perform-destination");
    h.get_by_role_and_label(button, "Cutoff").scroll_to_me();
    h.run_steps(20);
    h.get_by_role_and_label(button, "Cutoff").click();
    h.run_steps(3);
    let place = Place::Track(h.state().project().tracks[0].id);
    assert_eq!(h.state().project().performance.macros[0].routes, [Route { place, target: CUTOFF, amount: 0.5 }]);

    let before = h.state().project().clone();
    turn(&mut h, "Macro 1 0", 200.0);
    let v = h.state().live.position(&before).macros[0];
    assert!(v > 0.9, "{v}");
    assert_eq!(h.state().project(), &before, "playing does not change the project");
    let heard = sound(&h).tracks[0].base_value(CUTOFF).expect("cutoff");
    assert!(heard > 3_000.0, "{heard}");
    shot(&mut h, "perform-macro");

    // Bypass, reset, and only then save on purpose.
    h.get_by_label("Hear the project as it is saved, without any of these controls").click();
    h.run_steps(2);
    assert_eq!(sound(&h).tracks[0].base_value(CUTOFF), Some(500.0));
    h.get_by_label("Hear the project as it is saved, without any of these controls").click();
    h.run_steps(2);
    h.get_by_label("Reset").click();
    h.run_steps(2);
    assert!(!h.state().live.changed());
    turn(&mut h, "Macro 1 0", 90.0);
    h.get_by_label("Save to project").click();
    h.run_steps(2);
    let kept = h.state().project().performance.position.macros[0];
    assert!((0.4..0.7).contains(&kept) && !h.state().live.changed(), "{kept}");
    h.key_press_modifiers(Modifiers::COMMAND, Key::Z);
    h.run_steps(2);
    assert_eq!(h.state().project(), &before);
}

#[test]
fn knobs_offer_macros_and_show_where_they_are_put() {
    let mut p = Project::empty();
    p.add_track("Lead", Instrument::new(InstrumentKind::Poly)).expect("room");
    let mut h = open(p);
    h.set_size(vec2(1900.0, 1000.0));
    h.state_mut().view.bottom = Bottom::Sound;
    h.run_steps(4);
    let knob = h.query_all_by(|n| n.label().is_some_and(|l| l.starts_with("Cutoff "))).next().expect("cutoff knob");
    knob.click_secondary();
    h.run_steps(3);
    h.get_by(|n| n.label().is_some_and(|l| l.starts_with("Macro ⏵") || l == "Macro")).click();
    h.run_steps(4);
    shot(&mut h, "knob-macro-menu");
    h.get_by_label("Macro 3").click();
    h.run_steps(3);
    let app = h.state_mut();
    assert_eq!(app.project().performance.macros[2].routes[0].target, CUTOFF);
    let mut at = app.live.position(app.doc.project());
    at.macros[2] = 1.0;
    app.live.set_position(app.doc.project(), at);
    let (place, spec) = (Place::Track(app.view.track), &app.project().tracks[0].instrument.kind.specs()[synth::CUTOFF]);
    let base = app.project().tracks[0].base_value(CUTOFF).expect("cutoff");
    assert!(app.moved(place, CUTOFF, spec, base).is_some_and(|m| m > base));
    assert_eq!(app.moved(place, Target::Strip(0), &STRIP[0], 0.0), None);
    h.run_steps(2);
    shot(&mut h, "knob-moved");
}

#[test]
fn the_pad_filter_and_repeat_follow_the_hand() {
    let mut h = performing(pf_content::demo());
    shot(&mut h, "perform");
    let pad = h.get_by_label("Play the XY pad").rect();
    let at = pos2(pad.left() + 20.0, pad.top() + 20.0);
    drag(&mut h, &[pad.center(), at], Modifiers::NONE);
    let pos = h.state().live.position(h.state().project());
    assert!(pos.filter < -0.8 && pos.resonance > 0.8, "{pos:?}");
    // The arrow keys belong to the pad after a click on it.
    h.key_press(Key::ArrowRight);
    h.run_steps(2);
    assert!(h.state().live.position(h.state().project()).filter > pos.filter);

    // Held: repeats; let go: stops.
    let b = h.get_by_label("Repeat the last 1/8").rect().center();
    button(&mut h, b, true, Modifiers::NONE);
    h.step();
    assert!(h.state().live.repeating);
    let eighth = DIVISIONS.iter().position(|d| d.0 == "1/8").expect("eighths");
    assert_eq!(h.state().live.position(h.state().project()).division as usize, eighth);
    assert!(sound(&h).performance.repeating);
    shot(&mut h, "perform-held");
    button(&mut h, b, false, Modifiers::NONE);
    h.run_steps(2);
    assert!(!h.state().live.repeating);
    // Latched from the keyboard, it goes on in any panel.
    key(&mut h, Key::F6);
    h.state_mut().view.bottom = Bottom::Mixer;
    h.run_steps(2);
    assert!(h.state().live.repeating);
    key(&mut h, Key::F6);
    assert!(!h.state().live.repeating);
}

#[test]
fn live_mutes_leave_the_project_alone() {
    let mut h = performing(pf_content::demo());
    let before = h.state().project().clone();
    let name = before.tracks[0].name.clone();
    press(&mut h, &format!("Mute {name} live"));
    h.run_steps(2);
    assert!(sound(&h).tracks[0].mute && h.state().project() == &before);
    // The ordinary button starts from what is heard and decides for good.
    let id = before.tracks[0].id;
    h.state_mut().toggle_mute(id, false);
    assert!(!h.state().live.changed() && h.state().project() == &before, "unmuted again, as saved");
    press(&mut h, &format!("Solo {name} live"));
    h.run_steps(2);
    h.get_by_label("Save to project").click();
    h.run_steps(2);
    assert!(h.state().project().tracks[0].solo);
    // Opening something else never carries live changes over.
    press(&mut h, &format!("Mute {name} live"));
    h.run_steps(2);
    h.state_mut().finish(Next::New);
    h.run_steps(2);
    assert!(!h.state().live.changed());
}

#[test]
fn macros_follow_effects_that_move() {
    let mut p = Project::empty();
    let e = [EffectKind::Reverb, EffectKind::Delay].map(|k| Effect::new(SlotId(p.fresh()), k));
    p.returns[0].effects = e.to_vec();
    let route = Route { place: Place::Return(0), target: Target::Fx { slot: 1, param: 0 }, amount: 1.0 };
    p.performance.set_route(0, route);
    let mut h = open(p);
    h.set_size(vec2(1900.0, 1000.0));
    h.state_mut().view.bottom = Bottom::Mixer;
    h.run_steps(4);
    let first = h.query_all_by_label(">").next().expect("a button to move the first effect");
    first.click();
    h.run_steps(3);
    let p = h.state().project();
    assert_eq!(p.returns[0].effects[0].kind, EffectKind::Delay);
    assert_eq!(p.performance.macros[0].routes[0].target, Target::Fx { slot: 0, param: 0 });
}

#[test]
fn every_kind_of_export_works_from_the_dialog() {
    let d = Dir::new("export");
    let mut h = open(pf_content::demo());
    for (k, n) in [(Kind::Mix, "mix"), (Kind::Stems, "stems"), (Kind::Midi, "midi")] {
        h.state_mut().export.kind = k;
        h.state_mut().dialog = Some(Dialog::Export);
        h.run_steps(3);
        shot(&mut h, &format!("export-{n}"));
    }
    // Two bars from the middle of the song, as stems.
    h.get_by_label("Stems (WAV)").click();
    h.run_steps(2);
    h.get_by_label("Part of the song").click();
    h.run_steps(2);
    h.state_mut().export.range = Range::Bars(4, 2);
    h.state_mut().export.tail = 0.5;
    h.run_steps(2);
    h.state_mut().dialog = None;
    h.state_mut().start_export(d.0.clone());
    finish(&mut h);
    let folder = std::fs::read_dir(&d.0).expect("folder").next().expect("stems").expect("entry").path();
    let files: Vec<PathBuf> = std::fs::read_dir(folder).expect("stems").map(|f| f.expect("file").path()).collect();
    let p = h.state().project().clone();
    assert_eq!(files.len(), pf_export::audible(&p).iter().filter(|x| **x).count() + NUM_RETURNS + 1);
    let bars = pf_engine::RenderOptions { part: Some((4, 2)), ..Default::default() };
    let want = pf_engine::music_frames(&p, &bars) + 24_000;
    for f in files {
        assert_eq!(hound::WavReader::open(&f).expect("a WAV file").duration() as u64, want, "{f:?}");
    }

    // A warning appears when live changes would be missing from the file.
    assert!(h.query_by_label("Save them to the project now").is_none());
    let t = p.tracks[0].clone();
    h.state_mut().live.set_mute(&t, (true, false));
    h.state_mut().dialog = Some(Dialog::Export);
    h.run_steps(3);
    shot(&mut h, "export-live");
    h.get_by_label("Save them to the project now").click();
    h.run_steps(3);
    assert!(h.state().project().tracks[0].mute && !h.state().live.changed());
}

#[test]
fn midi_leaves_and_returns_through_the_dialogs() {
    let d = Dir::new("midi");
    let path = d.0.join("song.mid");
    let mut h = open(pf_content::demo());
    h.state_mut().export.kind = Kind::Midi;
    h.state_mut().export.range = Range::Song;
    h.state_mut().export_midi(path.clone());
    h.run_steps(3);
    shot(&mut h, "midi-report");
    assert!(matches!(&h.state().dialog, Some(Dialog::Report { lines, .. }) if lines.len() > 1));
    h.get_by_label("Close").click();
    h.run_steps(2);

    // Into the current pattern, undoable.
    let before = h.state().project().clone();
    h.state_mut().open_midi(&path);
    let Some(Dialog::Midi(m)) = &h.state().dialog else { panic!("no dialog") };
    let (first, n) = (m.file.tracks[0].name.clone(), m.file.tracks[0].notes.len());
    h.run_steps(3);
    shot(&mut h, "midi-import");
    h.get_by(|n| n.label().is_some_and(|l| l.starts_with("Replace the notes"))).click();
    h.run_steps(2);
    h.get_by_label(&format!("{first}, {n} notes, drums")).click();
    h.run_steps(2);
    h.get_by_label("Import").click();
    h.run_steps(3);
    let got = h.state().pattern().expect("pattern").clone();
    assert!(got.steps > 16 && got.notes.len() > 20, "{} steps, {} notes", got.steps, got.notes.len());
    h.state().project().validate().expect("valid");
    h.state_mut().dialog = None;
    h.key_press_modifiers(Modifiers::COMMAND, Key::Z);
    h.run_steps(2);
    assert_eq!(h.state().project(), &before);

    // As a new project, ready to play with sounds.
    h.state_mut().open_midi(&path);
    h.run_steps(3);
    h.get_by_label("Import").click();
    h.run_steps(3);
    let p = h.state().project();
    p.validate().expect("valid");
    let audible = pf_export::audible(&before).iter().filter(|x| **x).count();
    assert_eq!((p.tempo, p.tracks.len()), (before.tempo, audible));
    assert!(p.song_bars().abs_diff(before.song_bars()) <= 1);
    assert!(p.tracks.iter().all(|t| !t.instrument.preset.is_empty()), "every track has a factory sound");
    assert!(h.state().doc.dirty());
    shot(&mut h, "midi-imported");

    std::fs::write(&path, b"not music").expect("write");
    h.state_mut().dialog = None;
    h.state_mut().open_midi(&path);
    assert!(h.state().dialog.is_none(), "a broken file only gives a message");
}

#[test]
fn a_track_is_recorded_into_a_sampler_and_back() {
    let mut h = open(pf_content::demo());
    let before = h.state().project().clone();
    let (scene, track) = (h.state().view.scene, h.state().view.track);
    h.state_mut().dialog = Some(Dialog::Resample(Resample { whole: false, tail: 0.5 }));
    h.run_steps(3);
    shot(&mut h, "resample");
    h.get_by_label("Record").click();
    h.run_steps(1);
    finish(&mut h);
    let p = h.state().project().clone();
    p.validate().expect("valid");
    assert_eq!(p.tracks.len(), before.tracks.len() + 1);
    let new = h.state().track().expect("the new track is selected");
    assert_eq!(new.instrument.kind, InstrumentKind::Sampler);
    let slots = &p.scene(scene).expect("scene").slots;
    assert!(slots.contains_key(&new.id) && !slots.contains_key(&track), "it takes the original's place here");
    assert_eq!(p.track(track), before.track(track), "the original is untouched");
    h.key_press_modifiers(Modifiers::COMMAND, Key::Z);
    h.run_steps(2);
    assert_eq!(h.state().project(), &before);

    // The whole scene, while another project is opened: nothing lands there.
    h.state_mut().start_recording(true, 0.0);
    h.state_mut().finish(Next::New);
    let fresh = h.state().project().clone();
    finish(&mut h);
    assert_eq!(h.state().project(), &fresh);
}

#[test]
fn a_file_without_a_matching_drum_is_explained() {
    let mut h = open(starting_project());
    let note = |i: u64, key| pf_project::MidiNote { start: i * 240, len: 240, key, vel: 90 };
    let file = pf_project::MidiFile {
        name: "x".into(),
        tempo: None,
        tempos: vec![],
        sig: None,
        key: None,
        markers: vec![],
        tracks: vec![pf_project::MidiTrack { name: "k".into(), drums: true, notes: vec![note(0, 36), note(1, 3)] }],
        lost: vec![],
    };
    h.state_mut().dialog = Some(Dialog::Midi(Box::new(MidiImport { file, into: Some(0) })));
    h.run_steps(3);
    h.get_by_label("Import").click();
    h.run_steps(3);
    assert_eq!(h.state().pattern().expect("pattern").notes.len(), 1);
    assert!(matches!(&h.state().dialog, Some(Dialog::Report { lines, .. }) if lines[0].starts_with("1 note")));
}
