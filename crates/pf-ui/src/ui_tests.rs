//! Drives the real interface with simulated mouse and keyboard input.
use crate::app::*;
use crate::prefs::Prefs;
use egui::{Key, Modifiers, PointerButton, Pos2, pos2, vec2};
use egui_kittest::{Harness, kittest::Queryable};
use pf_model::*;

pub type H = Harness<'static, App>;

pub fn open(p: Project) -> H {
    let app = App::with_project(p, Prefs { show_welcome: false, ..Default::default() });
    let mut h =
        Harness::builder().with_size(vec2(1440.0, 900.0)).build_ui_state(|ui, app: &mut App| app.frame(ui), app);
    crate::theme::install(&h.ctx);
    h.run_steps(3);
    h
}

fn button(h: &mut H, at: Pos2, pressed: bool, modifiers: Modifiers) {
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
        for b in [Bottom::Sound, Bottom::Mixer, Bottom::Hidden] {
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
