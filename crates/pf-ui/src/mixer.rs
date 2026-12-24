use crate::app::*;
use crate::theme::*;
use crate::widgets::*;
use egui::*;
use pf_engine::ChannelId;
use pf_model::*;
use std::sync::atomic::Ordering::Relaxed;

impl App {
    pub fn mixer(&mut self, ui: &mut Ui) {
        self.bottom_header(ui, |_, ui| {
            ui.label(
                RichText::new(
                    "Instrument > inserts > EQ > fader and pan > sends (post-fader) > returns > master > limiter",
                )
                .color(DIM),
            );
        });
        let h = (ui.available_height() - 100.0).clamp(70.0, 260.0);
        ScrollArea::both().auto_shrink(false).show(ui, |ui| {
            ui.horizontal_top(|ui| {
                for i in 0..self.project().tracks.len() {
                    let t = &self.project().tracks[i];
                    let (id, name, color, v) = (t.id, t.name.clone(), rgb(t.color), t.strip.clone());
                    let (m, s) = self.shown_mute(t);
                    self.channel(ui, ChannelId::Track(i as u16), id.0, &name, color, &v, h, |app, ui| {
                        ui.horizontal(|ui| {
                            if lamp(ui, "M", m, WARN, "Mute").clicked() {
                                app.toggle_mute(id, false);
                            }
                            if lamp(ui, "S", s, GOOD, "Solo").clicked() {
                                app.toggle_mute(id, true);
                            }
                        });
                    });
                }
                ui.separator();
                for i in 0..NUM_RETURNS {
                    let b = &self.project().returns[i];
                    let (name, v, fx) = (b.name.clone(), b.strip.clone(), b.effects.clone());
                    self.channel(ui, ChannelId::Return(i as u8), 1 << 40 | i as u64, &name, DIM, &v, h, |_, _| {});
                    self.effects(ui, ChannelId::Return(i as u8), &fx, DIM);
                }
                ui.separator();
                let (v, fx) = (self.project().master.strip.clone(), self.project().master.effects.clone());
                let gr = self.audio.telemetry().map_or(0.0, |t| t.reduction.get());
                self.channel(ui, ChannelId::Master, 1 << 41, "Master", ACCENT, &v, h, |app, ui| {
                    ui.label(RichText::new(format!("Limiting {gr:.1} dB")).size(10.5).color(if gr > 3.0 {
                        WARN
                    } else {
                        DIM
                    }));
                    if app.audio.telemetry().is_some_and(|t| t.clipped.load(Relaxed)) {
                        let b = ui.button(RichText::new("CLIP").color(BAD)).on_hover_text("Click to clear");
                        if b.clicked()
                            && let Some(t) = app.audio.telemetry()
                        {
                            t.clipped.store(false, Relaxed);
                        }
                    }
                });
                self.effects(ui, ChannelId::Master, &fx, ACCENT);
            });
        });
    }

    #[allow(clippy::too_many_arguments)]
    fn channel(
        &mut self,
        ui: &mut Ui,
        c: ChannelId,
        key: u64,
        name: &str,
        color: Color32,
        v: &[f32],
        h: f32,
        extra: impl FnOnce(&mut Self, &mut Ui),
    ) {
        let track = matches!(c, ChannelId::Track(_));
        let selected = track && self.view.track.0 == key;
        Frame::new()
            .fill(if selected { Color32::from_rgb(47, 52, 62) } else { Color32::from_rgb(33, 36, 43) })
            .corner_radius(5.0)
            .inner_margin(6.0)
            .show(ui, |ui| {
                ui.vertical(|ui| {
                    ui.set_width(if track { 184.0 } else { 122.0 });
                    let l = Label::new(RichText::new(name).strong().color(color))
                        .truncate()
                        .sense(Sense::click())
                        .selectable(false);
                    if ui.add(l).clicked() && track {
                        self.select_track(TrackId(key));
                    }
                    ui.horizontal(|ui| {
                        let mut out = vec![];
                        ui.vertical(|ui| {
                            let r = fader(ui, &STRIP[strip::VOLUME], v[strip::VOLUME], self.audio.level(c), h);
                            out.push((strip::VOLUME, r.changed));
                            ui.label(
                                RichText::new(STRIP[strip::VOLUME].format(v[strip::VOLUME])).size(10.5).color(DIM),
                            );
                            extra(self, ui);
                        });
                        let place = self.place(c);
                        let mut one = |ui: &mut Ui, i: usize| {
                            let target = Target::Strip(i as u8);
                            let moved = self.moved(place, target, &STRIP[i], v[i]);
                            let r = knob(ui, &STRIP[i], v[i], color, KnobMark { moved, ..Default::default() });
                            out.push((i, r.changed));
                            r.response.context_menu(|ui| self.macro_menu(ui, place, target));
                        };
                        ui.vertical(|ui| {
                            one(ui, strip::PAN);
                            if track {
                                one(ui, strip::SEND_A);
                                one(ui, strip::SEND_B);
                            }
                        });
                        ui.vertical(|ui| {
                            for i in [strip::EQ_HIGH, strip::EQ_MID, strip::EQ_LOW] {
                                one(ui, i);
                            }
                        });
                        for (i, x) in out {
                            if let Some(x) = x {
                                self.doc.drag(hash64(&[key, i as u64]) | 1 << 62, STRIP[i].name, |p| {
                                    let s = match c {
                                        ChannelId::Track(n) => &mut p.tracks[n as usize].strip,
                                        ChannelId::Return(n) => &mut p.returns[n as usize].strip,
                                        ChannelId::Master => &mut p.master.strip,
                                    };
                                    s[i] = x;
                                });
                            }
                        }
                    });
                });
            });
    }
}
