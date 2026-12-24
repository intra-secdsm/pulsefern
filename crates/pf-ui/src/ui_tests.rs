//! Drives the real interface with simulated mouse and keyboard input.
use crate::app::*;
use crate::prefs::Prefs;
use egui::{Key, Modifiers, PointerButton, Pos2, pos2, vec2};
use egui_kittest::{Harness, kittest::Queryable};
use pf_model::*;

#[global_allocator]
static ALLOC: pf_rtcheck::CheckedAlloc = pf_rtcheck::CheckedAlloc;

pub type H = Harness<'static, App>;

pub fn open(p: Project) -> H {
    let app = App::with_project(p, Prefs { show_welcome: false, ..Default::default() });
    let mut h =
        Harness::builder().with_size(vec2(1440.0, 900.0)).build_ui_state(|ui, app: &mut App| app.frame(ui), app);
    crate::theme::install(&h.ctx);
    h.run_steps(3);
    h
}

pub fn button(h: &mut H, at: Pos2, pressed: bool, modifiers: Modifiers) {
    h.event_modifiers(
        egui::Event::PointerButton { pos: at, button: PointerButton::Primary, pressed, modifiers },
        modifiers,
    );
    h.step();
}
/// Press, move through the points, release.
pub fn drag(h: &mut H, path: &[Pos2], m: Modifiers) {
    h.event_modifiers(egui::Event::PointerMoved(path[0]), m);
    h.step();
    button(h, path[0], true, m);
    for p in path {
        h.event_modifiers(egui::Event::PointerMoved(*p), m);
        h.step();
    }
    button(h, path[path.len() - 1], false, m);
    h.run_steps(2);
}

fn notes(h: &H) -> usize {
    h.state().pattern().map_or(0, |p| p.notes.len())
}

/// Middle of a step cell, found from the row's label button.
fn cell(h: &H, row: &str, step: u32) -> Pos2 {
    let head = h.get_by_label(&format!("Play {row}")).rect();
    let w = h.state().view.cell_w;
    pos2(head.left() + 104.0 + (step as f32 + 0.5) * w, head.center().y)
}

/// Write a picture of the window when `PULSEFERN_SHOTS` names a folder.
/// Rendering needs a graphics driver, so ordinary test runs skip it.
pub fn shot(h: &mut H, name: &str) {
    if let Some(dir) = std::env::var_os("PULSEFERN_SHOTS") {
        h.run_steps(2);
        let img = h.render().expect("render");
        img.save(std::path::Path::new(&dir).join(format!("{name}.png"))).expect("write picture");
    }
}

#[test]
fn drawing_erasing_and_undoing_steps() {
    let mut h = open(starting_project());
    let before = notes(&h);
    shot(&mut h, "m1-steps");
    let at = cell(&h, "Kick", 1);
    drag(&mut h, &[at], Modifiers::NONE);
    assert_eq!(notes(&h), before + 1);
    // A stroke across several cells is one undo step.
    let path: Vec<Pos2> = (5..8).map(|s| cell(&h, "Kick", s)).collect();
    drag(&mut h, &path, Modifiers::NONE);
    assert_eq!(notes(&h), before + 4);
    h.key_press_modifiers(Modifiers::COMMAND, Key::Z);
    h.run_steps(2);
    assert_eq!(notes(&h), before + 1);
    h.key_press_modifiers(Modifiers::COMMAND, Key::Z);
    h.run_steps(2);
    assert_eq!(notes(&h), before);
    h.key_press_modifiers(Modifiers::COMMAND | Modifiers::SHIFT, Key::Z);
    h.run_steps(2);
    assert_eq!(notes(&h), before + 1);
    // Clicking a note removes it.
    drag(&mut h, &[at], Modifiers::NONE);
    assert_eq!(notes(&h), before);
}

#[test]
fn selecting_copying_and_deleting() {
    let mut h = open(starting_project());
    let before = notes(&h);
    let (a, b) = (cell(&h, "Kick", 0) - vec2(8.0, 8.0), cell(&h, "Kick", 7) + vec2(4.0, 4.0));
    drag(&mut h, &[a, b], Modifiers::COMMAND);
    assert_eq!(h.state().view.sel.len(), 2, "two kicks in the first half");
    h.key_press_modifiers(Modifiers::COMMAND, Key::C);
    h.run_steps(2);
    assert_eq!(h.state().clip.len(), 2);
    h.state_mut().view.cursor = (0, 1);
    h.key_press_modifiers(Modifiers::COMMAND, Key::V);
    h.run_steps(2);
    assert_eq!(notes(&h), before + 2);
    let starts: Vec<u32> =
        h.state().pattern().expect("pattern").notes.iter().filter(|n| n.pitch == 0).map(|n| n.start / STEP).collect();
    assert_eq!(starts, [0, 1, 4, 5, 8, 12]);
    h.key_press(Key::Delete);
    h.run_steps(2);
    assert_eq!(notes(&h), before);
}

#[test]
fn keyboard_reaches_the_grid() {
    let mut h = open(starting_project());
    let before = notes(&h);
    let at = cell(&h, "Kick", 1);
    drag(&mut h, &[at], Modifiers::NONE);
    h.key_press(Key::ArrowRight);
    h.run_steps(2);
    assert_eq!(h.state().view.cursor, (0, 2));
    h.key_press(Key::Enter);
    h.run_steps(2);
    assert_eq!(notes(&h), before + 2);
}

#[test]
fn every_panel_draws_for_every_instrument() {
    let mut p = starting_project();
    for k in InstrumentKind::ALL {
        p.add_track(k.name(), Instrument::new(k));
    }
    let mut h = open(p);
    for i in 0..h.state().project().tracks.len() {
        let id = h.state().project().tracks[i].id;
        h.state_mut().select_track(id);
        for b in [Bottom::Sound, Bottom::Mixer, Bottom::Perform, Bottom::Hidden] {
            h.state_mut().view.bottom = b;
            h.run_steps(2);
            shot(&mut h, &format!("panel-{i}-{b:?}"));
        }
    }
    for (n, d) in [("settings", Dialog::Settings), ("help", Dialog::Help), ("unsaved", Dialog::Unsaved(Next::New))] {
        h.state_mut().dialog = Some(d);
        h.run_steps(3);
        shot(&mut h, n);
    }
}

/// Open the drop-down called `name` and take the entry `entry`.
pub fn choose(h: &mut H, name: &str, entry: &str) {
    h.get_by_label(name).scroll_to_me();
    h.run_steps(20);
    h.get_by_label(name).click();
    h.run_steps(3);
    shot(h, &format!("choose-{name}"));
    take(h, entry);
}
/// Click an entry of the open drop-down.
pub fn take(h: &mut H, entry: &str) {
    h.get_by_role_and_label(egui::accesskit::Role::Button, entry).click();
    h.run_steps(3);
}

#[test]
fn routes_are_made_and_undone_in_the_sound_panel() {
    for kind in [InstrumentKind::Bass, InstrumentKind::Fm, InstrumentKind::Granular] {
        let mut p = Project::empty();
        p.add_track("Lead", Instrument::new(kind)).unwrap();
        let mut h = open(p);
        h.state_mut().view.bottom = Bottom::Sound;
        h.run_steps(3);
        choose(&mut h, "Route 1 source", "Mod LFO");
        choose(&mut h, "Route 1 target", "Cutoff");
        let i = h.state().project().tracks[0].instrument.clone();
        let base = kind.mod_base().unwrap() + modulation::ROUTES;
        assert_eq!(i.params[base + modulation::SOURCE] as usize, modulation::source::LFO);
        assert_eq!(i.params[base + modulation::TARGET] as usize, kind.cutoff_param().unwrap());
        assert_eq!(i.params[base + modulation::RANGE], 1.0, "an LFO swings both ways unless told otherwise");
        shot(&mut h, &format!("routes-{}", kind.name()));
        h.key_press_modifiers(Modifiers::COMMAND, Key::Z);
        h.run_steps(2);
        h.key_press_modifiers(Modifiers::COMMAND, Key::Z);
        h.run_steps(2);
        assert_eq!(h.state().project().tracks[0].instrument, Instrument::new(kind));
    }
}

#[test]
fn a_sidechain_offers_the_other_tracks() {
    let mut p = Project::empty();
    let kick = p.add_track("Thump", Instrument::new(InstrumentKind::Drum)).unwrap();
    let bass = p.add_track("Low", Instrument::new(InstrumentKind::Bass)).unwrap();
    let e = Effect::new(SlotId(p.fresh()), EffectKind::Sidechain);
    p.tracks[1].effects.push(e);
    let mut h = open(p);
    h.state_mut().select_track(bass);
    h.state_mut().view.bottom = Bottom::Sound;
    h.run_steps(3);
    let before = h.query_all_by_label("Low").count();
    h.get_by_label("Sidechain source").scroll_to_me();
    h.run_steps(20);
    h.get_by_label("Sidechain source").click();
    h.run_steps(3);
    shot(&mut h, "sidechain");
    assert_eq!(h.query_all_by_label("Low").count(), before, "a track cannot listen to itself");
    take(&mut h, "Thump");
    assert_eq!(h.state().project().tracks[1].effects[0].key, Some(kick));
}

#[test]
fn notes_on_missing_drum_lanes_do_no_harm() {
    let mut p = Project::empty();
    let t = p.add_track("Small kit", Instrument::new(InstrumentKind::Drum)).unwrap();
    let pat = p.tracks[0].patterns[0].id;
    p.add_note(t, pat, Note::new(0, STEP, 11));
    p.add_note(t, pat, Note::new(STEP, STEP, 90));
    p.tracks[0].instrument.lanes.truncate(1);
    let mut h = open(p);
    for e in [Editor::Steps, Editor::Roll, Editor::Tracker, Editor::Song] {
        show(&mut h, e);
        h.key_press_modifiers(Modifiers::COMMAND, Key::A);
        h.run_steps(3);
        shot(&mut h, &format!("missing-lanes-{e:?}"));
    }
    // Moving a selection that reaches beyond the last lane stays in bounds.
    h.state_mut().doc.edit("Note", |p| p.add_note(t, pat, Note::new(0, 4 * STEP, 0)));
    show(&mut h, Editor::Roll);
    h.key_press_modifiers(Modifiers::COMMAND, Key::A);
    h.run_steps(2);
    let grid = h.get_by_label("Piano roll notes").rect();
    let from = pos2(grid.left() + 12.0, grid.bottom() - 7.0);
    drag(&mut h, &[from, from + vec2(60.0, 0.0), from + vec2(60.0, -90.0)], Modifiers::NONE);
    assert_eq!(h.state().pattern().unwrap().notes[0].start, STEP, "the note was caught and moved in time");
    h.state().project().validate().unwrap();
}

/// The last step of a long pattern is narrow on screen, and a note may begin
/// just before it ends.
#[test]
fn notes_at_the_very_end_of_long_patterns_are_drawn() {
    let mut p = poly();
    let (t, pat) = (p.tracks[0].id, p.tracks[0].patterns[0].id);
    p.tracks[0].patterns[0].steps = 64;
    p.add_note(t, pat, Note::new(64 * STEP - 1, STEP, 60));
    let mut h = open(p);
    for e in [Editor::Steps, Editor::Roll, Editor::Tracker, Editor::Song] {
        show(&mut h, e);
    }
}

#[test]
fn an_empty_project_is_usable() {
    let mut h = open(Project::empty());
    h.state_mut().add_track(InstrumentKind::Drum);
    h.run_steps(2);
    let id = h.state().view.track;
    h.state_mut().doc.edit("x", |p| p.remove_track(id));
    h.run_steps(3);
    assert!(h.state().track().is_none());
    h.key_press_modifiers(Modifiers::COMMAND, Key::Z);
    h.run_steps(3);
    assert_eq!(h.state().project().tracks.len(), 1);
}

#[test]
fn layout_settles() {
    let mut h = open(starting_project());
    let x = cell(&h, "Kick", 0).x;
    h.run_steps(40);
    assert_eq!(cell(&h, "Kick", 0).x, x, "the track panel must not creep");
}

pub fn key(h: &mut H, k: Key) {
    h.key_press(k);
    h.run_steps(2);
}
pub fn show(h: &mut H, e: Editor) {
    h.state_mut().view.editor = e;
    h.run_steps(3);
}
fn poly() -> Project {
    let mut p = Project::empty();
    p.add_track("Keys", Instrument::new(InstrumentKind::Poly));
    p
}
fn pattern(h: &H) -> Pattern {
    h.state().pattern().expect("pattern").clone()
}

#[test]
fn piano_roll_adds_moves_resizes_and_deletes() {
    let mut h = open(poly());
    show(&mut h, Editor::Roll);
    let area = h.get_by_label("Piano roll notes").rect();
    let row = h.state().view.roll_h;
    let step = (area.width() - 12.0) / 16.0;
    // Row of C4 (MIDI 60) and the third step.
    let y = area.top() + (127.0 - 60.0 + 0.5) * row;
    let at = |s: f32| pos2(area.left() + s * step, y);
    drag(&mut h, &[at(2.3), at(3.5), at(5.5)], Modifiers::NONE);
    let n = pattern(&h).notes;
    assert_eq!(n.len(), 1);
    assert_eq!((n[0].start, n[0].len, n[0].pitch), (2 * STEP, 4 * STEP, 60), "drawn with the pointer");
    // Drag the body two steps right and three semitones up.
    let to = at(5.3) - vec2(0.0, 3.0 * row);
    drag(&mut h, &[at(3.3), at(4.3), to], Modifiers::NONE);
    let n = pattern(&h).notes;
    assert_eq!((n[0].start, n[0].len, n[0].pitch), (4 * STEP, 4 * STEP, 63));
    // Pull the right edge in.
    let edge = pos2(area.left() + 8.0 * step - 3.0, y - 3.0 * row);
    drag(&mut h, &[edge, edge - vec2(step, 0.0), edge - vec2(2.0 * step, 0.0)], Modifiers::NONE);
    assert_eq!(pattern(&h).notes[0].len, 2 * STEP);
    key(&mut h, Key::ArrowUp);
    assert_eq!(pattern(&h).notes[0].pitch, 64);
    key(&mut h, Key::Delete);
    assert!(pattern(&h).notes.is_empty());
    for _ in 0..5 {
        h.key_press_modifiers(Modifiers::COMMAND, Key::Z);
        h.run_steps(2);
    }
    assert!(pattern(&h).notes.is_empty(), "back to the start");
}

#[test]
fn tracker_enters_notes_commands_and_note_offs() {
    let mut h = open(poly());
    show(&mut h, Editor::Tracker);
    let area = h.get_by_label("Tracker rows").rect();
    drag(&mut h, &[area.min + vec2(12.0, 8.0)], Modifiers::NONE);
    assert_eq!(h.state().view.trk.row, 0);
    key(&mut h, Key::Z);
    key(&mut h, Key::X);
    let n = pattern(&h).notes;
    assert_eq!(n.iter().map(|n| (n.start, n.len, n.pitch)).collect::<Vec<_>>(), [(0, STEP, 60), (STEP, 15 * STEP, 62)]);
    // A note-off three rows further down.
    key(&mut h, Key::ArrowDown);
    key(&mut h, Key::ArrowDown);
    key(&mut h, Key::Num1);
    assert_eq!(pattern(&h).notes[1].len, 3 * STEP);
    // Back to the second note: velocity 40, then command R04.
    for _ in 0..4 {
        key(&mut h, Key::ArrowUp);
    }
    assert_eq!(h.state().view.trk.row, 1);
    key(&mut h, Key::ArrowRight);
    key(&mut h, Key::ArrowRight);
    for t in ["4", "0"] {
        h.event(egui::Event::Text(t.into()));
        h.run_steps(2);
    }
    assert_eq!(pattern(&h).notes[1].vel, 0x40);
    key(&mut h, Key::ArrowUp);
    key(&mut h, Key::ArrowRight);
    for t in ["r", "0", "4"] {
        h.event(egui::Event::Text(t.into()));
        h.run_steps(2);
    }
    let n = pattern(&h).notes;
    assert_eq!((n[1].ratchet, n[1].vel, n[1].pitch), (4, 0x40, 62));
    assert_eq!(n[0], Note { id: n[0].id, ..Note::new(0, STEP, 60) }, "the other note is untouched");
}

/// T06: a dense pattern survives being shown and edited in every view.
#[test]
fn views_share_one_pattern_without_loss() {
    let mut p = poly();
    let slot = SlotId(p.fresh());
    p.tracks[0].effects.push(Effect::new(slot, EffectKind::Delay));
    let (t, pid) = (p.tracks[0].id, p.tracks[0].patterns[0].id);
    for i in 0..12u32 {
        let mut n = Note::new(i * 310 + 7, 200 + i * 90, 48 + (i * 5 % 24) as u8);
        n.vel = 20 + i as u8 * 8;
        n.prob = 100 - i as u8 * 5;
        n.micro = i as i16 * 9 - 50;
        n.ratchet = 1 + (i % 8) as u8;
        n.slide = i as i8 - 6;
        n.accent = i % 2 == 0;
        n.glide = i % 3 == 0;
        n.set_lock(Target::Inst(synth::CUTOFF as u16), Some(300.5 + i as f32));
        n.set_lock(Target::Fx { slot: 0, param: 1 }, Some(0.123));
        p.add_note(t, pid, n);
    }
    let before = p.clone();
    let mut h = open(p);
    for e in [Editor::Steps, Editor::Roll, Editor::Tracker, Editor::Song, Editor::Steps] {
        show(&mut h, e);
        assert_eq!(h.state().project(), &before, "{e:?} only displays");
    }
    // Change one field in the tracker; everything else must stay identical.
    show(&mut h, Editor::Tracker);
    let area = h.get_by_label("Tracker rows").rect();
    drag(&mut h, &[area.min + vec2(12.0, 8.0)], Modifiers::NONE);
    key(&mut h, Key::ArrowRight);
    key(&mut h, Key::ArrowRight);
    for t in ["7", "f"] {
        h.event(egui::Event::Text(t.into()));
        h.run_steps(2);
    }
    let mut want = before.clone();
    want.tracks[0].patterns[0].notes[0].vel = 0x7f;
    assert_eq!(h.state().project(), &want);
    // Transpose another note in the piano roll and a third one's chance in the steps.
    show(&mut h, Editor::Roll);
    h.state_mut().view.sel = vec![want.tracks[0].patterns[0].notes[5].id];
    key(&mut h, Key::ArrowUp);
    // This track stays in key, so the note moves to the next scale tone.
    let (old, new) = (want.tracks[0].patterns[0].notes[5].pitch, pattern(&h).notes[5].pitch);
    assert!(new > old && new <= old + 2 && want.key.contains(new), "{old} to {new}");
    want.tracks[0].patterns[0].notes[5].pitch = new;
    assert_eq!(h.state().project(), &want);
    show(&mut h, Editor::Steps);
    h.state_mut().view.sel = vec![want.tracks[0].patterns[0].notes[8].id];
    h.run_steps(2);
    // The row reads "Chance %" and then its number.
    let name = h.get_by_label("Chance %").rect();
    let field = pos2(name.right() + 20.0, name.center().y);
    drag(&mut h, &[field, field + vec2(20.0, 0.0), field + vec2(60.0, 0.0)], Modifiers::NONE);
    let prob = pattern(&h).notes[8].prob;
    assert!(prob > want.tracks[0].patterns[0].notes[8].prob);
    want.tracks[0].patterns[0].notes[8].prob = prob;
    assert_eq!(h.state().project(), &want);
    let path = std::env::temp_dir().join(format!("pulsefern-t06-{}.pulsefern", std::process::id()));
    pf_project::save(h.state().project(), &path).expect("save");
    let back = pf_project::load(&path).expect("load").project;
    std::fs::remove_file(&path).expect("clean up");
    assert_eq!(back, want);
}

#[test]
fn generated_ideas_do_not_touch_the_project_until_kept() {
    let mut h = open(starting_project());
    let before = h.state().doc.committed().clone();
    h.state_mut().view.bottom = Bottom::Generate;
    h.run_steps(3);
    h.get_by_label("Generate this track").click();
    h.run_steps(3);
    assert!(h.state().doc.auditioning().is_some());
    assert_ne!(h.state().project(), &before, "the idea is shown and played");
    assert_eq!(h.state().doc.committed(), &before);
    shot(&mut h, "generate");
    h.get_by_label("Discard").click();
    h.run_steps(3);
    assert_eq!(h.state().project(), &before);
    h.get_by_label("Generate this track").click();
    h.run_steps(3);
    h.get_by_label("Keep").click();
    h.run_steps(3);
    assert!(h.state().doc.auditioning().is_none());
    assert_ne!(h.state().doc.committed(), &before);
    h.state_mut().run(crate::actions::Action::Undo);
    assert_eq!(h.state().project(), &before, "one undo step");
}

#[test]
fn lock_mode_changes_only_the_selected_notes() {
    let mut h = open(starting_project());
    let id = pattern(&h).notes[0].id;
    let base = h.state().project().tracks[0].instrument.clone();
    h.state_mut().view.sel = vec![id];
    h.state_mut().view.lock_mode = true;
    h.run_steps(2);
    let k = h.get_by_label_contains("Decay ").rect().center();
    drag(&mut h, &[k, k - vec2(0.0, 20.0), k - vec2(0.0, 40.0)], Modifiers::NONE);
    let p = pattern(&h);
    assert_eq!(p.note(id).map(|n| n.locks.len()), Some(1));
    assert!(p.notes.iter().filter(|n| n.id != id).all(|n| n.locks.is_empty()));
    assert_eq!(h.state().project().tracks[0].instrument, base);
}

/// T11 without the listening: every starter opens, shows in every view, can be
/// edited and arranged, survives saving and exports.
#[test]
fn every_starter_works_in_every_view() {
    let dir = std::env::temp_dir().join(format!("pulsefern-ui-{}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("temp dir");
    let mut h = open(pf_content::demo());
    let mut edited = vec![];
    for g in Genre::ALL {
        h.state_mut().finish(Next::Starter(Some(*g)));
        for e in [Editor::Steps, Editor::Roll, Editor::Tracker, Editor::Song] {
            show(&mut h, e);
        }
        let app = h.state_mut();
        let (scene, before) = (app.view.scene, app.project().song.len());
        app.add_section(scene, SectionKind::Outro);
        assert_eq!(app.project().song.len(), before + 1, "{}", g.name());
        app.edit_pattern("Clear", |p| p.clear(&[]));
        app.project().validate().expect("valid");
        let path = dir.join("round.pulsefern");
        pf_project::save(app.project(), &path).expect("save");
        let (a, b) =
            (format!("{:#?}", pf_project::load(&path).expect("load").project), format!("{:#?}", app.project()));
        // A factory sample gets its checksum when it is first saved.
        let lost: Vec<_> = a
            .lines()
            .zip(b.lines())
            .enumerate()
            .filter(|(_, (x, y))| x != y && y.trim() != "hash: \"\",")
            .take(4)
            .collect();
        assert!(
            lost.is_empty() && a.lines().count() == b.lines().count(),
            "{}: loaded and saved differ {lost:?}",
            g.name()
        );
        let mut end = app.project().clone();
        end.song.drain(..end.song.len() - 2);
        for x in &mut end.song {
            (x.bars, x.repeats) = (2, 1);
        }
        end.tempo_marks.clear();
        edited.push(end);
    }
    // Export the ends of the edited songs, a few at a time.
    for group in edited.chunks(4) {
        std::thread::scope(|scope| {
            for p in group {
                let path = dir.join(format!("{}.wav", p.name));
                scope.spawn(move || {
                    let o = pf_engine::RenderOptions { tail_seconds: 0.5, ..Default::default() };
                    let want = pf_engine::music_frames(p, &o) + 24_000;
                    pf_export::write_mix(p, &o, pf_project::WavFormat::Pcm24, &path, |_| true).expect("export");
                    let r = hound::WavReader::open(&path).expect("a WAV file");
                    let s = r.spec();
                    assert_eq!((s.channels, s.sample_rate, s.bits_per_sample), (2, 48_000, 24), "{}", p.name);
                    assert_eq!(u64::from(r.duration()), want, "{}", p.name);
                    let peak = r.into_samples::<i32>().fold(0, |a, x| a.max(x.expect("sample").abs()));
                    assert!(peak > 1 << 18 && peak < 1 << 23, "{} peaks at {peak}", p.name);
                });
            }
        });
    }
    std::fs::remove_dir_all(&dir).expect("clean up");
}

#[test]
fn pictures_of_the_demo() {
    let mut h = open(pf_content::demo());
    let poly = h.state().project().tracks.iter().find(|t| t.instrument.kind == InstrumentKind::Poly).map(|t| t.id);
    for (e, n) in
        [(Editor::Steps, "steps"), (Editor::Roll, "roll"), (Editor::Tracker, "tracker"), (Editor::Song, "song")]
    {
        if let (Some(t), true) = (poly, e == Editor::Roll) {
            h.state_mut().select_track(t);
        }
        show(&mut h, e);
        shot(&mut h, &format!("demo-{n}"));
    }
    h.state_mut().view.editor = Editor::Roll;
    h.state_mut().view.prop = crate::steps::Prop::Automation;
    h.state_mut().browser.shelf = crate::browser::Shelf::Presets;
    h.run_steps(3);
    shot(&mut h, "demo-auto");
    h.state_mut().view.editor = Editor::Steps;
    h.state_mut().view.bottom = Bottom::Perform;
    let mut at = Position::default();
    (at.macros[0], at.macros[2], at.filter, at.division) = (0.6, 0.35, -0.35, 5);
    let p = h.state().project().clone();
    h.state_mut().live.set_position(&p, at);
    h.run_steps(3);
    shot(&mut h, "demo-perform");
    for (n, d) in [("welcome", Dialog::Welcome), ("export", Dialog::Export), ("details", Dialog::Details)] {
        h.state_mut().dialog = Some(d);
        h.run_steps(3);
        shot(&mut h, n);
    }
}

#[test]
fn small_and_scaled_windows_stay_usable() {
    for (n, w, hgt, zoom) in
        [("small", 980.0, 620.0, 1.0), ("scaled", 1920.0, 1200.0, 1.5), ("large", 2560.0, 1440.0, 1.0)]
    {
        let mut h = open(pf_content::demo());
        h.set_size(vec2(w, hgt) / zoom);
        h.set_pixels_per_point(zoom);
        h.state_mut().view.sized = false;
        h.run_steps(4);
        let right = h.get_by_label("Tracker").rect().right();
        assert!(right < w / zoom, "{n}: editor tabs are on screen");
        shot(&mut h, &format!("size-{n}"));
        show(&mut h, Editor::Tracker);
        shot(&mut h, &format!("size-{n}-tracker"));
        show(&mut h, Editor::Roll);
        let (tools, notes) = (h.get_by_label("Draw").rect(), h.get_by_label("Piano roll notes").rect());
        assert!(tools.bottom() <= notes.top() + 4.0, "{n}: the grid starts below its tools");
        shot(&mut h, &format!("size-{n}-roll"));
    }
}

/// T14: plays through the real output while the interface edits at random.
/// Run it with `--release -- --ignored --nocapture live_soak`. Environment:
/// `SOAK_SECONDS` (default 20), `SOAK_BUFFER` (128), `SOAK_LEVEL` (0.02),
/// `SOAK_PROJECT` (a file to play instead of the demo).
#[test]
#[ignore = "needs a sound card"]
fn live_soak() {
    use std::sync::atomic::Ordering::Relaxed;
    use std::time::{Duration, Instant};
    let var = |n: &str, d: f64| std::env::var(n).ok().and_then(|v| v.parse().ok()).unwrap_or(d);
    let (secs, buffer, level) = (var("SOAK_SECONDS", 20.0), var("SOAK_BUFFER", 128.0), var("SOAK_LEVEL", 0.02));
    let db = 20.0 * (level as f32).log10();
    let given = std::env::var("SOAK_PROJECT").ok().map(|path| pf_project::load(path.as_ref()).unwrap().project);
    let song = given.clone().unwrap_or_else(pf_content::demo);
    let prefs = Prefs { show_welcome: false, monitor_db: db, buffer: Some(buffer as u32), ..Default::default() };
    let app = App::with_project(song, prefs);
    let mut h =
        Harness::builder().with_size(vec2(1440.0, 900.0)).build_ui_state(|ui, app: &mut App| app.frame(ui), app);
    crate::theme::install(&h.ctx);
    // MIDI goes to a port of our own, where other programs may listen.
    let mut c = pf_midi_io::MidiConfig::default();
    c.outputs[0] = Some(pf_midi_io::VIRTUAL.into());
    c.clock_out[0] = true;
    h.state_mut().audio.midi = Some(pf_midi_io::Midi::new(pf_midi_io::System::new(), c.clone(), || {}));
    h.state_mut().set_midi_config(c);
    let keys = pf_midi_io::InputConfig { name: "Soak".into(), ..Default::default() };
    let p = h.state().project().clone();
    h.state_mut().audio.open(&p);
    let mut rng = Rng::new(var("SOAK_SEED", 7.0) as u64);
    h.state_mut().play(0);
    let (start, mut slow, mut frames, mut edits) = (Instant::now(), 0u32, 0u32, 0u32);
    while start.elapsed().as_secs_f64() < secs {
        let t = Instant::now();
        let app = h.state_mut();
        if let Some(m) = &app.audio.midi {
            // Two hands, a wheel and a knob, all at once.
            for _ in 0..3 {
                let b = rng.next_u64().to_le_bytes();
                let (key, v) = (24 + b[1] % 72, b[2] & 127);
                let status = [0x90, 0x90, 0x80, 0x80, 0xE0, 0xB0][b[0] as usize % 6];
                let a = if status == 0xB0 { [1, 64, 74, 123][b[1] as usize % 4] } else { key };
                m.router().receive(31, &keys, pf_midi_io::Message::Channel(status, [a, v]), t);
            }
        }
        if rng.unit() < 0.15 {
            edits += 1;
            let pick = |r: &mut Rng, n: usize| ((r.unit() * n as f32) as usize).min(n - 1);
            let (nt, ns) = (app.project().tracks.len(), app.project().scenes.len());
            let track = pick(&mut rng, nt);
            app.select_track(app.project().tracks[track].id);
            match pick(&mut rng, 15) {
                12 => {
                    let on = (rng.unit() < 0.6).then_some(MidiSend { port: 0, channel: track as u8 % 16, sound: true });
                    app.doc.edit("MIDI", |p| p.tracks[track].midi = on);
                }
                13 => app.view.record ^= true,
                0 => app.select_scene(app.project().scenes[pick(&mut rng, ns)].id),
                1 => {
                    let v = rng.unit();
                    app.doc.drag(9, "Volume", |p| p.tracks[track].strip[strip::PAN] = v - 0.5);
                }
                2 => app.edit_pattern("x", |p| p.rotate(&[], 1)),
                3 => {
                    let bpm = 90.0 + rng.unit() as f64 * 80.0;
                    app.doc.edit("Tempo", |p| p.tempo = Tempo::from_bpm(bpm));
                }
                4 => app.run(crate::actions::Action::Undo),
                5 => app.set_song_mode(rng.unit() < 0.3),
                6 => {
                    let k = EffectKind::ALL[pick(&mut rng, EffectKind::ALL.len())];
                    app.doc.edit("Effect", |p| {
                        let e = Effect::new(SlotId(p.fresh()), k);
                        let fx = &mut p.tracks[track].effects;
                        if fx.len() < 3 { fx.push(e) } else { fx.clear() }
                    });
                }
                7 => {
                    let all = pf_content::presets(app.project().tracks[track].instrument.kind);
                    let preset = &all[pick(&mut rng, all.len())];
                    app.doc.edit("Preset", |p| p.tracks[track].instrument = preset.install(p));
                }
                9 => {
                    let mut at = app.live.position(app.doc.project());
                    at.set_axis(Axis::Macro(pick(&mut rng, MACROS) as u8), rng.unit());
                    at.set_axis(Axis::Filter, 0.3 + 0.5 * rng.unit());
                    at.division = pick(&mut rng, DIVISIONS.len()) as u8;
                    at.gate = 0.3 + 0.7 * rng.unit();
                    app.live.set_position(app.doc.project(), at);
                    app.view.bottom = [Bottom::Perform, Bottom::Sound, Bottom::Mixer][pick(&mut rng, 3)];
                }
                10 => {
                    app.view.latch ^= true;
                    let t = app.project().tracks[track].clone();
                    app.live.set_mute(&t, (rng.unit() < 0.3, false));
                    if rng.unit() < 0.2 {
                        app.live.reset();
                    }
                }
                11 => {
                    let place = Place::Track(app.view.track);
                    let all = app.project().targets_at(place);
                    let route = Route { place, target: all[pick(&mut rng, all.len())], amount: rng.unit() - 0.5 };
                    let i = pick(&mut rng, MACROS);
                    app.doc.edit("Route", |p| p.performance.set_route(i, route));
                }
                8 => {
                    let g = Genre::ALL[pick(&mut rng, Genre::ALL.len())];
                    if rng.unit() < 0.1 {
                        match &given {
                            Some(song) => app.doc.edit("Start over", |p| p.clone_from(song)),
                            None => app.finish(Next::Starter(Some(g))),
                        }
                        app.play(0);
                    }
                }
                _ => app.view.editor = [Editor::Steps, Editor::Roll, Editor::Tracker, Editor::Song][pick(&mut rng, 4)],
            }
        }
        if !app.audio.playing() && frames % 120 == 119 {
            app.play(0);
        }
        h.step();
        h.state_mut().sync();
        slow += u32::from(t.elapsed() > Duration::from_millis(33));
        frames += 1;
        std::thread::sleep(Duration::from_millis(16).saturating_sub(t.elapsed()));
    }
    let a = &h.state().audio;
    let (o, t) = (a.output().expect("output"), a.telemetry().expect("telemetry"));
    let s = o.stats.report();
    println!(
        "{} via {}, {} Hz, {}..{} frames, {:.0} s, {} callbacks\nload p50 {:.1} % p95 {:.1} % p99 {:.1} %, max {:.0} us\nmissed deadlines {}, xruns {}, stream errors {}, realtime denied {}\nheap operations in callback {}, dropped commands or events {}\n{frames} interface frames, {slow} over 33 ms, {edits} random actions",
        o.device,
        o.host,
        o.rate,
        s.min_frames,
        s.max_frames,
        secs,
        s.callbacks,
        s.p50 * 100.0,
        s.p95 * 100.0,
        s.p99 * 100.0,
        s.max_micros,
        s.missed_deadlines,
        s.xruns,
        s.errors,
        s.realtime_denied,
        pf_rtcheck::violations(),
        t.dropped.load(Relaxed)
    );
    assert!(a.error.is_none(), "{:?}", a.error);
    assert_eq!(pf_rtcheck::violations(), 0);
}

/// T13: changes buffer, rate and device and loses the device while playing.
/// `SOAK_LEVEL` sets how loud.
#[test]
#[ignore = "needs a sound card"]
fn live_recovery() {
    use std::sync::atomic::Ordering::Relaxed;
    use std::time::{Duration, Instant};
    let level = std::env::var("SOAK_LEVEL").ok().and_then(|v| v.parse::<f32>().ok()).unwrap_or(0.016);
    let prefs = Prefs { show_welcome: false, monitor_db: 20.0 * level.log10(), ..Default::default() };
    let mut app = App::with_project(pf_content::demo(), prefs);
    let before = app.project().clone();
    app.audio.open(&before);
    app.play(0);
    let run = |app: &mut App, what: &str| {
        let t = Instant::now();
        while t.elapsed() < Duration::from_millis(700) {
            app.audio.update(&before);
            std::thread::sleep(Duration::from_millis(10));
        }
        let o = app.audio.output().expect("output");
        let s = o.stats.report();
        let level = app.audio.telemetry().map_or(0.0, |t| t.master.l.get());
        println!(
            "{what}: {} at {} Hz, {}..{} frames, tick {}, level {level:.3}, message {:?}",
            o.device,
            o.rate,
            s.min_frames,
            s.max_frames,
            app.audio.tick(),
            app.audio.error
        );
        assert!(!o.is_silent() && s.callbacks > 0 && app.audio.playing(), "{what}: still playing");
        app.audio.tick()
    };
    let mut last = run(&mut app, "default");
    for (what, buffer, rate, device) in [
        ("512 frames", Some(512), None, None),
        ("128 frames at 44100 Hz", Some(128), Some(44_100), None),
        ("a device that does not exist", Some(256), None, Some("alsa:not-there".to_string())),
    ] {
        app.audio.config = pf_audio_io::AudioConfig { device, rate, buffer };
        app.audio.open(&before);
        let now = run(&mut app, what);
        let got = app.audio.output().expect("output").rate;
        assert!(rate.is_none_or(|r| r == got) || app.audio.error.is_some(), "{what}: a refused rate is reported");
        assert!(now > last, "{what}: carries on from the same place ({last} to {now})");
        last = now;
    }
    app.audio.output().expect("output").simulate_loss();
    let now = run(&mut app, "after losing the device");
    assert!(now > last);
    app.audio.send(pf_engine::Command::Stop);
    std::thread::sleep(Duration::from_millis(100));
    app.audio.update(&before);
    assert!(!app.audio.playing());
    assert_eq!(app.project(), &before);
    assert_eq!(app.audio.telemetry().map(|t| t.dropped.load(Relaxed)), Some(0));
}

#[test]
fn new_tracks_of_every_kind_make_sound() {
    let mut h = open(Project::empty());
    for kind in InstrumentKind::ALL {
        h.state_mut().add_track(kind);
        let app = h.state_mut();
        let pid = app.pattern().expect("a pattern in this scene").id;
        let t = app.view.track;
        let pitch = if kind == InstrumentKind::Drum { 0 } else { 60 };
        app.doc.edit("Note", |p| p.add_note(t, pid, Note::new(0, STEP * 4, pitch)));
        let mut alone = app.project().clone();
        alone.tracks.retain(|x| x.id == t);
        let o = pf_engine::RenderOptions { tail_seconds: 0.0, scene_bars: 1, ..Default::default() };
        let r = pf_engine::render(&alone, &o, |_| true).expect("rendered");
        let peak = r.frames.iter().flatten().fold(0.0f32, |a, x| a.max(x.abs()));
        assert!(peak > 0.02, "{kind:?} peaks at {peak}");
    }
}

#[test]
fn note_properties_are_always_on_screen() {
    let demo = pf_content::demo();
    let tracks = [demo.tracks[0].id, demo.tracks[3].id];
    let mut h = open(demo);
    for size in [vec2(1440.0, 900.0), vec2(1280.0, 720.0), vec2(2560.0, 1440.0)] {
        h.set_size(size);
        for t in tracks {
            h.state_mut().select_track(t);
            for e in [Editor::Steps, Editor::Roll, Editor::Tracker] {
                show(&mut h, e);
                // Low windows leave the row out to make space for the notes.
                let hint = h.query_by_label("Select notes to edit their properties.");
                let Some(row) = hint.or_else(|| h.query_by_label("Chance %")) else {
                    assert!(size.y < 800.0, "{size:?} {e:?}: the row is missing");
                    continue;
                };
                let row = row.rect();
                let below = h.get_by_label("Generate").rect();
                assert!(row.bottom() <= below.top(), "{size:?} {e:?}: {row:?} is under {below:?}");
            }
        }
    }
}
