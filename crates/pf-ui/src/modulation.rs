//! The modulation matrix of a melodic instrument.
use crate::app::*;
use crate::theme::*;
use crate::widgets::*;
use egui::*;
use pf_model::modulation::*;
use pf_model::*;

/// One route as stored in the instrument.
struct Route {
    source: usize,
    target: usize,
    amount: f32,
}

/// Parameter number of a field of a route.
fn field(i: &Instrument, slot: usize, what: usize) -> usize {
    i.kind.mod_base().unwrap_or(0) + ROUTES + slot * STRIDE + what
}
fn routes(i: &Instrument) -> impl Iterator<Item = Route> {
    let n = if i.kind.mod_base().is_some() { SLOTS } else { 0 };
    let v = |s, what| i.params[field(i, s, what)];
    (0..n).map(move |s| Route { source: v(s, SOURCE) as usize, target: v(s, TARGET) as usize, amount: v(s, AMOUNT) })
}

/// Whether a working route moves parameter `p`.
pub fn is_routed(i: &Instrument, p: usize) -> bool {
    i.kind.can_modulate(p) && routes(i).any(|r| r.source != source::OFF && r.amount != 0.0 && r.target == p)
}
/// Whether parameter `p` says what a route connects.
pub fn is_wiring(kind: InstrumentKind, p: usize) -> bool {
    let at = p.checked_sub(kind.mod_base().map_or(usize::MAX, |b| b + ROUTES));
    at.is_some_and(|k| k < SLOTS * STRIDE && k % STRIDE != AMOUNT)
}

/// Sources that swing around zero and are best left doing so.
fn swings(source: usize) -> bool {
    matches!(source, source::LFO | source::KEY | source::RANDOM | source::SYNTH_LFO)
}
/// Whether a source has one value for the whole track rather than one per note.
fn shared(source: usize, i: &Instrument) -> bool {
    let track_lfo = i.kind.mod_base().is_some_and(|b| i.params[b + LFO_SCOPE] < 0.5);
    source >= source::MACRO1 || (source == source::LFO && track_lfo)
}

impl App {
    pub fn modulation_panel(&mut self, ui: &mut Ui, track: &Track, color: Color32) {
        let i = &track.instrument;
        let Some(at) = i.kind.mod_base() else { return };
        let used = routes(i).filter(|r| r.source != source::OFF).count();
        let title = match used {
            0 => "Modulation".to_string(),
            1 => "Modulation (1 route)".to_string(),
            n => format!("Modulation ({n} routes)"),
        };
        let macros = [MACRO1, MACRO1 + 1, MACRO1 + 2, MACRO1 + 3].map(|k| at + k);
        let lfo = [LFO_WAVE, LFO_SCOPE, LFO_RATE, LFO_SYNC, LFO_DIV].map(|k| at + k);
        let env = [ENV_ATTACK, ENV_DECAY, ENV_SUSTAIN, ENV_RELEASE].map(|k| at + k);
        CollapsingHeader::new(RichText::new(title).strong()).id_salt("modulation").default_open(true).show(ui, |ui| {
            self.param_groups(ui, &[("Macros", &macros), ("Mod LFO", &lfo), ("Mod envelope", &env)], color);
            ui.add_space(4.0);
            Flow::show(ui, |ui, flow| {
                for s in 0..SLOTS {
                    flow.item(ui, |ui| self.route(ui, track, s, color));
                }
            });
        });
    }

    fn route(&mut self, ui: &mut Ui, track: &Track, slot: usize, color: Color32) {
        let i = &track.instrument;
        let v = |what| i.params[field(i, slot, what)];
        let (src, target) = (v(SOURCE) as usize, v(TARGET) as usize);
        let index = self.track_index().unwrap_or(0);
        let specs = i.kind.specs();
        let fill = Color32::from_rgb(33, 36, 43);
        let edge = if src == source::OFF { LINE } else { color.gamma_multiply(0.6) };
        let frame = Frame::new().fill(fill).stroke(Stroke::new(1.0, edge)).corner_radius(5.0);
        frame.inner_margin(Margin::symmetric(8, 5)).show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 3.0;
                    let text = match src {
                        source::OFF => format!("Route {}", slot + 1),
                        s if shared(s, i) => format!("Route {}, whole track", slot + 1),
                        _ => format!("Route {}, each note", slot + 1),
                    };
                    ui.label(RichText::new(text).size(11.0).color(DIM));
                    let mut now = src;
                    combo(
                        ui,
                        &format!("Route {} source", slot + 1),
                        150.0,
                        SOURCES[src.min(SOURCES.len() - 1)],
                        |ui| {
                            for s in i.kind.mod_sources() {
                                ui.selectable_value(&mut now, s, SOURCES[s]);
                            }
                        },
                    );
                    let known = i.kind.can_modulate(target);
                    let name = if known { specs[target].name } else { "Choose a target" };
                    let mut to = target;
                    combo(ui, &format!("Route {} target", slot + 1), 150.0, name, |ui| {
                        for (t, spec) in specs.iter().enumerate().filter(|(t, _)| i.kind.can_modulate(*t)) {
                            ui.selectable_value(&mut to, t, spec.name);
                        }
                    });
                    if (now, to) != (src, target) {
                        let ids = [SOURCE, TARGET, RANGE].map(|w| field(i, slot, w) as u16);
                        self.doc.edit("Modulation route", |p| {
                            let i = &mut p.tracks[index].instrument;
                            i.set_param(ids[0], now as f32);
                            i.set_param(ids[1], to as f32);
                            if now != src {
                                i.set_param(ids[2], f32::from(swings(now)));
                            }
                        });
                    }
                });
                self.track_param(ui, Target::Inst(field(i, slot, AMOUNT) as u16), color);
                self.track_param(ui, Target::Inst(field(i, slot, RANGE) as u16), color);
            });
        });
    }
}
