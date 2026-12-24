use crate::actions::Action;
use crate::app::*;
use crate::theme::*;
use crate::widgets::*;
use egui::Key;
use egui::*;
use pf_engine::Quant;
use pf_model::*;
use std::sync::atomic::Ordering::Relaxed;

/// Transport glyphs are drawn, so they do not depend on installed fonts.
#[derive(Clone, Copy)]
enum Glyph {
    Play,
    Pause,
    Stop,
    Restart,
}

fn glyph_button(ui: &mut Ui, g: Glyph, lit: bool, tip: String) -> Response {
    let (rect, r) = ui.allocate_exact_size(vec2(38.0, 34.0), Sense::click());
    let fill = if r.hovered() { Color32::from_rgb(58, 63, 74) } else { RAISED };
    let p = ui.painter();
    p.rect(rect, 5.0, fill, Stroke::new(1.0, if r.has_focus() { ACCENT } else { LINE }), StrokeKind::Inside);
    let ink = if lit { GOOD } else { TEXT };
    let c = rect.center();
    let tri = |x: f32| {
        Shape::convex_polygon(
            vec![c + vec2(x - 5.0, -7.0), c + vec2(x + 7.0, 0.0), c + vec2(x - 5.0, 7.0)],
            ink,
            Stroke::NONE,
        )
    };
    match g {
        Glyph::Play => {
            p.add(tri(0.0));
        }
        Glyph::Pause => {
            for x in [-4.0, 4.0] {
                p.rect_filled(Rect::from_center_size(c + vec2(x, 0.0), vec2(4.0, 14.0)), 1.0, ink);
            }
        }
        Glyph::Stop => {
            p.rect_filled(Rect::from_center_size(c, vec2(12.0, 12.0)), 1.0, ink);
        }
        Glyph::Restart => {
            p.rect_filled(Rect::from_center_size(c + vec2(-8.0, 0.0), vec2(3.0, 14.0)), 1.0, ink);
            p.add(tri(2.0));
        }
    }
    r.widget_info(|| WidgetInfo::labeled(Role::Button, true, &tip));
    r.on_hover_text(tip)
}

impl App {
    fn tip(&self, ctx: &Context, a: Action) -> String {
        format!("{} ({})", a.name(), self.shortcut_text(ctx, a))
    }
    fn menu_item(&mut self, ui: &mut Ui, a: Action, enabled: bool) {
        let b = Button::new(a.name()).shortcut_text(self.shortcut_text(ui.ctx(), a));
        if ui.add_enabled(enabled, b).clicked() {
            self.run(a);
            ui.close();
        }
    }

    pub fn transport(&mut self, ui: &mut Ui) {
        let ctx = ui.ctx().clone();
        ui.add_space(4.0);
        ui.horizontal_wrapped(|ui| {
            ui.menu_button("Project", |ui| {
                for a in [Action::New, Action::Open, Action::Save, Action::SaveAs] {
                    self.menu_item(ui, a, true);
                }
                self.menu_item(ui, Action::ImportMidi, true);
                self.menu_item(ui, Action::Export, true);
                ui.separator();
                for (n, d) in [("Start screen", Dialog::Welcome), ("Project details", Dialog::Details)] {
                    if ui.button(n).clicked() {
                        self.dialog = Some(d);
                        ui.close();
                    }
                }
                if ui.button("Settings").clicked() {
                    self.dialog = Some(Dialog::Settings);
                    ui.close();
                }
                self.menu_item(ui, Action::Help, true);
                ui.separator();
                if ui.button("Quit").clicked() {
                    self.proceed(Next::Quit);
                    ui.close();
                }
            });
            ui.menu_button("Edit", |ui| {
                let (u, r) = (self.doc.undo_label().is_some(), self.doc.redo_label().is_some());
                self.menu_item(ui, Action::Undo, u);
                self.menu_item(ui, Action::Redo, r);
                ui.separator();
                let s = !self.view.sel.is_empty();
                self.menu_item(ui, Action::Cut, s);
                self.menu_item(ui, Action::Copy, s);
                let c = !self.clip.is_empty();
                self.menu_item(ui, Action::Paste, c);
                self.menu_item(ui, Action::Delete, s);
                self.menu_item(ui, Action::SelectAll, true);
                ui.separator();
                self.menu_item(ui, Action::Resample, true);
            });
            ui.separator();

            if glyph_button(ui, Glyph::Restart, false, self.tip(&ctx, Action::Restart)).clicked() {
                self.run(Action::Restart);
            }
            let playing = self.audio.playing();
            let g = if playing { Glyph::Pause } else { Glyph::Play };
            if glyph_button(ui, g, playing, self.tip(&ctx, Action::PlayPause)).clicked() {
                self.run(Action::PlayPause);
            }
            if glyph_button(ui, Glyph::Stop, false, self.tip(&ctx, Action::Stop)).clicked() {
                self.run(Action::Stop);
            }

            let sig = self.project().sig;
            let tick = self.audio.tick();
            let (bar, beat) = (sig.bar_ticks() as u64, sig.beat_ticks() as u64);
            let counting = self.audio.telemetry().is_some_and(|t| t.counting_in.load(Relaxed));
            let pos =
                if counting { "count-in".into() } else { format!("{:>3}.{}", tick / bar + 1, tick % bar / beat + 1) };
            Frame::new().fill(WELL).corner_radius(4.0).inner_margin(Margin::symmetric(10, 5)).show(ui, |ui| {
                ui.add(Label::new(RichText::new(pos).font(FontId::monospace(19.0)).color(ACCENT)).selectable(false))
                    .on_hover_text("Bar and beat");
            });

            ui.separator();
            if !self.external_tempo(ui) {
                let mut bpm = self.project().tempo.bpm();
                ui.label(RichText::new("BPM").color(DIM));
                let r = ui.add(DragValue::new(&mut bpm).range(MIN_BPM..=MAX_BPM).speed(0.1).max_decimals(2));
                if r.on_hover_text("Tempo. Drag, or click to type.").changed() {
                    self.doc.drag(1, "Tempo", |p| p.tempo = Tempo::from_bpm(bpm));
                }
                if ui.button("Tap").on_hover_text(self.tip(&ctx, Action::TapTempo)).clicked() {
                    self.run(Action::TapTempo);
                }
            }
            let mut s = sig;
            combo(ui, "Time signature", 52.0, s.label(), |ui| {
                for c in TimeSig::CHOICES {
                    ui.selectable_value(&mut s, c, c.label());
                }
            });
            if s != sig {
                self.doc.edit("Time signature", |p| p.sig = s);
            }

            let mut swing = self.project().swing;
            let mut pct = swing.permille as f64 / 10.0;
            ui.label(RichText::new("Swing").color(DIM));
            let r = ui.add(DragValue::new(&mut pct).range(50.0..=75.0).speed(0.1).max_decimals(1).suffix(" %"));
            if r.on_hover_text("50 % is straight, 66.7 % is triplet feel").changed() {
                swing.permille = (pct * 10.0).round() as u16;
                self.doc.drag(2, "Swing", |p| p.swing = swing);
            }
            let eighth = swing.unit == SwingUnit::Eighth;
            if ui.button(if eighth { "1/8" } else { "1/16" }).on_hover_text("Grid the swing applies to").clicked() {
                let unit = if eighth { SwingUnit::Sixteenth } else { SwingUnit::Eighth };
                self.doc.edit("Swing grid", |p| p.swing.unit = unit);
            }

            let mut key = self.project().key;
            ui.label(RichText::new("Key").color(DIM));
            combo(ui, "Key", 44.0, NOTE_NAMES[key.root as usize], |ui| {
                for (i, n) in NOTE_NAMES.iter().enumerate() {
                    ui.selectable_value(&mut key.root, i as u8, *n);
                }
            });
            combo(ui, "Scale", 112.0, key.scale.name(), |ui| {
                for s in Scale::ALL {
                    ui.selectable_value(&mut key.scale, s, s.name());
                }
            });
            if key != self.project().key {
                self.doc.edit("Key", |p| p.key = key);
            }

            let song = self.audio.song_mode();
            for (n, on, tip) in [("Scene", false, "Loop the chosen scene"), ("Song", true, "Play the arrangement")] {
                if ui.selectable_label(song == on, n).on_hover_text(tip).clicked() {
                    self.set_song_mode(on);
                }
            }
            if lamp(ui, "Rec", self.view.record, BAD, &self.tip(&ctx, Action::Record)).clicked() {
                self.view.record ^= true;
            }
            let m = self.audio.metronome;
            if lamp(ui, "Click", m, ACCENT, &self.tip(&ctx, Action::Metronome)).clicked() {
                self.run(Action::Metronome);
            }
            if lamp(ui, "Count-in", self.view.count_in, ACCENT, "Count in one bar before playing").clicked() {
                self.view.count_in ^= true;
            }
            // Whatever colours the sound from another tab stays visible here.
            let repeat = lamp(ui, "Repeat", self.live.repeating, ACCENT, &self.tip(&ctx, Action::Repeat));
            if repeat.clicked() {
                self.view.latch ^= true;
            }
            if self.live.changed() || self.live.bypass {
                let (text, tip) = if self.live.bypass {
                    ("Bypass", "The performance controls are bypassed. Click to show them.")
                } else {
                    ("Live", "Live changes are not part of the project yet. Click to save or reset them.")
                };
                if lamp(ui, text, true, WARN, tip).clicked() {
                    self.view.bottom = Bottom::Perform;
                }
            }
        });
        self.scene_row(ui);
        ui.add_space(3.0);
    }

    fn audio_status(&mut self, ui: &mut Ui) {
        let (rect, r) = ui.allocate_exact_size(vec2(110.0, 12.0), Sense::click());
        meter(ui, rect, self.audio.level(pf_engine::ChannelId::Master), false);
        let clipped = self.audio.telemetry().is_some_and(|t| t.clipped.load(Relaxed));
        if clipped {
            ui.painter().rect_stroke(rect.expand(1.5), 2.0, Stroke::new(1.5, BAD), StrokeKind::Outside);
        }
        let tip = if clipped { "The output clipped. Click to clear." } else { "Master level" };
        if r.on_hover_text(tip).clicked()
            && let Some(t) = self.audio.telemetry()
        {
            t.clipped.store(false, Relaxed);
        }
        let (text, color, detail) = match (self.audio.output(), &self.audio.error) {
            (Some(o), None) => {
                let s = o.stats.report();
                (
                    format!("{:.0} %", s.p99 * 100.0),
                    if s.p99 > 0.7 { WARN } else { GOOD },
                    format!(
                        "{} via {}\n{} Hz, {} frames per buffer\n99 % of callbacks use at most {:.1} % of their time\nMissed deadlines: {}\nUnder-runs reported: {}",
                        o.device,
                        o.host,
                        o.rate,
                        s.max_frames,
                        s.p99 * 100.0,
                        s.missed_deadlines,
                        s.xruns
                    ),
                )
            }
            (_, Some(e)) => ("Audio problem".into(), BAD, e.clone()),
            (None, None) => ("No audio".into(), BAD, "Audio is not running.".into()),
        };
        let b = Button::new(RichText::new(text).color(color)).frame(false);
        if ui.add(b).on_hover_text(format!("{detail}\n\nClick for audio settings.")).clicked() {
            self.audio.rescan();
            self.dialog = Some(Dialog::Settings);
        }
        let name = &self.project().name;
        let star = if self.doc.dirty() { " *" } else { "" };
        ui.label(RichText::new(format!("{name}{star}")).color(DIM));
    }

    /// Scene launcher: one button per scene, with queued launches blinking.
    fn scene_row(&mut self, ui: &mut Ui) {
        let (playing, live, pending) = self.audio.telemetry().map_or((false, 0, 0), |t| {
            (t.playing.load(Relaxed), t.scene.load(Relaxed) as usize, t.pending.load(Relaxed) as usize)
        });
        ui.with_layout(Layout::right_to_left(Align::Center).with_main_wrap(false), |ui| {
            ui.set_max_height(24.0);
            if ui.selectable_label(self.view.browser, "Browser").clicked() {
                self.view.browser ^= true;
            }
            self.audio_status(ui);
            ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                ScrollArea::horizontal().id_salt("scenes").show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(RichText::new("Scenes").color(DIM));
                        let scenes: Vec<(SceneId, String)> =
                            self.project().scenes.iter().map(|s| (s.id, s.name.clone())).collect();
                        let many = scenes.len() > 1;
                        for (i, (id, name)) in scenes.into_iter().enumerate() {
                            if self.view.rename.as_ref().is_some_and(|r| r.0 == id.0) {
                                self.rename_field(ui, id.0, |p, n| {
                                    if let Some(s) = p.scene_mut(id) {
                                        s.name = n;
                                    }
                                });
                                continue;
                            }
                            let blink = pending == i + 1 && ui.input(|x| x.time) % 0.5 < 0.25;
                            let mut text = RichText::new(&name);
                            if (playing && live == i && !self.audio.song_mode()) || blink {
                                text = text.color(GOOD);
                            }
                            let r = ui.selectable_label(self.view.scene == id, text);
                            if r.clicked() {
                                self.select_scene(id);
                            }
                            if r.double_clicked() {
                                self.view.rename = Some((id.0, name.clone()));
                            }
                            r.on_hover_text("Click to launch, double-click to rename").context_menu(|ui| {
                                if ui.button("Rename").clicked() {
                                    self.view.rename = Some((id.0, name.clone()));
                                    ui.close();
                                }
                                if ui.button("Duplicate (sharing patterns)").clicked() {
                                    self.add_scene(Some(id));
                                    ui.close();
                                }
                                let used = self.project().song.iter().any(|s| s.scene == id);
                                let b = ui.add_enabled(many && !used, Button::new("Delete"));
                                if b.on_disabled_hover_text("Still used in the song, or the only scene").clicked() {
                                    self.doc.edit("Delete scene", |p| p.scenes.retain(|s| s.id != id));
                                    ui.close();
                                }
                            });
                        }
                        if ui.button("+").on_hover_text("New scene from the current one").clicked() {
                            self.add_scene(Some(self.view.scene));
                        }
                        ui.separator();
                        ui.label(RichText::new("Switch").color(DIM));
                        let names = [
                            (Quant::Now, "now"),
                            (Quant::Beat, "next beat"),
                            (Quant::Bar, "next bar"),
                            (Quant::PatternEnd, "pattern end"),
                        ];
                        let text = names.iter().find(|n| n.0 == self.view.quant).map_or("", |n| n.1);
                        combo(ui, "When scenes switch", 96.0, text, |ui| {
                            for (q, n) in names {
                                ui.selectable_value(&mut self.view.quant, q, n);
                            }
                        });
                    });
                });
            });
        });
    }

    pub fn add_scene(&mut self, from: Option<SceneId>) {
        let id = self.doc.edit("New scene", |p| {
            if p.scenes.len() >= MAX_SCENES {
                return None;
            }
            let id = SceneId(p.fresh());
            let slots = from.and_then(|f| p.scene(f)).map(|s| s.slots.clone()).unwrap_or_default();
            let name = format!("Scene {}", p.scenes.len() + 1);
            p.scenes.push(pf_model::Scene { id, name, slots });
            Some(id)
        });
        if let Some(id) = id {
            // The engine must know the scene before it can be launched.
            self.sync();
            self.select_scene(id);
        }
    }

    /// Inline text field for renaming the object with this id.
    pub fn rename_field(&mut self, ui: &mut Ui, id: u64, set: impl FnOnce(&mut Project, String)) {
        let Some((_, text)) = &mut self.view.rename else { return };
        let r = ui.add(TextEdit::singleline(text).desired_width(110.0).char_limit(60).id_salt(("rename", id)));
        if !r.has_focus() && !r.lost_focus() {
            r.request_focus();
        }
        if r.lost_focus() {
            let (_, text) = self.view.rename.take().unwrap_or_default();
            let cancelled = ui.input(|i| i.key_pressed(Key::Escape));
            if !cancelled && !text.trim().is_empty() {
                self.doc.edit("Rename", |p| set(p, text.trim().to_string()));
            }
        }
    }
}
