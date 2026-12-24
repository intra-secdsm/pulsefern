//! What the knobs, buttons and keys of a MIDI controller do. Assignments
//! belong to the computer: they name controls in a way that fits any project.
use crate::actions::Action;
use crate::app::*;
use crate::theme::*;
use crate::widgets::*;
use egui::*;
use pf_midi_io::{InEvent, Source};
use pf_model::*;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

/// Which channel strip a knob belongs to.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Where {
    /// Whichever track is selected.
    Selected,
    /// By position in the track list.
    Track(u8),
    Return(u8),
    Master,
}

/// A knob by the name it has in every project, not by its number.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Knob {
    Sound(String),
    /// Drum lane and parameter.
    Drum(u8, String),
    Strip(String),
    /// Position of the effect and parameter.
    Effect(u8, String),
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Dest {
    Macro(u8),
    PadX,
    PadY,
    Filter,
    Resonance,
    Gate,
    Fade,
    Knob(Where, Knob),
    /// Beat repeat of this length while held.
    Repeat(u8),
    Mute(u8),
    Solo(u8),
    Scene(u8),
    Action(Action),
}

/// How the values of a control are meant.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Turn {
    /// 0 to 127 is the whole travel.
    #[default]
    Position,
    /// Endless knobs that send 1, 2... one way and 127, 126... the other.
    Steps,
    /// Endless knobs that send 65, 66... one way and 63, 62... the other.
    StepsAround64,
}

impl Turn {
    const ALL: [(Turn, &str); 3] =
        [(Turn::Position, "0 to 127"), (Turn::Steps, "Endless, 1 / 127"), (Turn::StepsAround64, "Endless, 65 / 63")];
    fn steps(self, v: u8) -> Option<i32> {
        match self {
            Turn::Position => None,
            Turn::Steps => Some(if v < 64 { v as i32 } else { v as i32 - 128 }),
            Turn::StepsAround64 => Some(v as i32 - 64),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Mapping {
    pub source: Source,
    pub to: Dest,
    #[serde(default)]
    pub turn: Turn,
}

/// Commands that make sense on a button, away from the computer.
const BUTTONS: &[Action] = &[
    Action::PlayPause,
    Action::Stop,
    Action::Restart,
    Action::Record,
    Action::Metronome,
    Action::TapTempo,
    Action::Repeat,
    Action::PrevTrack,
    Action::NextTrack,
    Action::Mute,
    Action::Solo,
    Action::OctaveDown,
    Action::OctaveUp,
    Action::Undo,
    Action::Redo,
    Action::Panic,
];

/// One undo step for everything turned at the same time.
const DRAG: u64 = 0x4d49_4449;

/// Position of a control as 0 to 1, with the middle exactly in the middle.
fn position(v: u8) -> f32 {
    if v <= 64 { v as f32 / 128.0 } else { 0.5 + (v as f32 - 64.0) / 126.0 }
}

pub fn source_name(s: Source) -> String {
    match s {
        Source::Control { channel, number } => format!("CC {number}, channel {}", channel + 1),
        Source::Note { channel, note } => {
            let name = NOTE_NAMES[note as usize % 12];
            format!("Key {name}{}, channel {}", note as i32 / 12 - 1, channel + 1)
        }
    }
}

impl Knob {
    fn of(p: &Project, place: Place, t: Target) -> Option<Self> {
        let key = p.spec_at(place, t)?.key.to_string();
        let drum = matches!(place, Place::Track(id) if p.track(id).is_some_and(|t| t.instrument.is_drum()));
        Some(match t {
            Target::Inst(i) if drum => Knob::Drum((i / DRUM_STRIDE) as u8, key),
            Target::Inst(_) => Knob::Sound(key),
            Target::Strip(_) => Knob::Strip(key),
            Target::Fx { slot, .. } => Knob::Effect(slot, key),
        })
    }
    /// Find it in this project, where it may not exist.
    fn find(&self, p: &Project, place: Place) -> Option<Target> {
        p.targets_at(place).into_iter().find(|t| Self::of(p, place, *t).as_ref() == Some(self))
    }
    fn label(&self) -> String {
        match self {
            Knob::Sound(k) | Knob::Strip(k) => k.replace('_', " "),
            Knob::Drum(l, k) => format!("lane {} {}", l + 1, k.replace('_', " ")),
            Knob::Effect(s, k) => format!("effect {} {}", s + 1, k.replace('_', " ")),
        }
    }
}

impl Dest {
    /// Pressed rather than turned.
    pub fn is_button(&self) -> bool {
        matches!(self, Dest::Repeat(_) | Dest::Mute(_) | Dest::Solo(_) | Dest::Scene(_) | Dest::Action(_))
    }
}

/// What the interface remembers about controllers while it runs.
#[derive(Default)]
pub struct Controls {
    /// Waiting for a control to be moved, to put it in charge of this.
    pub learn: Option<Dest>,
    /// By source: where it was last, and what it last set.
    seen: HashMap<Source, (f32, Option<f32>)>,
    /// Button that keeps the beat repeat going.
    pub repeat: Option<Source>,
}

impl App {
    pub fn dest_name(&self, d: &Dest) -> String {
        let p = self.project();
        let track = |i: u8| p.tracks.get(i as usize).map_or(format!("track {}", i + 1), |t| t.name.clone());
        match d {
            Dest::Macro(i) => p.performance.macros.get(*i as usize).map_or(String::new(), |m| m.name.clone()),
            Dest::PadX => "XY pad sideways".into(),
            Dest::PadY => "XY pad up and down".into(),
            Dest::Filter => "Mix filter".into(),
            Dest::Resonance => "Mix filter resonance".into(),
            Dest::Gate => "Beat repeat gate".into(),
            Dest::Fade => "Beat repeat fade".into(),
            Dest::Repeat(i) => format!("Repeat {} while held", DIVISIONS.get(*i as usize).map_or("", |d| d.0)),
            Dest::Mute(i) => format!("Mute {}", track(*i)),
            Dest::Solo(i) => format!("Solo {}", track(*i)),
            Dest::Scene(i) => {
                p.scenes.get(*i as usize).map_or(format!("Scene number {}", i + 1), |s| format!("Launch {}", s.name))
            }
            Dest::Action(a) => a.name().into(),
            Dest::Knob(w, k) => {
                let place = match w {
                    Where::Selected => "Selected track".into(),
                    Where::Track(i) => track(*i),
                    Where::Return(i) => p.place_name(Place::Return(*i)).to_string(),
                    Where::Master => "Master".into(),
                };
                format!("{place}: {}", k.label())
            }
        }
    }

    /// The controls changed: tell the thread that sorts messages.
    pub fn controls_changed(&mut self) {
        if let Some(m) = &self.audio.midi {
            m.router().set_mapped(self.prefs.controls.iter().map(|m| m.source));
        }
        if let Err(e) = self.prefs.save() {
            self.fail(format!("Could not save settings: {e}"));
        }
    }
    pub fn learn(&mut self, d: Option<Dest>) {
        if let Some(m) = &self.audio.midi {
            m.router().learning = d.is_some();
        }
        self.controls.learn = d;
    }

    /// Act on what the controllers did since the last frame.
    pub fn control_events(&mut self, events: Vec<InEvent>) {
        // Of a control that was swept only the latest position counts.
        let mut latest: Vec<(Mapping, u8)> = vec![];
        let mut turned: Vec<(Mapping, i32)> = vec![];
        for e in events {
            if self.controls.learn.is_some() {
                self.learned(e);
                continue;
            }
            let Some(m) = self.prefs.controls.iter().find(|m| m.source == e.source).cloned() else { continue };
            if m.to.is_button() {
                let on = if matches!(e.source, Source::Note { .. }) { e.value > 0 } else { e.value >= 64 };
                self.press(&m, on);
            } else if let Some(n) = m.turn.steps(e.value) {
                match turned.iter_mut().find(|t| t.0.source == m.source) {
                    Some(t) => t.1 += n,
                    None => turned.push((m, n)),
                }
            } else {
                match latest.iter_mut().find(|l| l.0.source == m.source) {
                    Some(l) => l.1 = e.value,
                    None => latest.push((m, e.value)),
                }
            }
        }
        // A pad may also go up unseen: unplugged, or given another task.
        if let Some(s) = self.controls.repeat {
            let mapped = self.prefs.controls.iter().any(|m| m.source == s && matches!(m.to, Dest::Repeat(_)));
            let down = self.audio.midi.as_ref().is_none_or(|m| m.router().is_down(s));
            if !(mapped && down) {
                self.controls.repeat = None;
            }
        }
        for (m, v) in latest {
            self.move_to(&m, position(v));
        }
        for (m, n) in turned {
            if let Some((now, step)) = self.control_value(&m.to) {
                // Choices move by one entry at a time, everything else finely.
                self.set_control(&m.to, now + n as f32 * step.unwrap_or(1.0 / 128.0));
            }
        }
    }

    fn learned(&mut self, e: InEvent) {
        let Some(to) = self.controls.learn.clone() else { return };
        let key = matches!(e.source, Source::Note { .. });
        if e.value == 0 {
            return; // the end of what was pressed before
        }
        if key && !to.is_button() {
            return self.toast("That is a key or pad. Move a knob, slider or wheel instead.");
        }
        self.toast(format!("{} now controls {}.", source_name(e.source), self.dest_name(&to)));
        self.learn(None);
        self.prefs.controls.retain(|m| m.source != e.source);
        self.prefs.controls.push(Mapping { source: e.source, to, turn: Turn::default() });
        self.controls_changed();
    }

    fn press(&mut self, m: &Mapping, on: bool) {
        if let Dest::Repeat(i) = m.to {
            if on {
                let mut at = self.live.position(self.doc.project());
                at.division = i.min(DIVISIONS.len() as u8 - 1);
                self.live.set_position(self.doc.project(), at);
                self.controls.repeat = Some(m.source);
            } else if self.controls.repeat == Some(m.source) {
                self.controls.repeat = None;
            }
            return;
        }
        if !on {
            return;
        }
        match m.to {
            Dest::Action(a) => self.run(a),
            Dest::Scene(i) => {
                if let Some(s) = self.project().scenes.get(i as usize).map(|s| s.id) {
                    self.select_scene(s);
                }
            }
            Dest::Mute(i) | Dest::Solo(i) => {
                if let Some(t) = self.doc.project().tracks.get(i as usize) {
                    let (mute, solo) = self.live.mute(t);
                    let v = if matches!(m.to, Dest::Mute(_)) { (!mute, solo) } else { (mute, !solo) };
                    self.live.set_mute(t, v);
                }
            }
            _ => {}
        }
    }

    /// Follow a knob that has a position of its own.
    fn move_to(&mut self, m: &Mapping, v: f32) {
        let Some((now, _)) = self.control_value(&m.to) else { return };
        let (last, set) = self.controls.seen.get(&m.source).copied().map_or((None, None), |s| (Some(s.0), s.1));
        let hooked = set.is_some_and(|s| (s - now).abs() < 0.01);
        let met = (v - now).abs() < 0.03 || last.is_some_and(|l| (l - now) * (v - now) <= 0.0);
        let take = !self.prefs.pick_up || hooked || met;
        if take {
            self.set_control(&m.to, v);
        }
        let set = if take { self.control_value(&m.to).map(|c| c.0) } else { None };
        self.controls.seen.insert(m.source, (v, set));
    }

    fn knob_at(&self, w: Where, k: &Knob) -> Option<(Place, Target, &'static ParamSpec)> {
        let p = self.project();
        let place = match w {
            Where::Selected => Place::Track(self.view.track),
            Where::Track(i) => Place::Track(p.tracks.get(i as usize)?.id),
            Where::Return(i) => Place::Return(i),
            Where::Master => Place::Master,
        };
        let t = k.find(p, place)?;
        Some((place, t, p.spec_at(place, t)?))
    }

    /// Where a control stands from 0 to 1, and the size of its steps if it
    /// has any.
    fn control_value(&self, d: &Dest) -> Option<(f32, Option<f32>)> {
        let p = self.project();
        let at = self.live.position(p);
        let v = match d {
            Dest::Macro(i) => *at.macros.get(*i as usize)?,
            Dest::PadX => at.axis(p.performance.x),
            Dest::PadY => at.axis(p.performance.y),
            Dest::Filter => at.filter * 0.5 + 0.5,
            Dest::Resonance => at.resonance,
            Dest::Gate => at.gate,
            Dest::Fade => at.fade,
            Dest::Knob(w, k) => {
                let (place, t, spec) = self.knob_at(*w, k)?;
                let step = (spec.curve == Curve::Stepped).then(|| 1.0 / (spec.max - spec.min).max(1.0));
                return Some((spec.to_norm(p.value_at(place, t)?), step));
            }
            _ => return None,
        };
        Some((v, None))
    }

    fn set_control(&mut self, d: &Dest, v: f32) {
        let v = v.clamp(0.0, 1.0);
        if let Dest::Knob(w, k) = d {
            if let Some((place, t, spec)) = self.knob_at(*w, k) {
                let v = spec.from_norm(v);
                if self.project().value_at(place, t) != Some(v) {
                    self.doc.drag(DRAG, "MIDI controls", |p| p.set_at(place, t, v));
                }
            }
            return;
        }
        let p = self.doc.project();
        let (x, y) = (p.performance.x, p.performance.y);
        let mut at = self.live.position(p);
        match d {
            Dest::Macro(i) => at.macros[*i as usize % MACROS] = v,
            Dest::PadX => at.set_axis(x, v),
            Dest::PadY => at.set_axis(y, v),
            Dest::Filter => at.filter = v * 2.0 - 1.0,
            Dest::Resonance => at.resonance = v,
            Dest::Gate => at.gate = v.max(0.05),
            Dest::Fade => at.fade = v,
            _ => {}
        }
        self.live.set_position(p, at);
    }

    // ----- Choosing -----

    /// Part of a control's context menu.
    pub fn learn_menu(&mut self, ui: &mut Ui, d: Dest) {
        if ui.button("Control by MIDI...").clicked() {
            self.learn(Some(d.clone()));
            ui.close();
        }
        self.forget_item(ui, |m| m.to == d);
    }
    /// The same for a knob, which can stand for the same knob of any track.
    pub fn learn_knob(&mut self, ui: &mut Ui, place: Place, target: Target) {
        let p = self.project();
        let Some(k) = Knob::of(p, place, target) else { return };
        let at = match place {
            Place::Track(id) => match p.tracks.iter().position(|t| t.id == id) {
                Some(i) => Where::Track(i as u8),
                None => return,
            },
            Place::Return(i) => Where::Return(i),
            Place::Master => Where::Master,
        };
        if let Where::Track(i) = at {
            ui.menu_button("Control by MIDI", |ui| {
                for (w, n) in [
                    (Where::Selected, "On whichever track is selected".to_string()),
                    (at, format!("Always on track {}", i + 1)),
                ] {
                    if ui.button(n).clicked() {
                        self.learn(Some(Dest::Knob(w, k.clone())));
                        ui.close();
                    }
                }
            });
            self.forget_item(ui, |m| {
                m.to == Dest::Knob(at, k.clone()) || m.to == Dest::Knob(Where::Selected, k.clone())
            });
        } else {
            self.learn_menu(ui, Dest::Knob(at, k));
        }
    }
    fn forget_item(&mut self, ui: &mut Ui, which: impl Fn(&Mapping) -> bool) {
        if self.prefs.controls.iter().any(&which) && ui.button("Remove MIDI control").clicked() {
            self.prefs.controls.retain(|m| !which(m));
            self.controls_changed();
            ui.close();
        }
    }

    /// Shown over everything while waiting for a control.
    pub fn learn_banner(&mut self, ctx: &Context) {
        let Some(d) = self.controls.learn.clone() else { return };
        let none = self.audio.midi.as_ref().is_none_or(|m| !m.info().inputs.iter().any(|i| i.open));
        let area =
            Area::new(Id::unique("midi learn")).order(Order::Tooltip).anchor(Align2::CENTER_TOP, vec2(0.0, 70.0));
        let mut cancel = false;
        area.show(ctx, |ui| {
            Frame::popup(ui.style()).stroke(Stroke::new(1.5, ACCENT)).inner_margin(12.0).show(ui, |ui| {
                ui.horizontal(|ui| {
                    let what =
                        if d.is_button() { "Press a button, key or pad" } else { "Move a knob, slider or wheel" };
                    ui.label(RichText::new(format!("{what} for \"{}\"", self.dest_name(&d))).strong());
                    cancel = ui.button("Cancel").clicked();
                });
                if none {
                    ui.label(
                        RichText::new("No MIDI input is in use. Connect one, or switch it on in Settings.").color(WARN),
                    );
                }
            })
        });
        if cancel || ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            self.learn(None);
        }
    }

    /// The list in the settings.
    pub fn control_list(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            ui.menu_button("+ Control", |ui| self.dest_menu(ui));
            ui.checkbox(&mut self.prefs.pick_up, "Knobs wait until they meet the value")
                .on_hover_text("Prevents jumps when a knob on the device stands elsewhere than the one on screen");
        });
        if self.prefs.controls.is_empty() {
            let text = "Nothing assigned yet. Add a control here, or right-click any knob and choose Control by MIDI.";
            ui.label(RichText::new(text).color(DIM));
            return;
        }
        let (mut remove, mut changed) = (None, false);
        Grid::new("midi controls").num_columns(4).spacing([14.0, 4.0]).show(ui, |ui| {
            for (i, m) in self.prefs.controls.clone().into_iter().enumerate() {
                ui.label(source_name(m.source));
                let name = self.dest_name(&m.to);
                ui.allocate_ui_with_layout(vec2(210.0, 20.0), Layout::left_to_right(Align::Center), |ui| {
                    ui.set_min_width(210.0);
                    ui.add(Label::new(&name).truncate()).on_hover_text(&name);
                });
                if !m.to.is_button() && matches!(m.source, Source::Control { .. }) {
                    let now = Turn::ALL.iter().find(|t| t.0 == m.turn).map_or("", |t| t.1);
                    ui.push_id(i, |ui| {
                        combo(ui, &format!("Values for {name}"), 130.0, now, |ui| {
                            for (t, n) in Turn::ALL {
                                changed |= ui.selectable_value(&mut self.prefs.controls[i].turn, t, n).changed();
                            }
                        });
                    });
                } else {
                    ui.label("");
                }
                if ui.small_button("Remove").clicked() {
                    remove = Some(i);
                }
                ui.end_row();
            }
        });
        if let Some(i) = remove {
            self.prefs.controls.remove(i);
        }
        if changed || remove.is_some() {
            self.controls_changed();
        }
    }

    fn dest_menu(&mut self, ui: &mut Ui) {
        let p = self.project();
        let (tracks, scenes) = (p.tracks.len() as u8, p.scenes.len() as u8);
        let place = Place::Track(self.view.track);
        let strip = (0..strip::COUNT).filter_map(|i| Knob::of(p, place, Target::Strip(i as u8)));
        let selected = strip.map(|k| Dest::Knob(Where::Selected, k)).collect();
        let mix = vec![Dest::PadX, Dest::PadY, Dest::Filter, Dest::Resonance, Dest::Gate, Dest::Fade];
        let groups: [(&str, Vec<Dest>); 8] = [
            ("Macros", (0..MACROS as u8).map(Dest::Macro).collect()),
            ("Pad, filter and repeat", mix),
            ("Beat repeat buttons", (0..DIVISIONS.len() as u8).map(Dest::Repeat).collect()),
            ("Transport and commands", BUTTONS.iter().map(|a| Dest::Action(*a)).collect()),
            ("Scenes", (0..scenes).map(Dest::Scene).collect()),
            ("Mute", (0..tracks).map(Dest::Mute).collect()),
            ("Solo", (0..tracks).map(Dest::Solo).collect()),
            ("Mixer of the selected track", selected),
        ];
        for (name, all) in groups {
            ui.menu_button(name, |ui| {
                ScrollArea::vertical().max_height(420.0).show(ui, |ui| {
                    for d in all {
                        if ui.button(self.dest_name(&d)).clicked() {
                            self.learn(Some(d));
                            ui.close();
                        }
                    }
                });
            });
        }
    }
}
