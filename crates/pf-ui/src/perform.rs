//! Playing the mix live: macros, XY pad, filter, beat repeat and quick mutes.
//! Nothing here changes the project until the user saves it.
use crate::app::*;
use crate::controls::Dest;
use crate::theme::*;
use crate::widgets::*;
use egui::Key;
use egui::*;
use pf_model::*;

const fn spec(name: &'static str, min: f32, max: f32, default: f32) -> ParamSpec {
    ParamSpec { key: name, name, unit: Unit::Percent, min, max, default, curve: Curve::Linear, labels: &[] }
}
static MACRO: [ParamSpec; MACROS] = [
    spec("Macro 1", 0.0, 1.0, 0.0),
    spec("Macro 2", 0.0, 1.0, 0.0),
    spec("Macro 3", 0.0, 1.0, 0.0),
    spec("Macro 4", 0.0, 1.0, 0.0),
    spec("Macro 5", 0.0, 1.0, 0.0),
    spec("Macro 6", 0.0, 1.0, 0.0),
    spec("Macro 7", 0.0, 1.0, 0.0),
    spec("Macro 8", 0.0, 1.0, 0.0),
];
static FILTER: ParamSpec = spec("Filter", -1.0, 1.0, 0.0);
static RESONANCE: ParamSpec = spec("Resonance", 0.0, 1.0, 0.2);
static GATE: ParamSpec = spec("Gate", 0.05, 1.0, 1.0);
static FADE: ParamSpec = spec("Fade", 0.0, 1.0, 0.0);

fn group(ui: &mut Ui, title: &str, add: impl FnOnce(&mut Ui)) {
    let frame = Frame::new().fill(Color32::from_rgb(33, 36, 43)).corner_radius(5.0).inner_margin(8.0);
    frame.show(ui, |ui| {
        ui.vertical(|ui| {
            ui.label(RichText::new(title).size(11.0).color(DIM));
            add(ui);
        });
    });
}

fn axis_name(p: &Project, a: Axis) -> String {
    match a {
        Axis::Macro(i) => p.performance.macros.get(i as usize).map_or(String::new(), |m| m.name.clone()),
        Axis::Filter => "Filter".into(),
        Axis::Resonance => "Resonance".into(),
    }
}

impl App {
    /// Mute and solo of a track as it plays now.
    pub fn shown_mute(&self, t: &Track) -> (bool, bool) {
        if self.live.bypass { (t.mute, t.solo) } else { self.live.mute(t) }
    }
    /// Mute or solo in the project, starting from what is heard.
    pub fn toggle_mute(&mut self, id: TrackId, solo: bool) {
        let Some((mut m, mut s)) = self.project().track(id).map(|t| self.shown_mute(t)) else { return };
        if solo {
            s ^= true
        } else {
            m ^= true
        }
        self.live.release(id);
        self.doc.edit(if solo { "Solo" } else { "Mute" }, |p| {
            if let Some(t) = p.track_mut(id) {
                (t.mute, t.solo) = (m, s);
            }
        });
    }

    fn set_position(&mut self, f: impl FnOnce(&mut Position)) {
        let mut at = self.live.position(self.doc.project());
        f(&mut at);
        self.live.set_position(self.doc.project(), at);
    }
    pub fn save_performance(&mut self) {
        let live = self.live.clone();
        self.doc.edit("Save performance", |p| live.save(p));
        self.live.reset();
        self.toast("The performance controls are now part of the project.");
    }

    pub fn perform(&mut self, ui: &mut Ui) {
        self.bottom_header(ui, |app, ui| app.perform_header(ui));
        ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
            Flow::show(ui, |ui, flow| {
                flow.item(ui, |ui| group(ui, "Macros", |ui| self.macros(ui)));
                flow.item(ui, |ui| group(ui, "XY pad", |ui| self.xy_pad(ui)));
                flow.item(ui, |ui| {
                    group(ui, "Filter and beat repeat over the whole mix", |ui| self.mix_controls(ui));
                });
                flow.item(ui, |ui| self.destinations(ui));
                flow.item(ui, |ui| group(ui, "Mute and solo", |ui| self.live_mutes(ui)));
                flow.item(ui, |ui| group(ui, "Output", |ui| self.scope(ui)));
            });
        });
    }

    fn perform_header(&mut self, ui: &mut Ui) {
        let tip = "Hear the project as it is saved, without any of these controls";
        if lamp(ui, "Bypass", self.live.bypass, WARN, tip).clicked() {
            self.live.bypass ^= true;
        }
        let changed = self.live.changed();
        let b = Button::new("Save to project");
        if ui.add_enabled(changed, b).on_hover_text("Keep the controls and mutes as they stand now").clicked() {
            self.save_performance();
        }
        let b = Button::new("Reset");
        if ui.add_enabled(changed, b).on_hover_text("Go back to what the project has").clicked() {
            self.live.reset();
            self.view.latch = false;
        }
        let (text, color) = if self.live.bypass {
            ("Bypassed", WARN)
        } else if changed {
            ("Changed live, not part of the project yet", ACCENT)
        } else {
            ("Moves are heard at once and stay out of the project until you save them", DIM)
        };
        ui.add(Label::new(RichText::new(text).color(color)).truncate());
    }

    fn macros(&mut self, ui: &mut Ui) {
        let at = self.live.position(self.project());
        for row in 0..2 {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 2.0;
                for i in (0..MACROS / 2).map(|i| i + row * MACROS / 2) {
                    let m = &self.project().performance.macros[i];
                    let (name, used) = (m.name.clone(), !m.routes.is_empty());
                    ui.vertical(|ui| {
                        ui.set_width(74.0);
                        ui.spacing_mut().item_spacing.y = 1.0;
                        ui.horizontal(|ui| {
                            ui.add_space(8.0);
                            let color = if used { ACCENT } else { DIM };
                            let r = knob(
                                ui,
                                &MACRO[i],
                                at.macros[i],
                                color,
                                KnobMark { named: true, ..Default::default() },
                            );
                            if let Some(v) = r.changed {
                                self.set_position(|p| p.macros[i] = v);
                            }
                            r.response.context_menu(|ui| self.learn_menu(ui, Dest::Macro(i as u8)));
                        });
                        let mut text = RichText::new(&name).size(11.0);
                        if !used {
                            text = text.color(DIM);
                        }
                        let b = Button::selectable(self.view.macro_at == i, text).truncate();
                        let tip = format!("Edit what \"{name}\" moves");
                        if ui.add_sized([74.0, 18.0], b).on_hover_text(tip).clicked() {
                            self.view.macro_at = i;
                        }
                    });
                }
            });
        }
    }

    /// Name and destinations of the chosen macro.
    fn destinations(&mut self, ui: &mut Ui) {
        let i = self.view.macro_at.min(MACROS - 1);
        let m = self.project().performance.macros[i].clone();
        group(ui, &format!("Macro {} moves", i + 1), |ui| {
            ui.set_width(300.0);
            ui.horizontal(|ui| {
                let mut name = m.name.clone();
                let r = ui.add(TextEdit::singleline(&mut name).desired_width(150.0).char_limit(24));
                r.widget_info(|| WidgetInfo::text_edit(true, &m.name, &m.name, "Macro name"));
                if r.changed() {
                    self.doc.drag(300 + i as u64, "Macro name", |p| p.performance.macros[i].name = name);
                }
                if m.routes.len() < MAX_ROUTES {
                    ui.menu_button("+ Destination", |ui| self.destination_menu(ui, i));
                }
            });
            if m.routes.is_empty() {
                let text = "Nothing yet. Add a destination here, or right-click any knob and choose Macro.";
                ui.add(Label::new(RichText::new(text).color(DIM)).wrap());
                return;
            }
            ScrollArea::vertical().id_salt("routes").max_height(132.0).show(ui, |ui| {
                for (k, r) in m.routes.iter().enumerate() {
                    ui.horizontal(|ui| {
                        let mut pct = r.amount * 100.0;
                        let p = self.project();
                        let what = format!("{}: {}", p.place_name(r.place), p.target_name_at(r.place, r.target));
                        let missing = p.spec_at(r.place, r.target).is_none();
                        let d = DragValue::new(&mut pct).range(-100.0..=100.0).speed(0.5).suffix(" %").max_decimals(0);
                        let d = ui.add_sized([58.0, 18.0], d);
                        d.widget_info(|| WidgetInfo::slider(true, pct as f64, format!("Amount for {what}")));
                        let tip =
                            "How far the knob moves at full macro, as a share of its travel. Negative turns it down.";
                        if d.on_hover_text(tip).changed() {
                            self.doc.drag(320 + (i * MAX_ROUTES + k) as u64, "Macro amount", |p| {
                                p.performance.macros[i].routes[k].amount = pct / 100.0;
                            });
                        }
                        if ui.small_button("x").on_hover_text(format!("Remove {what}")).clicked() {
                            self.doc.edit("Remove destination", |p| p.performance.macros[i].routes.remove(k));
                        }
                        let text = RichText::new(what).color(if missing { WARN } else { TEXT });
                        ui.add(Label::new(text).truncate());
                    });
                }
            });
        });
    }

    fn destination_menu(&mut self, ui: &mut Ui, i: usize) {
        let p = self.project();
        let tracks = p.tracks.iter().map(|t| Place::Track(t.id));
        let places = tracks.chain((0..NUM_RETURNS as u8).map(Place::Return)).chain([Place::Master]);
        let places: Vec<(Place, String)> = places.map(|c| (c, p.place_name(c).to_string())).collect();
        ScrollArea::vertical().max_height(420.0).show(ui, |ui| {
            for (n, (c, name)) in places.into_iter().enumerate() {
                ui.push_id(n, |ui| {
                    ui.menu_button(name, |ui| {
                        ScrollArea::vertical().max_height(420.0).show(ui, |ui| {
                            for (t, name) in self.macro_targets(c) {
                                if ui.button(name).clicked() {
                                    self.add_route(i, c, t);
                                    ui.close();
                                }
                            }
                        });
                    });
                });
            }
        });
    }
    fn macro_targets(&self, c: Place) -> Vec<(Target, String)> {
        let p = self.project();
        let kind = if let Place::Track(id) = c { p.track(id).map(|t| t.instrument.kind) } else { None };
        // What a modulation route connects is wiring, not something to play.
        let wiring = |t: &Target| matches!((kind, t), (Some(k), Target::Inst(i)) if k != InstrumentKind::Drum && crate::modulation::is_wiring(k, *i as usize));
        p.targets_at(c).into_iter().filter(|t| !wiring(t)).map(|t| (t, p.target_name_at(c, t))).collect()
    }

    /// Let macro `i` move a control by half its travel to begin with.
    pub fn add_route(&mut self, i: usize, place: Place, target: Target) {
        let ok = self.doc.edit("Add destination", |p| p.performance.set_route(i, Route { place, target, amount: 0.5 }));
        self.view.macro_at = i;
        if ok {
            let p = self.project();
            let text = format!("{} now moves {}", p.performance.macros[i].name, p.target_name_at(place, target));
            self.toast(text);
        } else {
            self.fail(format!("A macro can have at most {MAX_ROUTES} destinations."));
        }
    }

    /// Part of a knob's context menu: macros that move it, or could.
    pub fn macro_menu(&mut self, ui: &mut Ui, place: Place, target: Target) {
        ui.menu_button("Macro", |ui| {
            for i in 0..MACROS {
                let m = &self.project().performance.macros[i];
                let on = m.routes.iter().any(|r| r.place == place && r.target == target);
                if ui.selectable_label(on, m.name.clone()).clicked() {
                    if on {
                        self.doc.edit("Remove destination", |p| {
                            p.performance.macros[i].routes.retain(|r| r.place != place || r.target != target);
                        });
                    } else {
                        self.add_route(i, place, target);
                    }
                    ui.close();
                }
            }
        });
        self.learn_knob(ui, place, target);
    }
    /// Where macros currently put a knob whose own value is `base`.
    pub fn moved(&self, place: Place, target: Target, spec: &ParamSpec, base: f32) -> Option<f32> {
        let p = self.project();
        let at = if self.live.bypass { Position::default() } else { self.live.position(p) };
        p.performance.offset(&at, place, target).map(|d| spec.from_norm(spec.to_norm(base) + d))
    }

    fn xy_pad(&mut self, ui: &mut Ui) {
        let (x, y) = (self.project().performance.x, self.project().performance.y);
        ui.horizontal(|ui| {
            for (vertical, now, name) in [(false, x, "Pad sideways"), (true, y, "Pad up and down")] {
                combo(ui, name, 84.0, axis_name(self.project(), now), |ui| {
                    for a in Axis::all() {
                        let text = axis_name(self.project(), a);
                        if ui.selectable_label(a == now, text).clicked() && a != now {
                            self.doc.edit("XY pad", |p| {
                                let f = &mut p.performance;
                                // Both directions on one control would fight.
                                if vertical {
                                    if f.x == a {
                                        f.x = f.y;
                                    }
                                    f.y = a;
                                } else {
                                    if f.y == a {
                                        f.y = f.x;
                                    }
                                    f.x = a;
                                }
                            });
                        }
                    }
                });
            }
        });
        let (rect, r) = ui.allocate_exact_size(vec2(196.0, 132.0), Sense::click_and_drag());
        let field = rect.shrink(8.0);
        if (r.dragged() || r.is_pointer_button_down_on())
            && let Some(m) = r.interact_pointer_pos()
        {
            let (a, b) = ((m.x - field.left()) / field.width(), (field.bottom() - m.y) / field.height());
            self.set_position(|p| {
                p.set_axis(x, a);
                p.set_axis(y, b);
            });
        }
        if r.double_clicked() {
            let rest = self.project().performance.position;
            self.set_position(|p| {
                p.set_axis(x, rest.axis(x));
                p.set_axis(y, rest.axis(y));
            });
        }
        own_keys(ui, &r);
        if r.has_focus() {
            let step = |a, b| ui.input(|i| i.key_pressed(a) as i32 - i.key_pressed(b) as i32) as f32 * 0.05;
            let (dx, dy) = (step(Key::ArrowRight, Key::ArrowLeft), step(Key::ArrowUp, Key::ArrowDown));
            if dx != 0.0 || dy != 0.0 {
                self.set_position(|p| {
                    p.set_axis(x, p.axis(x) + dx);
                    p.set_axis(y, p.axis(y) + dy);
                });
            }
        }
        let at = self.live.position(self.project());
        let (a, b) = (at.axis(x), at.axis(y));
        let dot = pos2(field.left() + a * field.width(), field.bottom() - b * field.height());
        let p = ui.painter().with_clip_rect(rect);
        p.rect(rect, 4.0, WELL, Stroke::new(1.0, if r.has_focus() { ACCENT } else { LINE }), StrokeKind::Inside);
        let faint = Stroke::new(1.0, LINE.gamma_multiply(0.7));
        p.hline(field.x_range(), field.center().y, faint);
        p.vline(field.center().x, field.y_range(), faint);
        p.hline(rect.x_range(), dot.y, Stroke::new(1.0, ACCENT.gamma_multiply(0.4)));
        p.vline(dot.x, rect.y_range(), Stroke::new(1.0, ACCENT.gamma_multiply(0.4)));
        p.circle(dot, 7.0, ACCENT, Stroke::new(1.5, TEXT));
        r.widget_info(|| {
            let mut i = WidgetInfo::labeled(Role::Group, true, "Play the XY pad");
            i.current_text_value = Some(format!("{:.0} %, {:.0} %", a * 100.0, b * 100.0));
            i
        });
        r.on_hover_text("Drag to play. Double-click returns to where the project has it.").context_menu(|ui| {
            ui.menu_button("Sideways", |ui| self.learn_menu(ui, Dest::PadX));
            ui.menu_button("Up and down", |ui| self.learn_menu(ui, Dest::PadY));
        });
    }

    fn mix_controls(&mut self, ui: &mut Ui) {
        let at = self.live.position(self.project());
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 2.0;
            type Set = fn(&mut Position, f32);
            let knobs: [(&ParamSpec, f32, Dest, Set); 4] = [
                // The middle catches, so that the filter is easy to switch off.
                (&FILTER, at.filter, Dest::Filter, |p, v| p.filter = if v.abs() < 0.03 { 0.0 } else { v }),
                (&RESONANCE, at.resonance, Dest::Resonance, |p, v| p.resonance = v),
                (&GATE, at.gate, Dest::Gate, |p, v| p.gate = v),
                (&FADE, at.fade, Dest::Fade, |p, v| p.fade = v),
            ];
            for (i, (spec, now, dest, set)) in knobs.into_iter().enumerate() {
                if i == 2 {
                    ui.add_space(12.0);
                }
                let r = knob(ui, spec, now, ACCENT, KnobMark::default());
                if let Some(v) = r.changed {
                    self.set_position(|p| set(p, v));
                }
                r.response.context_menu(|ui| self.learn_menu(ui, dest));
            }
        });
        ui.horizontal(|ui| {
            ui.label(RichText::new("Hold to repeat").color(DIM));
            let tip = "Repeat until switched off, instead of only while a button is held";
            if lamp(ui, "Latch", self.view.latch, ACCENT, tip).clicked() {
                self.view.latch ^= true;
            }
        });
        let active = self.live.repeating || self.view.latch;
        for row in 0..2 {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 3.0;
                let n = DIVISIONS.len() / 2;
                for i in (0..n).map(|i| i + row * n) {
                    let on = active && at.division as usize == i;
                    let tip = format!("Repeat the last {}", DIVISIONS[i].0);
                    let (rect, r) = ui.allocate_exact_size(vec2(44.0, 26.0), Sense::click_and_drag());
                    if r.is_pointer_button_down_on() {
                        self.set_position(|p| p.division = i as u8);
                        self.live.repeating = true;
                    }
                    let edge = if r.has_focus() || at.division as usize == i { ACCENT } else { LINE };
                    let fill = if on { ACCENT } else { RAISED };
                    ui.painter().rect(rect, 4.0, fill, Stroke::new(1.0, edge), StrokeKind::Inside);
                    let ink = if on { WELL } else { TEXT };
                    let font = FontId::proportional(12.0);
                    ui.painter().text(rect.center(), Align2::CENTER_CENTER, DIVISIONS[i].0, font, ink);
                    r.widget_info(|| WidgetInfo::selected(Role::Button, true, on, &tip));
                    r.on_hover_text(tip).context_menu(|ui| self.learn_menu(ui, Dest::Repeat(i as u8)));
                }
            });
        }
    }

    fn live_mutes(&mut self, ui: &mut Ui) {
        ui.set_max_width(300.0);
        let tracks: Vec<Track> = self.project().tracks.clone();
        if tracks.is_empty() {
            ui.label(RichText::new("No tracks yet.").color(DIM));
        }
        Grid::new("live mutes").num_columns(4).spacing([10.0, 4.0]).show(ui, |ui| {
            for (i, t) in tracks.iter().enumerate() {
                let (m, s) = self.live.mute(t);
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 3.0;
                    let text = RichText::new(&t.name).size(11.5).color(if m { DIM } else { rgb(t.color) });
                    let b = Button::new(text).truncate().selected(!m);
                    let tip = format!("{} {} live", if m { "Unmute" } else { "Mute" }, t.name);
                    let r = ui.add_sized([84.0, 24.0], b);
                    r.widget_info(|| WidgetInfo::selected(Role::Button, true, !m, &tip));
                    let r = r.on_hover_text(tip);
                    if r.clicked() {
                        self.live.set_mute(t, (!m, s));
                    }
                    r.context_menu(|ui| self.learn_menu(ui, Dest::Mute(i as u8)));
                    let r = lamp(ui, "S", s, GOOD, &format!("Solo {} live", t.name));
                    if r.clicked() {
                        self.live.set_mute(t, (m, !s));
                    }
                    r.context_menu(|ui| self.learn_menu(ui, Dest::Solo(i as u8)));
                });
                if i % 2 == 1 {
                    ui.end_row();
                }
            }
        });
    }
}

/// Arrow keys move the pad instead of the keyboard focus.
fn own_keys(ui: &Ui, r: &Response) {
    if r.clicked() || r.drag_started() {
        r.request_focus();
    }
    if r.has_focus() {
        let f = EventFilter { horizontal_arrows: true, vertical_arrows: true, ..Default::default() };
        ui.memory_mut(|m| m.set_focus_lock_filter(r.id, f));
    }
}
