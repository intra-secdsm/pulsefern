//! The central area: view switcher, pattern toolbar and note inspector.
use crate::actions::Action;
use crate::app::*;
use crate::theme::*;
use crate::widgets::*;
use egui::*;
use pf_model::*;

impl App {
    pub fn editor(&mut self, ui: &mut Ui) {
        ui.horizontal_wrapped(|ui| {
            for (e, n, a) in [
                (Editor::Steps, "Steps", Action::EditorSteps),
                (Editor::Roll, "Piano roll", Action::EditorPiano),
                (Editor::Tracker, "Tracker", Action::EditorTracker),
                (Editor::Song, "Song", Action::EditorSong),
            ] {
                let tip = self.shortcut_text(ui.ctx(), a);
                if ui.selectable_label(self.view.editor == e, RichText::new(n).strong()).on_hover_text(tip).clicked() {
                    self.view.editor = e;
                }
            }
            ui.separator();
            if self.view.editor != Editor::Song {
                self.pattern_bar(ui);
            }
        });
        ui.add_space(4.0);
        self.audition_bar(ui);
        if self.view.editor == Editor::Song {
            self.song(ui);
            return;
        }
        if self.track().is_none() {
            ui.centered_and_justified(|ui| ui.label(RichText::new("Add a track to start making music.").color(DIM)));
            return;
        }
        if self.pattern().is_none() {
            ui.vertical_centered(|ui| {
                ui.add_space(60.0);
                ui.label(RichText::new("This track is silent in this scene.").color(DIM));
                if ui.button("Create a pattern here").clicked() {
                    self.new_pattern();
                }
            });
            return;
        }
        match self.view.editor {
            Editor::Steps => self.steps(ui),
            Editor::Roll => self.roll(ui),
            Editor::Tracker => self.tracker(ui),
            Editor::Song => {}
        }
    }

    pub fn new_pattern(&mut self) {
        let (t, s) = (self.view.track, self.view.scene);
        self.view.sel.clear();
        self.doc.edit("New pattern", |p| {
            let id = PatternId(p.fresh());
            let steps = p.sig.bar_ticks() / STEP;
            let Some(tr) = p.track_mut(t).filter(|t| t.patterns.len() < MAX_PATTERNS) else { return };
            let name = ('A'..='Z')
                .map(String::from)
                .find(|n| !tr.patterns.iter().any(|p| p.name == *n))
                .unwrap_or_else(|| format!("P{}", tr.patterns.len() + 1));
            tr.patterns.push(Pattern::new(id, name, steps));
            if let Some(s) = p.scene_mut(s) {
                s.slots.insert(t, id);
            }
        });
    }

    fn pattern_bar(&mut self, ui: &mut Ui) {
        let Some(track) = self.track() else { return };
        let (tid, sid) = (track.id, self.view.scene);
        let list: Vec<(PatternId, String)> = track.patterns.iter().map(|p| (p.id, p.name.clone())).collect();
        let now = self.pattern_id();
        let text = now.and_then(|n| list.iter().find(|l| l.0 == n)).map_or("silent", |l| &l.1).to_string();
        let uses = now.map_or(0, |p| self.project().pattern_uses(p));
        ui.label(RichText::new("Pattern").color(DIM));
        if let Some(id) = now.filter(|p| self.view.rename.as_ref().is_some_and(|r| r.0 == p.0)) {
            self.rename_field(ui, id.0, |p, n| {
                if let Some(x) = p.track_mut(tid).and_then(|t| t.pattern_mut(id)) {
                    x.name = n;
                }
            });
        } else {
            combo(ui, "Pattern", 90.0, text.clone(), |ui| {
                let mut pick = |ui: &mut Ui, to: Option<PatternId>, name: &str| {
                    if ui.selectable_label(now == to, name).clicked() {
                        self.view.sel.clear();
                        self.doc.edit("Choose pattern", |p| {
                            let Some(s) = p.scene_mut(sid) else { return };
                            match to {
                                Some(id) => s.slots.insert(tid, id),
                                None => s.slots.remove(&tid),
                            };
                        });
                    }
                };
                for (id, n) in &list {
                    pick(ui, Some(*id), n);
                }
                pick(ui, None, "silent");
            });
        }
        if uses > 1 {
            let tip =
                format!("Shared by {uses} scenes: editing changes all of them. Click to give this scene its own copy.");
            if ui.button(RichText::new(format!("Shared x{uses}")).color(ACCENT)).on_hover_text(tip).clicked() {
                self.run(Action::Duplicate);
            }
        }
        if ui.button("+").on_hover_text("New empty pattern").clicked() {
            self.new_pattern();
        }
        let Some(pat) = self.pattern() else { return };
        let (mut steps, grid, hidden) = (pat.steps, pat.step_ticks, pat.hidden_notes());
        ui.label(RichText::new("Steps").color(DIM));
        let r = ui.add(DragValue::new(&mut steps).range(1..=MAX_STEPS).speed(0.1));
        if r.on_hover_text("Loop length. Tracks may differ, for polymeter.").changed() {
            self.drag_pattern(3, "Pattern length", |p| p.steps = steps);
        }
        if hidden > 0 {
            ui.label(RichText::new(format!("{hidden} beyond end")).color(WARN)).on_hover_text(
                "Notes after the loop end are kept but silent. Lengthen the pattern to hear them again.",
            );
        }
        let gname = Pattern::GRIDS.iter().find(|g| g.1 == grid).map_or("custom", |g| g.0);
        combo(ui, "Grid", 58.0, gname, |ui| {
            for (n, t) in Pattern::GRIDS {
                if ui.selectable_label(t == grid, n).clicked() && t != grid {
                    // Keep the musical length where the new grid allows it.
                    self.edit_pattern("Grid", |p| {
                        p.steps = (p.len_ticks().div_ceil(t)).clamp(1, MAX_STEPS);
                        p.step_ticks = t;
                    });
                }
            }
        });
        ui.menu_button("Tools", |ui| self.pattern_tools(ui));
    }

    pub fn tool_choice(&mut self, ui: &mut Ui) {
        ui.selectable_value(&mut self.view.tool, Tool::Draw, "Draw")
            .on_hover_text("Click and drag to add notes. Hold Ctrl to select instead.");
        ui.selectable_value(&mut self.view.tool, Tool::Select, "Select").on_hover_text("Click or drag to select");
        self.lock_choice(ui);
        ui.separator();
    }
    pub fn lock_choice(&mut self, ui: &mut Ui) {
        let tip = format!(
            "Lock mode ({}): turning a knob changes only the selected notes",
            self.shortcut_text(ui.ctx(), Action::LockMode)
        );
        let t = RichText::new("Lock").color(if self.view.lock_mode { LOCK } else { TEXT });
        if ui.selectable_label(self.view.lock_mode, t).on_hover_text(tip).clicked() {
            self.view.lock_mode ^= true;
        }
    }

    fn pattern_tools(&mut self, ui: &mut Ui) {
        let drum = self.track().is_some_and(|t| t.instrument.is_drum());
        let sel = self.view.sel.clone();
        let what = if sel.is_empty() { "Whole pattern" } else { "Selected notes" };
        ui.label(RichText::new(what).color(DIM));
        if !drum {
            for (n, d) in [("Transpose up", 1), ("Transpose down", -1), ("Octave up", 12), ("Octave down", -12)] {
                if ui.button(n).clicked() {
                    self.transpose(d);
                }
            }
            ui.separator();
        }
        let grid = self.pattern().map_or(STEP, |p| p.step_ticks);
        if ui.button("Rotate earlier").clicked() {
            self.edit_pattern("Rotate", |p| p.rotate(&sel, -1));
        }
        if ui.button("Rotate later").clicked() {
            self.edit_pattern("Rotate", |p| p.rotate(&sel, 1));
        }
        if ui.button("Reverse").clicked() {
            self.edit_pattern("Reverse", |p| p.reverse(&sel));
        }
        if ui.button("Quantize to grid").clicked() {
            self.edit_pattern("Quantize", |p| p.quantize(&sel, grid));
        }
        if ui.button("Humanize").on_hover_text("Small random shifts in timing and velocity").clicked() {
            // Each press draws new values, yet the result stays reproducible.
            let seed = hash64(&[self.project().seed, self.doc.rev()]);
            self.edit_pattern("Humanize", |p| p.humanize(&sel, 14, 12, seed));
        }
        ui.menu_button("Length", |ui| {
            for n in [8, 16, 32, 64, 128] {
                if ui.button(format!("{n} steps")).clicked() {
                    self.edit_pattern("Pattern length", |p| p.steps = n);
                    ui.close();
                }
            }
        });
        if ui.button("Double length").on_hover_text("Repeat the pattern after itself").clicked() {
            self.double_pattern();
        }
        ui.separator();
        if ui.button("Rename pattern").clicked() {
            self.view.rename = self.pattern().map(|p| (p.id.0, p.name.clone()));
            ui.close();
        }
        if ui.button("Clear").clicked() {
            self.edit_pattern("Clear", |p| p.clear(&sel));
            ui.close();
        }
    }

    fn double_pattern(&mut self) {
        let (t, Some(pid)) = (self.view.track, self.pattern_id()) else { return };
        let ok = self.doc.edit("Double length", |p| {
            let Some(x) = p.track(t).and_then(|t| t.pattern(pid)) else { return false };
            if x.steps * 2 > MAX_STEPS || x.notes.len() * 2 > MAX_NOTES {
                return false;
            }
            let len = x.len_ticks();
            let copy: Vec<Note> =
                x.notes.iter().filter(|n| n.start < len).map(|n| Note { start: n.start + len, ..n.clone() }).collect();
            if let Some(x) = p.track_mut(t).and_then(|t| t.pattern_mut(pid)) {
                x.steps *= 2;
                x.notes.retain(|n| n.start < len);
            }
            copy.into_iter().for_each(|n| {
                p.add_note(t, pid, n);
            });
            true
        });
        if !ok {
            self.fail(format!("Patterns can have at most {MAX_STEPS} steps."));
        }
    }

    /// Properties of the selected notes, shared by every editor.
    pub fn inspector(&mut self, ui: &mut Ui) {
        let Some(pat) = self.pattern() else { return };
        let notes: Vec<Note> = self.selected(pat).into_iter().cloned().collect();
        let grid = pat.step_ticks;
        ui.horizontal_wrapped(|ui| {
            let Some(n) = notes.first() else {
                ui.label(RichText::new("Select notes to edit their properties.").color(DIM));
                return;
            };
            let drum = self.track().is_some_and(|t| t.instrument.is_drum());
            let what = if notes.len() > 1 {
                format!("{} notes", notes.len())
            } else if drum {
                self.track()
                    .and_then(|t| t.instrument.lanes.get(n.pitch as usize))
                    .map_or(String::new(), |l| l.name.clone())
            } else {
                note_name(n.pitch)
            };
            ui.label(RichText::new(what).strong().color(ACCENT));
            let mut field =
                |ui: &mut Ui, key: u64, name: &str, tip: &str, v: i32, lo: i32, hi: i32, set: fn(&mut Note, i32)| {
                    ui.label(RichText::new(name).color(DIM));
                    let mut x = v;
                    if ui.add(DragValue::new(&mut x).range(lo..=hi).speed(0.3)).on_hover_text(tip).changed() {
                        let sel = self.view.sel.clone();
                        // Several notes move together and keep their differences.
                        self.drag_pattern(key, name, |p| {
                            for n in p.notes.iter_mut().filter(|n| sel.contains(&n.id)) {
                                set(n, x - v);
                            }
                        });
                    }
                };
            field(ui, 10, "Velocity", "Loudness, 1-127", n.vel as i32, 1, 127, |n, d| {
                n.vel = (n.vel as i32 + d).clamp(1, 127) as u8
            });
            field(ui, 11, "Chance %", "How often the note plays", n.prob as i32, 0, 100, |n, d| {
                n.prob = (n.prob as i32 + d).clamp(0, 100) as u8;
            });
            field(ui, 12, "Length", "Ticks; 240 is a sixteenth", n.len as i32, 1, 61_440, |n, d| {
                n.len = (n.len as i32 + d).clamp(1, 61_440) as u32;
            });
            field(ui, 13, "Shift", "Microtiming in ticks", n.micro as i32, -120, 120, |n, d| {
                n.micro = (n.micro as i32 + d).clamp(-120, 120) as i16;
            });
            field(ui, 14, "Ratchet", "Hits within the note", n.ratchet as i32, 1, 8, |n, d| {
                n.ratchet = (n.ratchet as i32 + d).clamp(1, 8) as u8;
            });
            field(ui, 15, "Slide", "Semitones reached by the end of the note", n.slide as i32, -24, 24, |n, d| {
                n.slide = (n.slide as i32 + d).clamp(-24, 24) as i8;
            });
            let sel = self.view.sel.clone();
            if ui.selectable_label(n.accent, "Accent").clicked() {
                let on = !n.accent;
                self.edit_pattern("Accent", |p| {
                    p.notes.iter_mut().filter(|n| sel.contains(&n.id)).for_each(|n| n.accent = on)
                });
            }
            if !drum && ui.selectable_label(n.glide, "Glide").on_hover_text("Slide in from the previous note").clicked()
            {
                let on = !n.glide;
                self.edit_pattern("Glide", |p| {
                    p.notes.iter_mut().filter(|n| sel.contains(&n.id)).for_each(|n| n.glide = on)
                });
            }
            if ui.button("Fit length").on_hover_text("Make each note one grid step long").clicked() {
                self.edit_pattern("Length", |p| {
                    p.notes.iter_mut().filter(|n| sel.contains(&n.id)).for_each(|n| n.len = grid)
                });
            }
            for l in &n.locks {
                let Some(t) = self.track() else { break };
                let text = format!(
                    "{} {}",
                    t.target_name(l.target),
                    t.spec(l.target).map_or(String::new(), |s| s.format(l.value))
                );
                let b = Button::new(RichText::new(format!("{text}  x")).color(LOCK).size(11.0));
                if ui.add(b).on_hover_text("Click to remove this lock").clicked() {
                    let target = l.target;
                    self.edit_pattern("Remove lock", |p| {
                        for n in p.notes.iter_mut().filter(|n| sel.contains(&n.id)) {
                            n.set_lock(target, None);
                        }
                    });
                }
            }
        });
    }

    /// Knob for a parameter of the selected track. In lock mode it writes to
    /// the selected notes instead of the track.
    pub fn track_param(&mut self, ui: &mut Ui, target: Target, color: Color32) -> Option<Response> {
        let t = self.track()?;
        let (spec, base) = (t.spec(target)?, t.base_value(target)?);
        let pat = self.pattern();
        let locking = self.view.lock_mode && !self.view.sel.is_empty();
        let mark = KnobMark {
            lock: pat.and_then(|p| self.selected(p).iter().find_map(|n| n.lock(target))),
            automated: pat.is_some_and(|p| p.automation.iter().any(|a| a.target == target)),
            modulated: matches!(target, Target::Inst(i) if crate::modulation::is_routed(&t.instrument, i as usize)),
            moved: self.moved(Place::Track(self.view.track), target, spec, base),
            named: false,
        };
        let r = if spec.curve == Curve::Stepped && !spec.labels.is_empty() {
            choice(ui, spec, base, mark)
        } else {
            knob(ui, spec, base, color, mark)
        };
        if let Some(v) = r.changed {
            self.set_track_param(target, v, locking);
        }
        let id = self.view.track;
        r.response.context_menu(|ui| {
            ui.set_min_width(170.0);
            ui.label(RichText::new(spec.name).strong());
            let mut v = mark.lock.unwrap_or(base);
            let speed = (spec.max - spec.min) as f64 / 500.0;
            if ui.add(DragValue::new(&mut v).range(spec.min..=spec.max).speed(speed)).changed() {
                self.set_track_param(target, v, locking);
            }
            if ui.button("Reset to default").clicked() {
                self.set_track_param(target, spec.default, locking);
                ui.close();
            }
            if mark.lock.is_some() && ui.button("Remove lock from selection").clicked() {
                let sel = self.view.sel.clone();
                self.edit_pattern("Remove lock", |p| {
                    for n in p.notes.iter_mut().filter(|n| sel.contains(&n.id)) {
                        n.set_lock(target, None);
                    }
                });
                ui.close();
            }
            self.macro_menu(ui, Place::Track(id), target);
        });
        Some(r.response)
    }

    fn set_track_param(&mut self, target: Target, v: f32, lock: bool) {
        let key =
            1_000 + hash64(&[self.view.track.0, format!("{target:?}").bytes().fold(7, |a, b| a * 131 + b as u64)]) / 2;
        let id = self.view.track;
        let name = self.track().map_or(String::new(), |t| t.target_name(target));
        if lock {
            let sel = self.view.sel.clone();
            let mut full = false;
            self.drag_pattern(key ^ 1, &format!("Lock {name}"), |p| {
                for n in p.notes.iter_mut().filter(|n| sel.contains(&n.id)) {
                    full |= !n.set_lock(target, Some(v));
                }
            });
            if full {
                self.fail(format!("A note can hold at most {MAX_LOCKS} locks."));
            }
        } else {
            self.doc.drag(key, &name, |p| {
                if let Some(t) = p.track_mut(id) {
                    t.set_base(target, v);
                }
            });
        }
    }
}
