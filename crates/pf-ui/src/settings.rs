//! Modal dialogs: settings, help, unsaved work and crash recovery.
use crate::actions::{Action, describe};
use crate::app::*;
use crate::theme::*;
use crate::widgets::*;
use egui::Key;
use egui::*;
use pf_audio_io::BUFFER_CHOICES;
use pf_model::Genre;

const HELP: &[(&str, &str)] = &[
    (
        "Knobs",
        "Drag up or down. Shift is finer, the wheel and arrow keys nudge, double-click resets, right-click types a value.",
    ),
    (
        "Step editor",
        "Click or drag to add and remove notes. Ctrl-click or the Select tool picks notes. Right-click a note for quick properties. With the grid focused, arrows move the cursor and Enter toggles.",
    ),
    (
        "Lock mode",
        "Select notes, turn on Lock, then turn any knob: only those notes change. Pink marks a locked value.",
    ),
    (
        "Scenes",
        "A scene chooses one pattern per track. Scenes may share patterns; use the Shared button to split one off.",
    ),
    (
        "Performing",
        "The Perform tab has macros, an XY pad, a filter and beat repeat. Right-click any knob and choose Macro to connect it. What you do there is heard at once but only becomes part of the project with Save to project.",
    ),
    (
        "MIDI devices",
        "Keyboards and controllers work as soon as they are plugged in. Settings has channels, outputs, clock and timing. Right-click a knob and choose Control by MIDI to move it from a device. A track sends its notes out under MIDI output in the Sound tab.",
    ),
    (
        "Keyboard notes",
        "Z to M play the lower octave and Q to P the upper one. Minus and Equals change octave. On a drum track the keys play lanes.",
    ),
];

impl App {
    pub fn dialogs(&mut self, ctx: &Context) {
        let Some(mut d) = self.dialog.take() else { return };
        let mut keep = true;
        match &mut d {
            Dialog::Settings => {
                let m = Modal::new(Id::unique("settings")).show(ctx, |ui| {
                    ui.set_width(600.0);
                    ScrollArea::vertical()
                        .max_height(ctx.content_rect().height() * 0.75)
                        .show(ui, |ui| self.settings(ui));
                    ui.separator();
                    ui.button("Close").clicked()
                });
                keep = !m.inner && !(m.should_close() && self.learning.is_none() && self.controls.learn.is_none());
                if !keep {
                    self.learning = None;
                    self.learn(None);
                    if let Err(e) = self.prefs.save() {
                        self.fail(format!("Could not save settings: {e}"));
                    }
                }
            }
            Dialog::Help => {
                let m = Modal::new(Id::unique("help")).show(ctx, |ui| {
                    ui.set_width(600.0);
                    ui.heading("Help");
                    ScrollArea::vertical().max_height(ctx.content_rect().height() * 0.7).show(ui, |ui| {
                        for (t, b) in HELP {
                            ui.label(RichText::new(*t).strong().color(ACCENT));
                            ui.label(*b);
                            ui.add_space(4.0);
                        }
                        ui.separator();
                        Grid::new("keys").num_columns(4).spacing([18.0, 4.0]).show(ui, |ui| {
                            for (i, a) in Action::ALL.iter().enumerate() {
                                ui.label(a.name());
                                ui.label(RichText::new(self.shortcut_text(ctx, *a)).monospace().color(DIM));
                                if i % 2 == 1 {
                                    ui.end_row();
                                }
                            }
                        });
                    });
                    ui.button("Close").clicked()
                });
                keep = !m.inner && !m.should_close();
            }
            Dialog::Welcome => {
                let m = Modal::new(Id::unique("welcome")).show(ctx, |ui| {
                    ui.set_width(620.0);
                    self.welcome(ui)
                });
                keep = !m.inner && !m.should_close();
                if !keep {
                    let _ = self.prefs.save();
                }
            }
            Dialog::Export => {
                let m = Modal::new(Id::unique("export")).show(ctx, |ui| {
                    ui.set_width(440.0);
                    self.export_dialog(ui)
                });
                keep = !m.inner && !m.should_close();
            }
            Dialog::Midi(m) => {
                let r = Modal::new(Id::unique("midi")).show(ctx, |ui| {
                    ui.set_width(420.0);
                    self.midi_dialog(ui, m)
                });
                keep = !r.inner && !r.should_close();
            }
            Dialog::Resample(x) => {
                let m = Modal::new(Id::unique("resample")).show(ctx, |ui| {
                    ui.set_width(420.0);
                    self.resample_dialog(ui, x)
                });
                keep = !m.inner && !m.should_close();
            }
            Dialog::Report { title, intro, lines } => {
                let m = Modal::new(Id::unique("report")).show(ctx, |ui| {
                    ui.set_width(440.0);
                    ui.heading(&*title);
                    ui.label(&*intro);
                    ui.add_space(4.0);
                    for l in lines {
                        ui.label(format!("-  {l}"));
                    }
                    ui.add_space(6.0);
                    ui.button("Close").clicked()
                });
                keep = !m.inner && !m.should_close();
            }
            Dialog::Details => {
                let m = Modal::new(Id::unique("details")).show(ctx, |ui| {
                    ui.set_width(440.0);
                    self.details(ui)
                });
                keep = !m.inner && !m.should_close();
            }
            Dialog::Unsaved(next) => {
                let m = Modal::new(Id::unique("unsaved")).show(ctx, |ui| {
                    ui.set_width(380.0);
                    ui.heading("Save your changes?");
                    ui.label(format!("\"{}\" has changes that are not saved.", self.project().name));
                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        if ui.button("Save").clicked() {
                            return Some(true);
                        }
                        if ui.button("Discard changes").clicked() {
                            return Some(false);
                        }
                        if ui.button("Cancel").clicked() {
                            ui.close();
                        }
                        None
                    })
                    .inner
                });
                let close = m.should_close();
                match m.inner {
                    Some(save) => {
                        keep = false;
                        if !save || self.save(false) {
                            self.finish(next.clone());
                        }
                    }
                    None => keep = !close,
                }
            }
            Dialog::Recover(path) => {
                let m = Modal::new(Id::unique("recover")).show(ctx, |ui| {
                    ui.set_width(400.0);
                    ui.heading("Recover unsaved work?");
                    ui.label("The last session ended unexpectedly. An automatic copy of the project was kept. Your saved files are untouched.");
                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        if ui.button("Recover").clicked() {
                            return Some(true);
                        }
                        if ui.button("Delete the copy").clicked() {
                            return Some(false);
                        }
                        None
                    })
                    .inner
                });
                // No accidental dismissal: this is the only chance to recover.
                if let Some(yes) = m.inner {
                    keep = false;
                    if yes { self.recover(path) } else { pf_project::clear_recovery() }
                }
            }
        }
        if keep && self.dialog.is_none() {
            self.dialog = Some(d);
        }
    }

    /// Start screen: one click to hear something.
    fn welcome(&mut self, ui: &mut Ui) -> bool {
        ui.label(RichText::new(crate::NAME).size(26.0).strong().color(ACCENT));
        ui.label("Start with a genre, or listen to the demo that is already loaded.");
        ui.add_space(8.0);
        let mut go = false;
        ui.horizontal(|ui| {
            if ui.button(RichText::new("Play the demo").strong().size(16.0)).clicked() {
                self.play(0);
                go = true;
            }
            if ui.button("Empty beat").clicked() {
                self.proceed(Next::New);
                go = true;
            }
            if ui.button("Open a project...").clicked() {
                self.proceed(Next::Open(None));
                go = true;
            }
        });
        ui.add_space(8.0);
        Grid::new("genres").num_columns(4).spacing([6.0, 6.0]).show(ui, |ui| {
            for (i, g) in Genre::ALL.iter().enumerate() {
                let b = Button::new(g.name()).min_size(vec2(148.0, 34.0));
                if ui.add(b).on_hover_text(format!("{:.0} BPM", g.bpm())).clicked() {
                    self.proceed(Next::Starter(Some(*g)));
                    go = true;
                }
                if i % 4 == 3 {
                    ui.end_row();
                }
            }
        });
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            ui.checkbox(&mut self.prefs.show_welcome, "Show this at start");
            go |= ui.button("Close").clicked();
        });
        go
    }

    fn details(&mut self, ui: &mut Ui) -> bool {
        ui.heading("Project details");
        Grid::new("details").num_columns(2).spacing([16.0, 6.0]).show(ui, |ui| {
            let mut genre = self.project().genre.clone();
            ui.label("Genre");
            if ui.add(TextEdit::singleline(&mut genre).char_limit(60)).changed() {
                self.doc.drag(80, "Genre", |p| p.genre = genre);
            }
            ui.end_row();
            let mut notes = self.project().notes.clone();
            ui.label("Notes");
            if ui.add(TextEdit::multiline(&mut notes).char_limit(10_000).desired_rows(5)).changed() {
                self.doc.drag(81, "Project notes", |p| p.notes = notes);
            }
            ui.end_row();
            let mut seed = self.project().seed;
            ui.label("Chance seed");
            if ui
                .add(DragValue::new(&mut seed).speed(0.1))
                .on_hover_text("Decides which notes with a chance below 100 % play")
                .changed()
            {
                self.doc.drag(82, "Chance seed", |p| p.seed = seed);
            }
            ui.end_row();
            let mut vary = self.project().vary_chance;
            ui.label("Chance");
            if ui
                .checkbox(&mut vary, "Different on every repeat")
                .on_hover_text("Off: every repeat plays the same notes")
                .changed()
            {
                self.doc.edit("Chance mode", |p| p.vary_chance = vary);
            }
            ui.end_row();
        });
        ui.button("Close").clicked()
    }

    fn settings(&mut self, ui: &mut Ui) {
        ui.heading("Settings");
        ui.label(RichText::new("Audio").strong().color(ACCENT));
        let before = self.prefs.audio();
        Grid::new("audio").num_columns(2).spacing([16.0, 6.0]).show(ui, |ui| {
            ui.label("Output device");
            ui.horizontal(|ui| {
                let now = match &self.prefs.device {
                    None => "System default".to_string(),
                    Some(id) => self
                        .audio
                        .devices
                        .iter()
                        .find(|d| d.id == *id)
                        .map_or_else(|| "Not connected".into(), |d| format!("{} ({})", d.name, d.host)),
                };
                combo(ui, "Output device", 290.0, now, |ui| {
                    ui.selectable_value(&mut self.prefs.device, None, "System default");
                    for d in &self.audio.devices {
                        let mut name = format!("{} ({})", d.name, d.host);
                        if d.is_default {
                            name.push_str(", default");
                        }
                        ui.selectable_value(&mut self.prefs.device, Some(d.id.clone()), name);
                    }
                });
                if self.audio.scanning() {
                    ui.spinner();
                } else if ui.button("Rescan").clicked() {
                    self.audio.rescan();
                }
            });
            ui.end_row();
            ui.label("Sample rate");
            let name = |r: Option<u32>| r.map_or("Device default".to_string(), |r| format!("{r} Hz"));
            combo(ui, "Sample rate", 140.0, name(self.prefs.rate), |ui| {
                for r in [None, Some(44_100), Some(48_000), Some(88_200), Some(96_000)] {
                    ui.selectable_value(&mut self.prefs.rate, r, name(r));
                }
            });
            ui.end_row();
            ui.label("Buffer size");
            let name = |b: Option<u32>| b.map_or("Device default".to_string(), |b| format!("{b} frames"));
            combo(ui, "Buffer size", 140.0, name(self.prefs.buffer), |ui| {
                for b in std::iter::once(None).chain(BUFFER_CHOICES.map(Some)) {
                    ui.selectable_value(&mut self.prefs.buffer, b, name(b));
                }
            });
            ui.end_row();
            ui.label("Listening level");
            let r = ui.add(Slider::new(&mut self.prefs.monitor_db, -60.0..=0.0).suffix(" dB").max_decimals(1));
            if r.on_hover_text("Only what you hear; exports are not affected").changed() {
                self.audio.set_monitor(self.prefs.monitor_gain());
            }
            ui.end_row();
        });
        if self.prefs.audio() != before {
            self.audio.config = self.prefs.audio();
            self.audio.open(&self.live.apply(self.doc.project()));
        }
        if let Some(e) = &self.audio.error {
            ui.label(RichText::new(e).color(BAD));
        }
        if let Some(o) = self.audio.output() {
            let s = o.stats.report();
            let text = format!(
                "Running: {} via {}, {} Hz, {}. Buffer: {} requested, {} to {} frames received ({:.1} ms). This is the buffer period, not the total latency.",
                o.device,
                o.host,
                o.rate,
                o.format,
                o.requested_buffer.map_or("default".into(), |b| b.to_string()),
                s.min_frames,
                s.max_frames,
                s.max_frames as f64 * 1e3 / o.rate as f64
            );
            ui.label(RichText::new(text).color(DIM));
        }

        self.midi_settings(ui);

        ui.add_space(8.0);
        ui.label(RichText::new("Display").strong().color(ACCENT));
        ui.horizontal(|ui| {
            ui.label("Interface size");
            for z in [0.8, 0.9, 1.0, 1.15, 1.3, 1.5, 1.75, 2.0] {
                if ui.selectable_label((self.prefs.zoom - z).abs() < 0.01, format!("{:.0} %", z * 100.0)).clicked() {
                    self.prefs.zoom = z;
                    ui.ctx().set_zoom_factor(z);
                }
            }
        });

        ui.add_space(8.0);
        ui.label(RichText::new("Shortcuts").strong().color(ACCENT));
        ui.label(RichText::new("Click one, then press the new keys. Escape cancels.").color(DIM));
        if let Some(a) = self.learning {
            let got = ui.input(|i| {
                i.events.iter().find_map(|e| match e {
                    Event::Key { key, pressed: true, modifiers, .. } => Some((*modifiers, *key)),
                    _ => None,
                })
            });
            if let Some((m, k)) = got {
                self.learning = None;
                if k != Key::Escape {
                    let text = describe(m, k);
                    let clash = Action::ALL.iter().find(|b| {
                        **b != a && self.shortcut(**b).is_some_and(|s| describe(s.modifiers, s.logical_key) == text)
                    });
                    match clash {
                        Some(b) => self.fail(format!("{text} is already used for \"{}\".", b.name())),
                        None => {
                            self.prefs.shortcuts.insert(a, text);
                        }
                    }
                }
            }
        }
        Grid::new("shortcuts").num_columns(3).spacing([16.0, 4.0]).show(ui, |ui| {
            for a in Action::ALL {
                ui.label(a.name());
                let text =
                    if self.learning == Some(*a) { "press keys...".into() } else { self.shortcut_text(ui.ctx(), *a) };
                if ui.button(RichText::new(text).monospace()).clicked() {
                    self.learning = Some(*a);
                }
                if self.prefs.shortcuts.contains_key(a) && ui.small_button("Reset").clicked() {
                    self.prefs.shortcuts.remove(a);
                }
                ui.end_row();
            }
        });
    }
}
