//! Step grid for drum lanes and pitches, with a property lane underneath.
use crate::app::*;
use crate::theme::*;
use crate::widgets::*;
use egui::Key;
use egui::*;
use pf_model::*;

const HEAD: f32 = 104.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Prop {
    Velocity,
    Chance,
    Ratchet,
    Shift,
    Length,
    Automation,
}

impl Prop {
    pub const ALL: [(Prop, &'static str); 6] = [
        (Prop::Velocity, "Velocity"),
        (Prop::Chance, "Chance"),
        (Prop::Ratchet, "Ratchet"),
        (Prop::Shift, "Shift"),
        (Prop::Length, "Length"),
        (Prop::Automation, "Automation"),
    ];
    /// Bar height for a note, 0..1.
    fn get(self, n: &Note, grid: u32) -> f32 {
        match self {
            Prop::Velocity => n.vel as f32 / 127.0,
            Prop::Chance => n.prob as f32 / 100.0,
            Prop::Ratchet => n.ratchet as f32 / MAX_RATCHET as f32,
            Prop::Shift => n.micro as f32 / (2.0 * MAX_MICRO as f32) + 0.5,
            Prop::Length => n.len as f32 / (4 * grid) as f32,
            Prop::Automation => 0.0,
        }
    }
    fn set(self, n: &mut Note, v: f32, grid: u32) {
        match self {
            Prop::Velocity => n.vel = (v * 127.0).round().clamp(1.0, 127.0) as u8,
            Prop::Chance => n.prob = (v * 100.0).round().clamp(0.0, 100.0) as u8,
            Prop::Ratchet => n.ratchet = (v * MAX_RATCHET as f32).ceil().clamp(1.0, MAX_RATCHET as f32) as u8,
            Prop::Shift => n.micro = ((v - 0.5) * 2.0 * MAX_MICRO as f32).round() as i16,
            Prop::Length => n.len = ((v * 8.0).round().max(1.0) * grid as f32 / 2.0) as u32,
            Prop::Automation => {}
        }
    }
    fn text(self, n: &Note) -> String {
        match self {
            Prop::Velocity => format!("Velocity {}", n.vel),
            Prop::Chance => format!("Chance {} %", n.prob),
            Prop::Ratchet => format!("Ratchet {}", n.ratchet),
            Prop::Shift => format!("Shift {:+} ticks", n.micro),
            Prop::Length => format!("Length {} ticks", n.len),
            Prop::Automation => String::new(),
        }
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Drag {
    Paint(bool),
    Box(Pos2),
}

impl App {
    /// Pitches shown as rows, top to bottom.
    fn step_rows(&self) -> Vec<u8> {
        let Some(t) = self.track() else { return vec![] };
        if t.instrument.is_drum() {
            return (0..t.instrument.lanes.len() as u8).collect();
        }
        let key = self.project().key;
        let lo = self.view.low_pitch;
        (lo..=lo.saturating_add(24).min(127)).rev().filter(|p| !t.scale_lock || key.contains(*p)).collect()
    }

    pub fn steps(&mut self, ui: &mut Ui) {
        let (Some(track), Some(pat)) = (self.track().cloned(), self.pattern().cloned()) else { return };
        let Some(ti) = self.track_index() else { return };
        let drum = track.instrument.is_drum();
        let color = rgb(track.color);
        let rows = self.step_rows();

        ui.horizontal_wrapped(|ui| {
            self.tool_choice(ui);
            if !drum {
                ui.label(RichText::new("Range").color(DIM));
                if ui.button("Lower").clicked() {
                    self.view.low_pitch = self.view.low_pitch.saturating_sub(12);
                }
                if ui.button("Higher").clicked() {
                    self.view.low_pitch = (self.view.low_pitch + 12).min(103);
                }
                let lo = self.view.low_pitch;
                ui.label(format!("{} to {}", note_name(lo), note_name(lo + 24)));
                let (above, below) = (
                    pat.notes.iter().filter(|n| n.pitch > lo + 24).count(),
                    pat.notes.iter().filter(|n| n.pitch < lo).count(),
                );
                if above + below > 0 {
                    let t = RichText::new(format!("{above} above, {below} below")).color(WARN);
                    if ui.button(t).on_hover_text("Notes outside this range. Click to show them.").clicked() {
                        let first = pat.notes.iter().map(|n| n.pitch).min().unwrap_or(48);
                        self.view.low_pitch = (first / 12 * 12).min(103);
                    }
                }
                let mut lock = track.scale_lock;
                if ui
                    .checkbox(&mut lock, "Stay in key")
                    .on_hover_text("Show and enter only notes of the project key")
                    .changed()
                {
                    self.doc.edit("Scale lock", |p| p.tracks[ti].scale_lock = lock);
                }
            }
            self.lane_choice(ui);
        });

        let avail = ui.available_size();
        // In a very low window the notes matter more than the bars below them.
        let low = avail.y < 190.0;
        let prop_h = if low { 0.0 } else { 64.0 };
        let insp_h = if low { 0.0 } else { 34.0 };
        let n = pat.steps;
        let cell_w = ((avail.x - HEAD - 4.0) / n as f32).clamp(17.0, 62.0);
        self.view.cell_w = cell_w;
        let space = (avail.y - prop_h - insp_h - 44.0).max(40.0);
        let cell_h = (space / rows.len().max(1) as f32).clamp(17.0, 40.0);
        let playhead = self.audio.track_tick(ti).filter(|_| self.playing_visible_pattern(ti));

        let area = ScrollArea::horizontal().id_salt("steps-h").auto_shrink([false, true]).max_height(avail.y - insp_h);
        area.show(ui, |ui| {
            // Bar and beat ruler.
            let (ruler, _) = ui.allocate_exact_size(vec2(HEAD + cell_w * n as f32, 16.0), Sense::hover());
            let bar = self.project().sig.bar_ticks();
            let beat = self.project().sig.beat_ticks();
            for s in 0..n {
                let t = s * pat.step_ticks;
                if t % beat == 0 {
                    let x = ruler.left() + HEAD + s as f32 * cell_w;
                    let text =
                        if t % bar == 0 { format!("{}", t / bar + 1) } else { format!(".{}", t % bar / beat + 1) };
                    let c = if t % bar == 0 { TEXT } else { DIM };
                    ui.painter().text(pos2(x + 2.0, ruler.center().y), Align2::LEFT_CENTER, text, small(), c);
                }
            }
            ScrollArea::vertical().id_salt("steps-v").max_height(space).auto_shrink([false, true]).show(ui, |ui| {
                self.grid(ui, &track, &pat, &rows, ti, (cell_w, cell_h), color, playhead);
            });
            if low {
                return;
            }
            let (rect, _) = ui.allocate_exact_size(vec2(HEAD + cell_w * n as f32, prop_h), Sense::hover());
            let area = Rect::from_min_max(rect.min + vec2(HEAD, 6.0), rect.max);
            self.prop_lane(ui, &pat, &rows, area, area.left(), cell_w, color);
        });
        if !low {
            self.inspector(ui);
        }
    }

    /// The engine may be playing another scene or pattern than the one shown.
    pub fn playing_visible_pattern(&self, _track: usize) -> bool {
        use std::sync::atomic::Ordering::Relaxed;
        let Some(t) = self.audio.telemetry() else { return false };
        if t.song_mode.load(Relaxed) {
            let bar = self.project().sig.bar_ticks() as u64;
            let mut at = t.tick.load(Relaxed) / bar;
            for s in &self.project().song {
                let len = (s.bars * s.repeats) as u64;
                if at < len {
                    let shown = self.pattern_id();
                    return self.project().scene(s.scene).and_then(|s| s.slots.get(&self.view.track).copied()) == shown;
                }
                at -= len;
            }
            return false;
        }
        let live = self.project().scenes.get(t.scene.load(Relaxed) as usize);
        live.and_then(|s| s.slots.get(&self.view.track).copied()) == self.pattern_id()
    }

    #[allow(clippy::too_many_arguments)]
    fn grid(
        &mut self,
        ui: &mut Ui,
        track: &Track,
        pat: &Pattern,
        rows: &[u8],
        ti: usize,
        (cw, ch): (f32, f32),
        color: Color32,
        playhead: Option<u32>,
    ) {
        let drum = track.instrument.is_drum();
        let n = pat.steps;
        let size = vec2(HEAD + cw * n as f32, ch * rows.len() as f32);
        let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
        let cells = Rect::from_min_max(rect.min + vec2(HEAD, 0.0), rect.max);
        let r = ui.interact(cells, ui.scope_id().with("cells"), Sense::click_and_drag());
        let key = self.project().key;
        let (bar, beat) = (self.project().sig.bar_ticks(), self.project().sig.beat_ticks());
        let clip = ui.clip_rect();

        for (ri, pitch) in rows.iter().enumerate() {
            let y = rect.top() + ri as f32 * ch;
            let head = Rect::from_min_size(pos2(clip.left().max(rect.left()), y), vec2(HEAD - 4.0, ch - 2.0));
            let hr = ui.interact(head, ui.scope_id().with(("head", ri)), Sense::click());
            let picked = if drum { self.view.lane == *pitch } else { self.view.cursor.0 == ri };
            let name = if drum { track.instrument.lanes[*pitch as usize].name.clone() } else { note_name(*pitch) };
            let root = !drum && pitch % 12 == key.root;
            let fill = if picked {
                mix(RAISED, color, 0.25)
            } else if root {
                Color32::from_rgb(46, 50, 60)
            } else {
                PANEL
            };
            ui.painter().rect_filled(head, 3.0, fill);
            ui.painter().text(
                head.left_center() + vec2(8.0, 0.0),
                Align2::LEFT_CENTER,
                &name,
                FontId::proportional(12.0),
                TEXT,
            );
            hr.widget_info(|| WidgetInfo::labeled(Role::Button, true, format!("Play {name}")));
            if hr.clicked() {
                self.view.lane = if drum { *pitch } else { self.view.lane };
                self.view.cursor.0 = ri;
                self.audio.tap(ti, *pitch, self.view.velocity);
            }
            hr.on_hover_text("Click to hear it");
            let in_key = drum || key.contains(*pitch);
            for s in 0..n {
                let cell = Rect::from_min_size(pos2(cells.left() + s as f32 * cw, y), vec2(cw, ch));
                if !clip.intersects(cell) {
                    continue;
                }
                let t = s * pat.step_ticks;
                let base = if t % (2 * beat) < beat { RAISED } else { Color32::from_rgb(33, 36, 43) };
                let base = if in_key { base } else { mix(base, BG, 0.55) };
                ui.painter().rect_filled(cell.shrink(1.5), 3.0, base);
                if t.is_multiple_of(bar) && s > 0 {
                    ui.painter().vline(cell.left(), cell.y_range(), Stroke::new(1.0, DIM));
                }
            }
            for note in pat.notes.iter().filter(|x| x.pitch == *pitch && x.start < pat.len_ticks()) {
                let x = cells.left() + note.start as f32 / pat.step_ticks as f32 * cw;
                let w = if drum { cw } else { note.len as f32 / pat.step_ticks as f32 * cw };
                let pad =
                    Rect::from_min_size(pos2(x, y), vec2(w.max(cw * 0.35).min(cells.right() - x), ch)).shrink(1.5);
                let glow = mix(mix(BG, color, 0.35), color, note.vel as f32 / 127.0);
                let lit = playhead.is_some_and(|p| p >= note.start && p < note.start + pat.step_ticks);
                let p = ui.painter();
                p.rect_filled(pad, 3.0, if lit { mix(glow, Color32::WHITE, 0.5) } else { glow });
                if self.view.sel.contains(&note.id) {
                    p.rect_stroke(pad, 3.0, Stroke::new(2.0, Color32::WHITE), StrokeKind::Inside);
                }
                // Badges: ratchet divisions, chance, accent, glide and locks.
                for k in 1..note.ratchet {
                    let bx = pad.left() + pad.width() * k as f32 / note.ratchet as f32;
                    p.vline(bx, pad.y_range(), Stroke::new(1.5, WELL));
                }
                if note.prob < 100 {
                    let h = pad.height() * (1.0 - note.prob as f32 / 100.0);
                    p.rect_filled(
                        Rect::from_min_size(pad.min, vec2(pad.width(), h)),
                        3.0,
                        Color32::from_black_alpha(130),
                    );
                }
                if note.accent {
                    p.circle_filled(pad.left_top() + vec2(5.0, 5.0), 2.5, WELL);
                }
                if note.glide {
                    p.line_segment(
                        [pad.left_bottom() + vec2(2.0, -3.0), pad.left_bottom() + vec2(9.0, -9.0)],
                        Stroke::new(2.0, WELL),
                    );
                }
                if !note.locks.is_empty() {
                    p.circle_filled(pad.right_top() + vec2(-5.0, 5.0), 3.0, LOCK);
                }
            }
        }
        if let Some(t) = playhead {
            let x = cells.left() + t as f32 / pat.step_ticks as f32 * cw;
            ui.painter().vline(x, cells.y_range(), Stroke::new(2.0, ACCENT));
        }
        self.grid_input(ui, &r, cells, pat, rows, ti, (cw, ch), drum);
        if r.has_focus() {
            let (row, step) = self.view.cursor;
            let c = Rect::from_min_size(cells.min + vec2(step as f32 * cw, row as f32 * ch), vec2(cw, ch));
            ui.painter().rect_stroke(c.shrink(0.5), 3.0, Stroke::new(2.0, ACCENT), StrokeKind::Inside);
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn grid_input(
        &mut self,
        ui: &mut Ui,
        r: &Response,
        cells: Rect,
        pat: &Pattern,
        rows: &[u8],
        ti: usize,
        (cw, ch): (f32, f32),
        drum: bool,
    ) {
        if rows.is_empty() {
            return;
        }
        let hit = |p: Pos2| {
            let c = ((p.x - cells.left()) / cw).floor().clamp(0.0, pat.steps as f32 - 1.0) as u32;
            let row = ((p.y - cells.top()) / ch).floor().clamp(0.0, rows.len() as f32 - 1.0) as usize;
            (row, c)
        };
        let mods = ui.input(|i| i.modifiers);
        let selecting = self.view.tool == Tool::Select || mods.command;
        let state = r.id.with("drag");
        let down = ui.input(|i| i.pointer.primary_pressed()) && r.contains_pointer();
        if down && let Some(p) = r.interact_pointer_pos().or(r.hover_pos()) {
            r.request_focus();
            let (row, step) = hit(p);
            self.view.cursor = (row, step);
            if drum {
                self.view.lane = rows[row];
            }
            let there = pat.at_step(step, rows[row]).map(|n| n.id);
            if selecting {
                if !mods.command && !mods.shift {
                    self.view.sel.clear();
                }
                if let Some(id) = there {
                    if let Some(i) = self.view.sel.iter().position(|s| *s == id) {
                        self.view.sel.remove(i);
                    } else {
                        self.view.sel.push(id);
                    }
                }
                ui.data_mut(|d| d.insert_temp(state, Drag::Box(p)));
            } else {
                self.view.sel.clear();
                ui.data_mut(|d| d.insert_temp(state, Drag::Paint(there.is_none())));
                self.paint_cell(ti, rows[row], step, there.is_none());
            }
        } else if r.dragged_by(PointerButton::Primary)
            && let (Some(p), Some(d)) = (r.interact_pointer_pos(), ui.data(|d| d.get_temp::<Drag>(state)))
        {
            match d {
                Drag::Paint(add) => {
                    let (row, step) = hit(p);
                    if (row, step) != self.view.cursor {
                        self.view.cursor = (row, step);
                        self.paint_cell(ti, rows[row], step, add);
                    }
                }
                Drag::Box(from) => {
                    let area = Rect::from_two_pos(from, p);
                    ui.painter().rect(
                        area,
                        0.0,
                        ACCENT.gamma_multiply(0.15),
                        Stroke::new(1.0, ACCENT),
                        StrokeKind::Inside,
                    );
                    let ((r0, c0), (r1, c1)) = (hit(area.min), hit(area.max));
                    if area.size().max_elem() > 4.0 {
                        let (t0, t1) = (c0 * pat.step_ticks, (c1 + 1) * pat.step_ticks);
                        let inside = pat
                            .notes
                            .iter()
                            .filter(|n| rows[r0..=r1].contains(&n.pitch) && (t0..t1).contains(&n.start));
                        self.view.sel = inside.map(|n| n.id).collect();
                    }
                }
            }
        }
        if r.secondary_clicked()
            && let Some(p) = r.interact_pointer_pos()
        {
            let (row, step) = hit(p);
            self.view.cursor = (row, step);
            if let Some(n) = pat.at_step(step, rows[row])
                && !self.view.sel.contains(&n.id)
            {
                self.view.sel = vec![n.id];
            }
        }
        r.context_menu(|ui| self.note_menu(ui, drum));
        own_arrows(ui, r);
        if r.has_focus() {
            let (mut row, mut step) = self.view.cursor;
            let mut enter = false;
            ui.input_mut(|i| {
                let mut key = |k| i.consume_key(Modifiers::NONE, k);
                if key(Key::ArrowLeft) {
                    step = step.saturating_sub(1);
                }
                if key(Key::ArrowRight) {
                    step = (step + 1).min(pat.steps - 1);
                }
                if key(Key::ArrowUp) {
                    row = row.saturating_sub(1);
                }
                if key(Key::ArrowDown) {
                    row = (row + 1).min(rows.len() - 1);
                }
                enter = key(Key::Enter);
            });
            row = row.min(rows.len() - 1);
            step = step.min(pat.steps - 1);
            if (row, step) != self.view.cursor {
                self.view.cursor = (row, step);
                self.view.sel = pat.at_step(step, rows[row]).map(|n| n.id).into_iter().collect();
                if drum {
                    self.view.lane = rows[row];
                }
            }
            if enter {
                self.paint_cell(ti, rows[row], step, pat.at_step(step, rows[row]).is_none());
                self.doc.end_gesture();
            }
        }
    }

    fn paint_cell(&mut self, ti: usize, pitch: u8, step: u32, add: bool) {
        let (t, Some(pid)) = (self.view.track, self.pattern_id()) else { return };
        let Some(pat) = self.pattern() else { return };
        let there = pat.at_step(step, pitch).map(|n| n.id);
        let grid = pat.step_ticks;
        if add == there.is_some() {
            return;
        }
        let vel = self.view.velocity;
        self.doc.drag(5, if add { "Add notes" } else { "Remove notes" }, |p| {
            if add {
                let mut n = Note::new(step * grid, grid, pitch);
                n.vel = vel;
                p.add_note(t, pid, n);
            } else if let Some(x) = p.track_mut(t).and_then(|t| t.pattern_mut(pid)) {
                x.notes.retain(|n| Some(n.id) != there);
            }
        });
        if add && !self.audio.playing() {
            self.audio.tap(ti, pitch, vel);
        }
    }

    /// Quick entry of common properties, shared by the grid editors.
    pub fn note_menu(&mut self, ui: &mut Ui, drum: bool) {
        let sel = self.view.sel.clone();
        if sel.is_empty() {
            ui.label("Right-click a note to edit it.");
            return;
        }
        let mut apply = |ui: &mut Ui, label: &str, f: &dyn Fn(&mut Note)| {
            if ui.button(label).clicked() {
                self.edit_pattern(label, |p| p.notes.iter_mut().filter(|n| sel.contains(&n.id)).for_each(f));
                ui.close();
            }
        };
        apply(ui, "Toggle accent", &|n| n.accent ^= true);
        if !drum {
            apply(ui, "Toggle glide", &|n| n.glide ^= true);
        }
        ui.menu_button("Ratchet", |ui| {
            for r in [1u8, 2, 3, 4, 6, 8] {
                apply(ui, &format!("{r} hits"), &|n| n.ratchet = r);
            }
        });
        ui.menu_button("Chance", |ui| {
            for c in [100u8, 75, 50, 25, 10] {
                apply(ui, &format!("{c} %"), &|n| n.prob = c);
            }
        });
        apply(ui, "Clear locks", &|n| n.locks.clear());
        ui.separator();
        if ui.button("Delete").clicked() {
            self.run(crate::actions::Action::Delete);
            ui.close();
        }
    }

    /// Which note property, or automation, the lane below the grid edits.
    pub fn lane_choice(&mut self, ui: &mut Ui) {
        ui.label(RichText::new("Edit below").color(DIM));
        let name = Prop::ALL.iter().find(|p| p.0 == self.view.prop).map_or("", |p| p.1);
        combo(ui, "Edit below the grid", 86.0, name, |ui| {
            for (p, n) in Prop::ALL {
                ui.selectable_value(&mut self.view.prop, p, n);
            }
        });
        if self.view.prop == Prop::Automation {
            self.auto_choice(ui);
        }
    }

    /// Bars for one note property. `x0` is the screen position of step zero and
    /// `cw` the width of a step, so the lane follows any scrolled grid.
    #[allow(clippy::too_many_arguments)]
    pub fn prop_lane(&mut self, ui: &mut Ui, pat: &Pattern, rows: &[u8], area: Rect, x0: f32, cw: f32, color: Color32) {
        let prop = self.view.prop;
        if prop == Prop::Automation {
            self.auto_lane(ui, pat, area, x0, cw, color);
            return;
        }
        let drum = self.track().is_some_and(|t| t.instrument.is_drum());
        let r = ui.interact(area, ui.scope_id().with("props"), Sense::click_and_drag());
        let p = ui.painter();
        p.rect_filled(area, 3.0, WELL);
        let head = pos2(f32::max(ui.clip_rect().left(), area.left() - HEAD) + 8.0, area.center().y);
        let name = Prop::ALL.iter().find(|x| x.0 == prop).map_or("", |x| x.1);
        p.text(head, Align2::LEFT_CENTER, name, small(), DIM);
        let p = p.with_clip_rect(area.intersect(ui.clip_rect()));
        let lane = self.view.lane;
        // Drums edit the chosen lane; melodic tracks edit every visible note of the step.
        let shown = |n: &&Note| if drum { n.pitch == lane } else { rows.contains(&n.pitch) };
        let mid = prop == Prop::Shift;
        for n in pat.notes.iter().filter(shown).filter(|n| n.start < pat.len_ticks()) {
            let x = x0 + n.start as f32 / pat.step_ticks as f32 * cw;
            let v = prop.get(n, pat.step_ticks).clamp(0.0, 1.0);
            let y = area.bottom() - v * area.height();
            let from = if mid { area.center().y } else { area.bottom() };
            let c = if self.view.sel.contains(&n.id) { Color32::WHITE } else { color };
            let w = f32::min(cw, 40.0);
            p.rect_filled(Rect::from_two_pos(pos2(x + 2.0, from), pos2(x + w - 2.0, y)), 2.0, c.gamma_multiply(0.75));
            p.hline(x + 2.0..=x + w - 2.0, y, Stroke::new(2.0, c));
        }
        if let Some(pos) = r.interact_pointer_pos().filter(|_| r.dragged() || r.is_pointer_button_down_on()) {
            let step = ((pos.x - x0) / cw).floor().clamp(0.0, pat.steps as f32 - 1.0) as u32;
            let v = ((area.bottom() - pos.y) / area.height()).clamp(0.0, 1.0);
            let (a, b) = (step * pat.step_ticks, (step + 1) * pat.step_ticks);
            let mut hit: Vec<NoteId> =
                pat.notes.iter().filter(shown).filter(|n| (a..b).contains(&n.start)).map(|n| n.id).collect();
            // With part of a chord selected, change only that part.
            if hit.iter().any(|h| self.view.sel.contains(h)) {
                hit.retain(|h| self.view.sel.contains(h));
            }
            if !hit.is_empty() {
                let grid = pat.step_ticks;
                self.drag_pattern(20 + prop as u64, name, |p| {
                    p.notes.iter_mut().filter(|n| hit.contains(&n.id)).for_each(|n| prop.set(n, v, grid));
                });
                if let Some(n) = self.pattern().and_then(|p| p.note(hit[0])) {
                    r.show_tooltip_text(prop.text(n));
                }
            }
        }
    }

    /// Everything on the track that a lane can automate.
    fn auto_targets(&self) -> Vec<Target> {
        let Some(t) = self.track() else { return vec![] };
        let mut v: Vec<Target> = vec![];
        if t.instrument.is_drum() {
            v.extend((0..drum::COUNT as u16).map(|p| Target::Inst(self.view.lane as u16 * DRUM_STRIDE + p)));
        } else {
            // What a route connects is a matter of the patch, not of the pattern.
            let wiring = |i: &usize| crate::modulation::is_wiring(t.instrument.kind, *i);
            v.extend((0..t.instrument.params.len()).filter(|i| !wiring(i)).map(|i| Target::Inst(i as u16)));
        }
        v.extend((0..STRIP.len() as u8).map(Target::Strip));
        for (s, e) in t.effects.iter().enumerate() {
            v.extend((0..e.kind.specs().len() as u8).map(|param| Target::Fx { slot: s as u8, param }));
        }
        // Lanes that exist are always offered, whatever drum lane is selected.
        for a in self.pattern().into_iter().flat_map(|p| &p.automation) {
            if !v.contains(&a.target) {
                v.push(a.target);
            }
        }
        v
    }
    fn auto_target(&self) -> Option<Target> {
        let t = self.track()?;
        let first = self.pattern().and_then(|p| p.automation.first()).map(|a| a.target);
        let cutoff = t.instrument.kind.cutoff_param();
        let default = cutoff.map_or(Target::Strip(strip::VOLUME as u8), |i| Target::Inst(i as u16));
        self.view.auto.filter(|a| a.0 == t.id && t.spec(a.1).is_some()).map(|a| a.1).or(first).or(Some(default))
    }
    fn auto_choice(&mut self, ui: &mut Ui) {
        let (Some(t), Some(now)) = (self.track(), self.auto_target()) else { return };
        let id = t.id;
        let used: Vec<Target> =
            self.pattern().map(|p| p.automation.iter().map(|a| a.target).collect()).unwrap_or_default();
        let list: Vec<(Target, String)> = self.auto_targets().into_iter().map(|x| (x, t.target_name(x))).collect();
        let text = t.target_name(now);
        if used.contains(&now) && ui.button("Clear").on_hover_text("Remove this automation lane").clicked() {
            self.edit_pattern("Clear automation", |p| p.automation.retain(|a| a.target != now));
        }
        combo(ui, "Automated control", 150.0, text, |ui| {
            for (x, n) in list {
                let c = if used.contains(&x) { ACCENT } else { TEXT };
                if ui.selectable_label(x == now, RichText::new(n).color(c)).clicked() {
                    self.view.auto = Some((id, x));
                }
            }
        });
    }

    /// Breakpoints: draw with the pointer, right-drag to erase.
    fn auto_lane(&mut self, ui: &mut Ui, pat: &Pattern, area: Rect, x0: f32, cw: f32, color: Color32) {
        let Some(target) = self.auto_target() else { return };
        let Some(t) = self.track() else { return };
        let (Some(spec), Some(base)) = (t.spec(target), t.base_value(target)) else { return };
        let r = ui.interact(area, ui.scope_id().with("auto"), Sense::click_and_drag());
        let p = ui.painter().with_clip_rect(area.intersect(ui.clip_rect()));
        p.rect_filled(area, 3.0, WELL);
        let y_of = |v: f32| area.bottom() - 3.0 - spec.to_norm(v) * (area.height() - 6.0);
        let x_of = |tick: u32| x0 + tick as f32 / pat.step_ticks as f32 * cw;
        for s in 0..=pat.steps {
            p.vline(x0 + s as f32 * cw, area.y_range(), Stroke::new(1.0, PANEL));
        }
        let lane = pat.automation.iter().find(|a| a.target == target);
        let end = x_of(pat.len_ticks());
        match lane.filter(|l| !l.points.is_empty()) {
            Some(l) => {
                let mut line = vec![pos2(x0, y_of(l.points[0].value))];
                line.extend(l.points.iter().map(|a| pos2(x_of(a.tick), y_of(a.value))));
                line.push(pos2(end, y_of(l.points[l.points.len() - 1].value)));
                p.add(Shape::line(line, Stroke::new(1.5, color)));
                for a in &l.points {
                    p.circle_filled(pos2(x_of(a.tick), y_of(a.value)), 3.0, color);
                }
            }
            None => {
                p.hline(x0..=end, y_of(base), Stroke::new(1.0, DIM));
                p.text(area.center(), Align2::CENTER_CENTER, "Draw here to automate this control", small(), DIM);
            }
        }
        let erase = ui.input(|i| i.pointer.secondary_down());
        if let Some(pos) = r.interact_pointer_pos().filter(|_| r.dragged() || r.is_pointer_button_down_on()) {
            let step = ((pos.x - x0) / cw).floor().clamp(0.0, pat.steps as f32 - 1.0) as u32;
            let v = spec.from_norm((area.bottom() - 3.0 - pos.y) / (area.height() - 6.0));
            let (a, b) = (step * pat.step_ticks, (step + 1) * pat.step_ticks);
            let mut full = false;
            self.drag_pattern(31, "Automation", |p| {
                let at = p.automation.iter().position(|l| l.target == target);
                let i = match at {
                    Some(i) => i,
                    None if erase => return,
                    None if p.automation.len() >= MAX_AUTO_LANES => {
                        full = true;
                        return;
                    }
                    None => {
                        p.automation.push(AutoLane { target, points: vec![] });
                        p.automation.len() - 1
                    }
                };
                let points = &mut p.automation[i].points;
                points.retain(|q| !(a..b).contains(&q.tick));
                if !erase && points.len() < MAX_AUTO_POINTS {
                    let k = points.partition_point(|q| q.tick < a);
                    points.insert(k, AutoPoint { tick: a, value: v });
                }
                if points.is_empty() {
                    p.automation.remove(i);
                }
            });
            if full {
                self.fail(format!("A pattern can hold at most {MAX_AUTO_LANES} automation lanes."));
            } else if !erase {
                r.show_tooltip_text(format!("{} {}", spec.name, spec.format(v)));
            }
        }
    }
}
