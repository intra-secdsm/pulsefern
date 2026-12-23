//! Bottom panel for generated parts. Results are only auditioned until kept.
use crate::app::*;
use crate::theme::*;
use crate::widgets::*;
use egui::*;
use pf_gen::{Role, *};
use pf_model::*;

/// Settings of the generator panel.
pub struct GenPanel {
    pub genre: Genre,
    pub role: Option<Role>,
    pub seed: u64,
    pub density: f32,
    pub complexity: f32,
    pub variation: f32,
    pub amount: f32,
    pub keep_selected: bool,
    /// Steps protected from generation, one-based and inclusive.
    pub keep_steps: Option<(u32, u32)>,
    pub euclid: Euclid,
    /// Repeats the last action with a new seed.
    again: Option<What>,
}

#[derive(Clone, Copy, PartialEq)]
enum What {
    Track,
    Scene,
    Mutate,
}

impl Default for GenPanel {
    fn default() -> Self {
        Self {
            genre: Genre::ALL[0],
            role: None,
            seed: 42,
            density: 0.5,
            complexity: 0.5,
            variation: 0.5,
            amount: 0.4,
            keep_selected: true,
            keep_steps: None,
            euclid: Euclid { pulses: 5, steps: 8, rotation: 0 },
            again: None,
        }
    }
}

impl App {
    fn keep(&self) -> Keep {
        let g = &self.generator;
        let step = self.pattern().map_or(STEP, |p| p.step_ticks);
        Keep {
            notes: if g.keep_selected { self.view.sel.clone() } else { vec![] },
            ranges: g.keep_steps.map(|(a, b)| ((a - 1) * step, b * step)).into_iter().collect(),
        }
    }

    fn generate(&mut self, what: What) {
        let g = &self.generator;
        let (genre, seed, amount) = (g.genre, g.seed, g.amount);
        let keep = self.keep();
        // Always start from the kept project, so that trying again replaces
        // the last idea instead of piling up on it.
        let mut p = self.doc.committed().clone();
        let (t, scene, Some(pid)) = (self.view.track, self.view.scene, self.pattern_id()) else {
            self.fail("This track has no pattern in this scene.");
            return;
        };
        let role = g.role.or_else(|| p.track(t).map(guess_role)).unwrap_or(Role::Melody);
        let s = GenSettings {
            density: g.density,
            complexity: g.complexity,
            variation: g.variation,
            ..GenSettings::new(genre, role, seed)
        };
        let r = match what {
            What::Track => generate(&mut p, t, pid, &s, &keep).map(|r| vec![r]),
            What::Scene => generate_scene(&mut p, scene, genre, seed, s.density, s.complexity, s.variation),
            What::Mutate => mutate(&mut p, t, pid, amount, seed, &keep).map(|r| vec![r]),
        };
        match r {
            Ok(r) => {
                let (new, kept): (usize, usize) =
                    (r.iter().map(|r| r.added + r.changed).sum(), r.iter().map(|r| r.kept).sum());
                if r.is_empty() {
                    self.toast("Every track in this scene is locked, so nothing changed.");
                    return;
                }
                let label = match what {
                    What::Track => "Generate part",
                    What::Scene => "Generate scene",
                    What::Mutate => "Mutate",
                };
                self.doc.audition(label, p);
                self.generator.again = Some(what);
                self.toast(format!("{new} notes new or changed, {kept} kept (seed {seed})"));
            }
            Err(e) => self.fail(e.to_string()),
        }
    }

    /// Bar above the editor while an idea is being tried out.
    pub fn audition_bar(&mut self, ui: &mut Ui) {
        let Some(label) = self.doc.auditioning().map(str::to_owned) else { return };
        Frame::new().fill(mix(BG, ACCENT, 0.25)).corner_radius(5.0).inner_margin(6.0).show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(RichText::new(format!("Trying out: {label}")).strong());
                if ui.button("Keep").on_hover_text("Any edit keeps it too").clicked() {
                    self.doc.keep();
                }
                if ui.button("Discard").on_hover_text("Undo does the same").clicked() {
                    self.doc.discard();
                    self.repair_view();
                }
                if let Some(w) = self.generator.again
                    && ui.button("Try another").clicked()
                {
                    self.generator.seed += 1;
                    self.generate(w);
                }
                ui.label(RichText::new("Your version is unchanged until you keep this.").color(DIM));
            });
        });
        ui.add_space(4.0);
    }

    pub fn generator_panel(&mut self, ui: &mut Ui) {
        self.bottom_header(ui, |_, ui| {
            ui.label(
                RichText::new("Creates ordinary notes on this computer. You can edit or undo everything.").color(DIM),
            );
        });
        let Some(track) = self.track().cloned() else { return };
        let i = self.track_index().unwrap_or(0);
        ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
            Flow::show(ui, |ui, flow| {
                flow.item(ui, |ui| {
                    section(ui, "Style", |ui| {
                        Grid::new("gen-style").num_columns(2).show(ui, |ui| {
                            ui.label("Genre");
                            let mut g = self.generator.genre;
                            combo(ui, "Genre", 150.0, g.name(), |ui| {
                                for x in Genre::ALL {
                                    ui.selectable_value(&mut g, *x, x.name());
                                }
                            });
                            self.generator.genre = g;
                            ui.end_row();
                            ui.label("Part");
                            let guess = guess_role(&track);
                            let mut role = self.generator.role;
                            let text = role.map_or_else(|| format!("Auto ({})", guess.name()), |r| r.name().into());
                            combo(ui, "Part", 150.0, text, |ui| {
                                ui.selectable_value(&mut role, None, "Auto");
                                for r in Role::ALL {
                                    ui.selectable_value(&mut role, Some(r), r.name());
                                }
                            });
                            self.generator.role = role;
                            ui.end_row();
                            ui.label("Seed");
                            ui.horizontal(|ui| {
                                ui.add(DragValue::new(&mut self.generator.seed).speed(0.1))
                                    .on_hover_text("The same seed and settings always give the same notes");
                                if ui.button("New").clicked() {
                                    let t = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH);
                                    self.generator.seed = t.map_or(1, |t| t.as_nanos() as u64 % 1_000_000);
                                }
                            });
                            ui.end_row();
                        });
                    });
                });
                flow.item(ui, |ui| {
                    section(ui, "Character", |ui| {
                        ui.spacing_mut().slider_width = 130.0;
                        Grid::new("gen-char").num_columns(2).show(ui, |ui| {
                            let g = &mut self.generator;
                            for (n, v, tip) in [
                                ("Density", &mut g.density, "How many optional notes play"),
                                ("Complexity", &mut g.complexity, "Syncopation, ghost notes, richer harmony"),
                                ("Variation", &mut g.variation, "How much later bars differ from the first"),
                            ] {
                                ui.label(n);
                                ui.add(Slider::new(v, 0.0..=1.0).show_value(false)).on_hover_text(tip);
                                ui.end_row();
                            }
                        });
                    });
                });
                flow.item(ui, |ui| {
                    section(ui, "Protect", |ui| {
                        let n = self.view.sel.len();
                        ui.checkbox(&mut self.generator.keep_selected, format!("Selected notes ({n})"));
                        let steps = self.pattern().map_or(16, |p| p.steps);
                        let mut on = self.generator.keep_steps.is_some();
                        ui.horizontal(|ui| {
                            if ui.checkbox(&mut on, "Steps").changed() {
                                self.generator.keep_steps = on.then_some((1, u32::min(4, steps)));
                            }
                            if let Some((a, b)) = &mut self.generator.keep_steps {
                                *b = (*b).min(steps);
                                *a = (*a).min(*b);
                                ui.add(DragValue::new(a).range(1..=*b).speed(0.1));
                                ui.label("to");
                                ui.add(DragValue::new(b).range(*a..=steps).speed(0.1));
                            }
                        });
                        let mut lock = track.gen_lock;
                        if ui
                            .checkbox(&mut lock, "Whole track")
                            .on_hover_text("Generation leaves this track alone")
                            .changed()
                        {
                            self.doc.edit("Protect track", |p| p.tracks[i].gen_lock = lock);
                        }
                    });
                });
                flow.item(ui, |ui| {
                    section(ui, "Create", |ui| {
                        if ui.button(RichText::new("Generate this track").strong()).clicked() {
                            self.generate(What::Track);
                        }
                        if ui
                            .button("Generate all tracks in this scene")
                            .on_hover_text(
                                "Skips protected tracks. Protected notes and steps apply to single tracks only.",
                            )
                            .clicked()
                        {
                            self.generate(What::Scene);
                        }
                        ui.horizontal(|ui| {
                            if ui.button("Mutate").on_hover_text("Small changes to what is there").clicked() {
                                self.generate(What::Mutate);
                            }
                            ui.spacing_mut().slider_width = 80.0;
                            ui.add(Slider::new(&mut self.generator.amount, 0.05..=1.0).show_value(false))
                                .on_hover_text("Amount");
                        });
                    });
                });
                flow.item(ui, |ui| {
                    section(ui, "Euclidean rhythm", |ui| {
                        ui.horizontal(|ui| {
                            let e = &mut self.generator.euclid;
                            e.pulses = e.pulses.min(e.steps);
                            ui.label("Hits");
                            ui.add(DragValue::new(&mut e.pulses).range(0..=e.steps).speed(0.05));
                            ui.label("of");
                            ui.add(DragValue::new(&mut e.steps).range(1..=64).speed(0.05)).on_hover_text("Steps");
                            ui.label("shift");
                            ui.add(DragValue::new(&mut e.rotation).range(-64..=64).speed(0.05));
                        });
                        let e = self.generator.euclid;
                        let ring: String =
                            euclid(e.pulses, e.steps, e.rotation).iter().map(|h| if *h { 'x' } else { '.' }).collect();
                        ui.label(RichText::new(ring).monospace().color(ACCENT));
                        let drum = track.instrument.is_drum();
                        let lane = if drum { self.view.lane } else { self.melodic_lane() };
                        let name = if drum {
                            track.instrument.lanes.get(lane as usize).map_or(String::new(), |l| l.name.clone())
                        } else {
                            note_name(lane)
                        };
                        if ui
                            .button(format!("Fill {name}"))
                            .on_hover_text("Replaces the notes of this lane or pitch")
                            .clicked()
                            && let Some(pid) = self.pattern_id()
                        {
                            let keep = self.keep();
                            let mut p = self.doc.committed().clone();
                            match fill_euclid(&mut p, track.id, pid, lane, e, &keep) {
                                Ok(_) => {
                                    self.generator.again = None;
                                    self.doc.audition("Euclidean rhythm", p);
                                }
                                Err(e) => self.fail(e.to_string()),
                            }
                        }
                    });
                });
            });
        });
    }

    /// Pitch for lane-based tools on melodic tracks: the selected note's, or
    /// the key note in the keyboard octave.
    fn melodic_lane(&self) -> u8 {
        let sel = self.pattern().and_then(|p| self.selected(p).first().map(|n| n.pitch));
        sel.unwrap_or((self.view.octave * 12 + 12) as u8 + self.project().key.root)
    }
}

pub fn section(ui: &mut Ui, title: &str, add: impl FnOnce(&mut Ui)) {
    Frame::new().fill(Color32::from_rgb(33, 36, 43)).corner_radius(5.0).inner_margin(Margin::symmetric(10, 6)).show(
        ui,
        |ui| {
            ui.vertical(|ui| {
                ui.label(RichText::new(title).size(11.0).color(DIM));
                add(ui);
            });
        },
    );
}
