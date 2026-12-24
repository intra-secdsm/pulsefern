use crate::app::*;
use crate::theme::*;
use crate::widgets::*;
use egui::*;
use pf_engine::ChannelId;
use pf_model::*;

impl App {
    pub fn add_track(&mut self, kind: InstrumentKind) {
        let name = kind.name();
        match self.doc.edit("Add track", |p| {
            let sound = crate::browser::first_sound(p, kind);
            p.add_track(name, sound)
        }) {
            Some(id) => self.select_track(id),
            None => self.fail(format!("A project can have at most {MAX_TRACKS} tracks.")),
        }
    }

    pub fn tracks(&mut self, ui: &mut Ui) {
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            ui.label(RichText::new("Tracks").color(DIM));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.menu_button("+ Add", |ui| {
                    for k in InstrumentKind::ALL {
                        if ui.button(k.name()).clicked() {
                            self.add_track(k);
                            ui.close();
                        }
                    }
                });
            });
        });
        ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
            let ids: Vec<TrackId> = self.project().tracks.iter().map(|t| t.id).collect();
            for (i, id) in ids.iter().enumerate() {
                self.track_row(ui, i, *id);
            }
            if ids.is_empty() {
                ui.label(RichText::new("No tracks yet. Use + Add to create one.").color(DIM));
            }
        });
    }

    fn track_row(&mut self, ui: &mut Ui, i: usize, id: TrackId) {
        let Some(t) = self.project().track(id) else { return };
        let (name, color) = (t.name.clone(), rgb(t.color));
        let (mute, solo) = self.shown_mute(t);
        let (vol, preset) = (t.strip[strip::VOLUME], t.instrument.preset.clone());
        let selected = self.view.track == id;
        let fill = if selected { Color32::from_rgb(47, 52, 62) } else { PANEL };
        let edge = if selected { color } else { LINE };
        let frame = Frame::new().fill(fill).stroke(Stroke::new(1.0, edge)).corner_radius(5.0).inner_margin(6.0);
        let r = frame
            .show(ui, |ui| {
                ui.set_max_width(ui.available_width());
                ui.horizontal(|ui| {
                    let (bar, _) = ui.allocate_exact_size(vec2(4.0, 30.0), Sense::hover());
                    ui.painter().rect_filled(bar, 2.0, color);
                    if self.view.rename.as_ref().is_some_and(|r| r.0 == id.0) {
                        self.rename_field(ui, id.0, |p, n| {
                            if let Some(t) = p.track_mut(id) {
                                t.name = n;
                            }
                        });
                    } else {
                        let gap = ui.spacing().item_spacing.x;
                        ui.vertical(|ui| {
                            ui.spacing_mut().item_spacing.y = 1.0;
                            let lamps = 44.0 + 2.0 * gap;
                            ui.set_width((ui.available_width() - lamps).max(40.0));
                            ui.add(Label::new(RichText::new(&name).strong()).truncate().selectable(false));
                            ui.add(
                                Label::new(RichText::new(preset).size(10.5).color(DIM)).truncate().selectable(false),
                            );
                        });
                    }
                    if lamp(ui, "M", mute, WARN, "Mute").clicked() {
                        self.toggle_mute(id, false);
                    }
                    if lamp(ui, "S", solo, GOOD, "Solo").clicked() {
                        self.toggle_mute(id, true);
                    }
                });
                ui.horizontal(|ui| {
                    let mut v = vol;
                    let spec = &STRIP[strip::VOLUME];
                    // Fixed parts first: anything wider would push the panel open.
                    let room = ui.available_width() - 50.0 - 2.0 * ui.spacing().item_spacing.x;
                    ui.spacing_mut().slider_width = f32::max(room, 40.0);
                    let s = Slider::new(&mut v, spec.min..=spec.max).show_value(false);
                    let r = ui.add(s).on_hover_text(format!("Volume {}", spec.format(vol)));
                    r.widget_info(|| WidgetInfo::slider(true, vol as f64, format!("{name} volume")));
                    if r.changed() {
                        self.doc.drag(100 + id.0, "Volume", |p| p.tracks[i].strip[strip::VOLUME] = v);
                    }
                    let (m, _) = ui.allocate_exact_size(vec2(50.0, 8.0), Sense::hover());
                    meter(ui, m, self.audio.level(ChannelId::Track(i as u16)), false);
                });
            })
            .response;
        // Inner controls keep their clicks; the rest of the card selects.
        let bg = ui.interact(
            Rect::from_min_max(r.rect.min, pos2(r.rect.right() - 62.0, r.rect.top() + 38.0)),
            r.id.with("pick"),
            Sense::click_and_drag(),
        );
        if bg.clicked() {
            self.select_track(id);
        }
        if bg.double_clicked() {
            self.view.rename = Some((id.0, name.clone()));
        }
        bg.dnd_set_drag_payload(i);
        let whole = ui.interact(r.rect, r.id.with("drop"), Sense::hover());
        if whole.dnd_hover_payload::<usize>().is_some() {
            ui.painter().hline(r.rect.x_range(), r.rect.top() - 2.0, Stroke::new(2.0, ACCENT));
        }
        if let Some(from) = whole.dnd_release_payload::<usize>()
            && *from != i
        {
            self.doc.edit("Reorder tracks", |p| {
                let t = p.tracks.remove(*from);
                p.tracks.insert(i.min(p.tracks.len()), t);
            });
        }
        bg.context_menu(|ui| {
            self.select_track(id);
            if ui.button("Rename").clicked() {
                self.view.rename = Some((id.0, name.clone()));
                ui.close();
            }
            if ui.button("Record to sample...").clicked() {
                self.run(crate::actions::Action::Resample);
                ui.close();
            }
            if ui.button("Duplicate").clicked() {
                if let Some(n) = self.doc.edit("Duplicate track", |p| p.duplicate_track(id)) {
                    self.select_track(n);
                }
                ui.close();
            }
            let n = self.project().tracks.len();
            if ui.add_enabled(i > 0, Button::new("Move up")).clicked() {
                self.doc.edit("Reorder tracks", |p| p.tracks.swap(i, i - 1));
                ui.close();
            }
            if ui.add_enabled(i + 1 < n, Button::new("Move down")).clicked() {
                self.doc.edit("Reorder tracks", |p| p.tracks.swap(i, i + 1));
                ui.close();
            }
            ui.menu_button("Color", |ui| {
                ui.horizontal(|ui| {
                    for c in TRACK_COLORS {
                        let (rect, r) = ui.allocate_exact_size(vec2(18.0, 18.0), Sense::click());
                        ui.painter().rect_filled(rect, 3.0, rgb(c));
                        if r.clicked() {
                            self.doc.edit("Track color", |p| p.tracks[i].color = c);
                            ui.close();
                        }
                    }
                });
            });
            ui.separator();
            if ui.button(RichText::new("Delete track").color(BAD)).clicked() {
                self.doc.edit("Delete track", |p| p.remove_track(id));
                ui.close();
            }
        });
    }
}
