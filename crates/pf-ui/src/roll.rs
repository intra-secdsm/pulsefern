//! Piano roll. Drum tracks show their lanes instead of pitches.
use crate::app::*;
use crate::theme::*;
use crate::widgets::*;
use egui::Key;
use egui::*;
use pf_model::*;

const KEYS: f32 = 74.0;

#[derive(Clone, Copy, PartialEq)]
enum Grab {
    Move,
    /// The flag marks a note that was just created.
    Resize(bool),
    Box(Pos2),
}

/// State of a drag. Positions are always computed from the notes as they were
/// at its start, so nothing drifts or gets squashed on the way.
#[derive(Clone)]
struct Drag {
    grab: Grab,
    tick: f32,
    pitch: i32,
    notes: Vec<Note>,
}

impl App {
    /// Move or resize the notes of a drag from their original positions.
    fn apply_drag(&mut self, d: &Drag, dt: i64, dp: i32) {
        let Some(t) = self.track() else { return };
        let (drum, lock, key) = (t.instrument.is_drum(), t.scale_lock, self.project().key);
        let top = if drum { t.instrument.lanes.len() as i32 - 1 } else { 127 };
        let snap = self.view.snap.max(1) as i64;
        let len = self.pattern().map_or(0, Pattern::len_ticks) as i64;
        match d.grab {
            Grab::Move => {
                // The group stops as a whole at the edges.
                let first = d.notes.iter().map(|n| n.start as i64).min().unwrap_or(0);
                let last = d.notes.iter().map(|n| n.start as i64).max().unwrap_or(0);
                let dt = dt.clamp(-first, i64::max(len - 1 - last, 0));
                let lo = d.notes.iter().map(|n| n.pitch as i32).min().unwrap_or(0);
                let hi = d.notes.iter().map(|n| n.pitch as i32).max().unwrap_or(0);
                // Notes may sit on drum lanes that no longer exist, above the top.
                let dp = dp.clamp(-lo, i32::max(top - hi, -lo));
                self.drag_pattern(50, "Move notes", |p| {
                    for o in &d.notes {
                        if let Some(n) = p.note_mut(o.id) {
                            n.start = (o.start as i64 + dt) as u32;
                            n.pitch = (o.pitch as i32 + dp) as u8;
                            if lock && !drum && dp != 0 {
                                n.pitch = key.snap(n.pitch);
                            }
                        }
                    }
                });
            }
            Grab::Resize(_) => {
                let mut kept = self.view.last_len;
                self.drag_pattern(51, "Resize notes", |p| {
                    for o in &d.notes {
                        if let Some(n) = p.note_mut(o.id) {
                            n.len = (o.len as i64 + dt).clamp(i64::min(snap, 30), 61_440) as u32;
                            kept = n.len;
                        }
                    }
                });
                self.view.last_len = kept;
            }
            Grab::Box(_) => {}
        }
    }

    pub fn roll(&mut self, ui: &mut Ui) {
        let (Some(track), Some(pat), Some(ti)) = (self.track().cloned(), self.pattern().cloned(), self.track_index())
        else {
            return;
        };
        let drum = track.instrument.is_drum();
        let color = rgb(track.color);
        ui.horizontal_wrapped(|ui| {
            self.tool_choice(ui);
            ui.label(RichText::new("Zoom").color(DIM));
            ui.spacing_mut().slider_width = 80.0;
            let z = Slider::new(&mut self.view.roll_zoom, 1.0..=16.0).logarithmic(true).show_value(false);
            ui.add(z).on_hover_text("Time zoom. Ctrl and the wheel work too.");
            ui.add(Slider::new(&mut self.view.roll_h, 8.0..=30.0).show_value(false)).on_hover_text("Row height");
            let name = Pattern::GRIDS.iter().find(|g| g.1 == self.view.snap).map_or("Off", |g| g.0);
            ui.label(RichText::new("Snap").color(DIM));
            combo(ui, "Snap", 58.0, name, |ui| {
                for (n, t) in Pattern::GRIDS {
                    ui.selectable_value(&mut self.view.snap, t, n);
                }
                ui.selectable_value(&mut self.view.snap, 1, "Off");
            });
            if !drum {
                let mut lock = track.scale_lock;
                if ui.checkbox(&mut lock, "Stay in key").changed() {
                    self.doc.edit("Scale lock", |p| p.tracks[ti].scale_lock = lock);
                }
            }
            self.lane_choice(ui);
        });

        // Rows from top to bottom.
        let rows: Vec<u8> =
            if drum { (0..track.instrument.lanes.len() as u8).collect() } else { (0..=127u8).rev().collect() };
        let rh = self.view.roll_h;
        let avail = ui.available_rect_before_wrap();
        // In a very low window the notes matter more than the bars below them.
        let lane_h = if avail.height() < 170.0 { 0.0 } else { 64.0 };
        let below = if lane_h > 0.0 { lane_h + 34.0 } else { 0.0 };
        let bottom = f32::max(avail.bottom() - below, avail.top() + 40.0);
        let grid = Rect::from_min_max(avail.min, pos2(avail.right(), bottom));
        let ppt = (grid.width() - KEYS - 16.0) / pat.len_ticks() as f32 * self.view.roll_zoom;
        let mut child = ui.new_child(UiBuilder::new().max_rect(grid));
        let mut area = ScrollArea::both().id_salt("roll").auto_shrink(false);
        if self.view.roll_seen.replace(pat.id) != Some(pat.id) && !drum {
            // Start where the notes are.
            let (lo, hi) = pat.notes.iter().fold((127, 0), |(a, b), n| (u8::min(a, n.pitch), u8::max(b, n.pitch)));
            let mid = if lo > hi { 54.0 } else { (lo as f32 + hi as f32) / 2.0 };
            area = area.vertical_scroll_offset(f32::max((127.5 - mid) * rh - grid.height() / 2.0, 0.0));
        }
        let playhead = self.audio.track_tick(ti).filter(|_| self.playing_visible_pattern(ti));
        let out = area.show(&mut child, |ui| {
            let size = vec2(KEYS + ppt * pat.len_ticks() as f32 + 12.0, rh * rows.len() as f32 + 16.0);
            let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
            self.roll_grid(ui, rect, &track, &pat, &rows, ti, ppt, color, playhead);
            rect.left() + KEYS
        });
        if lane_h > 0.0 {
            let lane = Rect::from_min_max(
                pos2(grid.left() + KEYS, grid.bottom() + 6.0),
                pos2(grid.right(), grid.bottom() + lane_h),
            );
            self.prop_lane(ui, &pat, &rows, lane, out.inner, ppt * pat.step_ticks as f32, color);
            ui.advance_cursor_after_rect(Rect::from_min_max(avail.min, lane.max));
            self.inspector(ui);
        }

        let (over, wheel) = ui.input(|i| (i.pointer.hover_pos().is_some_and(|p| grid.contains(p)), i.zoom_delta()));
        if over && wheel != 1.0 {
            self.view.roll_zoom = (self.view.roll_zoom * wheel).clamp(1.0, 16.0);
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn roll_grid(
        &mut self,
        ui: &mut Ui,
        rect: Rect,
        track: &Track,
        pat: &Pattern,
        rows: &[u8],
        ti: usize,
        ppt: f32,
        color: Color32,
        playhead: Option<u32>,
    ) {
        let drum = track.instrument.is_drum();
        let (rh, key, clip) = (self.view.roll_h, self.project().key, ui.clip_rect());
        let origin = rect.min + vec2(KEYS, 16.0);
        let cells = Rect::from_min_max(origin, rect.max);
        let len = pat.len_ticks();
        let r = ui.interact(cells, ui.scope_id().with("roll-cells"), Sense::click_and_drag());
        r.widget_info(|| WidgetInfo::labeled(Role::Canvas, true, "Piano roll notes"));
        let row_of = |pitch: u8| if drum { pitch as usize } else { 127 - pitch as usize };
        let x_of = |t: u32| origin.x + t as f32 * ppt;
        let y_of = |pitch: u8| origin.y + row_of(pitch) as f32 * rh;
        let p = ui.painter().clone();
        let black = |pitch: u8| matches!(pitch % 12, 1 | 3 | 6 | 8 | 10);
        let visible = |y: f32| y + rh >= clip.top() && y <= clip.bottom();
        for &pitch in rows.iter().filter(|p| visible(y_of(**p))) {
            let c = if drum {
                if pitch % 2 == 0 { RAISED } else { PANEL }
            } else if pitch % 12 == key.root {
                Color32::from_rgb(52, 57, 69)
            } else if key.contains(pitch) {
                Color32::from_rgb(37, 41, 49)
            } else {
                Color32::from_rgb(25, 28, 33)
            };
            let row = Rect::from_min_size(pos2(origin.x, y_of(pitch)), vec2(len as f32 * ppt, rh - 1.0));
            p.rect_filled(row, 0.0, c);
        }
        let (bar, beat) = (self.project().sig.bar_ticks(), self.project().sig.beat_ticks());
        for s in 0..=pat.steps {
            let t = s * pat.step_ticks;
            let step_px = pat.step_ticks as f32 * ppt;
            let c = match () {
                _ if s == pat.steps => ACCENT,
                _ if t.is_multiple_of(bar) => DIM,
                _ if t.is_multiple_of(beat) => LINE,
                _ if step_px > 7.0 => Color32::from_rgb(20, 22, 27),
                _ => continue,
            };
            p.vline(x_of(t), clip.y_range(), Stroke::new(1.0, c));
        }

        let note_rect = |n: &Note| {
            let w = f32::max(n.len as f32 * ppt, 4.0);
            Rect::from_min_size(pos2(x_of(n.start), y_of(n.pitch)), vec2(w, rh - 1.0))
        };
        for n in pat.notes.iter().filter(|n| n.start < len && visible(y_of(n.pitch))) {
            let nr = note_rect(n);
            let glow = mix(mix(BG, color, 0.4), color, n.vel as f32 / 127.0);
            let lit = playhead.is_some_and(|t| t >= n.start && t < n.end());
            p.rect_filled(nr, 2.0, if lit { mix(glow, Color32::WHITE, 0.45) } else { glow });
            let edge =
                if self.view.sel.contains(&n.id) { Stroke::new(2.0, Color32::WHITE) } else { Stroke::new(1.0, WELL) };
            p.rect_stroke(nr, 2.0, edge, StrokeKind::Inside);
            for k in 1..n.ratchet {
                p.vline(nr.left() + nr.width() * k as f32 / n.ratchet as f32, nr.y_range(), Stroke::new(1.5, WELL));
            }
            if n.slide != 0 {
                let y = nr.center().y;
                p.line_segment([nr.left_center(), pos2(nr.right(), y - n.slide as f32 * rh)], Stroke::new(1.5, LOCK));
            }
            if !n.locks.is_empty() {
                p.circle_filled(nr.right_top() + vec2(-5.0, 5.0), 3.0, LOCK);
            }
            if rh >= 12.0 && nr.width() > 30.0 && !drum {
                let text = p.with_clip_rect(nr.intersect(clip));
                text.text(nr.left_center() + vec2(4.0, 0.0), Align2::LEFT_CENTER, note_name(n.pitch), small(), WELL);
            }
        }
        if let Some(t) = playhead {
            p.vline(x_of(t), clip.y_range(), Stroke::new(2.0, ACCENT));
        }
        self.roll_input(ui, &r, cells, track, pat, rows, ti, ppt, &note_rect);

        if r.has_focus() && self.view.sel.is_empty() {
            let c = pos2(
                x_of(self.view.cursor.1.min(pat.steps - 1) * pat.step_ticks),
                y_of(self.view.roll_pitch.min(rows.len() as u8 - 1)),
            );
            let c = Rect::from_min_size(c, vec2(pat.step_ticks as f32 * ppt, rh));
            p.rect_stroke(c, 2.0, Stroke::new(2.0, ACCENT), StrokeKind::Inside);
        }

        // Keyboard and ruler stay in view while the notes scroll underneath.
        let keys = Rect::from_min_size(pos2(clip.left(), clip.top()), vec2(KEYS - 2.0, clip.height()));
        p.rect_filled(keys, 0.0, BG);
        let kr = ui.interact(keys, ui.scope_id().with("roll-keys"), Sense::click_and_drag());
        for &pitch in rows.iter().filter(|p| visible(y_of(**p))) {
            let k = Rect::from_min_size(pos2(keys.left(), y_of(pitch)), vec2(KEYS - 4.0, rh - 1.0));
            let (fill, ink) = match () {
                _ if drum => (RAISED, TEXT),
                _ if black(pitch) => (Color32::from_rgb(30, 32, 38), DIM),
                _ => (Color32::from_rgb(205, 209, 216), WELL),
            };
            p.rect_filled(k, 2.0, fill);
            let name = if drum { track.instrument.lanes[pitch as usize].name.clone() } else { note_name(pitch) };
            if drum || pitch % 12 == 0 || rh >= 14.0 {
                p.text(k.left_center() + vec2(5.0, 0.0), Align2::LEFT_CENTER, name, small(), ink);
            }
        }
        if let Some(at) = kr.interact_pointer_pos().filter(|_| kr.is_pointer_button_down_on() || kr.dragged()) {
            let row = ((at.y - origin.y) / rh).floor().clamp(0.0, rows.len() as f32 - 1.0) as usize;
            let slot = kr.id.with("last");
            let last: Option<u8> = ui.data(|d| d.get_temp(slot));
            if kr.drag_started() || last != Some(rows[row]) {
                self.audio.tap(ti, rows[row], self.view.velocity);
                ui.data_mut(|d| d.insert_temp(slot, rows[row]));
            }
        } else {
            ui.data_mut(|d| d.remove_temp::<u8>(kr.id.with("last")));
        }
        let ruler = Rect::from_min_size(clip.min, vec2(clip.width(), 16.0));
        p.rect_filled(ruler, 0.0, BG);
        let rp = p.with_clip_rect(ruler.with_min_x(clip.left() + KEYS).intersect(clip));
        for b in 0..=len / beat {
            let t = b * beat;
            let text =
                if t.is_multiple_of(bar) { format!("{}", t / bar + 1) } else { format!(".{}", t % bar / beat + 1) };
            if t.is_multiple_of(bar) || beat as f32 * ppt > 24.0 {
                rp.text(pos2(x_of(t) + 3.0, ruler.center().y), Align2::LEFT_CENTER, text, small(), DIM);
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn roll_input(
        &mut self,
        ui: &mut Ui,
        r: &Response,
        cells: Rect,
        track: &Track,
        pat: &Pattern,
        rows: &[u8],
        ti: usize,
        ppt: f32,
        note_rect: &dyn Fn(&Note) -> Rect,
    ) {
        let drum = track.instrument.is_drum();
        let snap = self.view.snap.max(1);
        let key = self.project().key;
        let at = |p: Pos2| {
            let tick = ((p.x - cells.left()) / ppt).clamp(0.0, pat.len_ticks() as f32 - 1.0);
            let row = ((p.y - cells.top()) / self.view.roll_h).floor().clamp(0.0, rows.len() as f32 - 1.0) as usize;
            (tick, rows[row])
        };
        let hit = |p: Pos2| pat.notes.iter().rev().find(|n| n.start < pat.len_ticks() && note_rect(n).contains(p));
        let on_edge = |p: Pos2, n: &Note| {
            let nr = note_rect(n);
            p.x > nr.right() - f32::min(7.0, nr.width() * 0.35)
        };
        let mods = ui.input(|i| i.modifiers);
        let slot = r.id.with("drag");
        if let Some(p) = r.hover_pos()
            && let Some(n) = hit(p)
        {
            ui.set_cursor_icon(if on_edge(p, n) { CursorIcon::ResizeHorizontal } else { CursorIcon::Grab });
        }

        let down = ui.input(|i| i.pointer.primary_pressed()) && r.contains_pointer();
        if down && let Some(p) = r.interact_pointer_pos().or(r.hover_pos()) {
            r.request_focus();
            let (tick, pitch) = at(p);
            self.view.cursor.1 = tick as u32 / pat.step_ticks;
            self.view.roll_pitch = if drum { pitch } else { 127 - pitch };
            if drum {
                self.view.lane = pitch;
            }
            let mut grab = Grab::Box(p);
            let mut notes = vec![];
            match hit(p) {
                Some(n) if mods.command => {
                    if let Some(i) = self.view.sel.iter().position(|s| *s == n.id) {
                        self.view.sel.remove(i);
                    } else {
                        self.view.sel.push(n.id);
                    }
                }
                Some(n) => {
                    if !self.view.sel.contains(&n.id) {
                        self.view.sel = vec![n.id];
                    }
                    grab = if on_edge(p, n) { Grab::Resize(false) } else { Grab::Move };
                    self.view.last_len = n.len;
                    self.audio.tap(ti, n.pitch, n.vel);
                    notes = self.selected(pat).into_iter().cloned().collect();
                }
                None if self.view.tool == Tool::Draw && !mods.command => {
                    let pitch = if track.scale_lock && !drum { key.snap(pitch) } else { pitch };
                    let mut n = Note::new(tick as u32 / snap * snap, self.view.last_len, pitch);
                    n.vel = self.view.velocity;
                    let (t, pid, mut made) = (track.id, pat.id, None);
                    self.doc.drag(51, "Add note", |p| made = p.add_note(t, pid, n));
                    if let Some(id) = made {
                        self.view.sel = vec![id];
                        notes = self.pattern().and_then(|p| p.note(id)).cloned().into_iter().collect();
                        grab = Grab::Resize(true);
                        self.audio.tap(ti, pitch, self.view.velocity);
                    } else {
                        self.fail(format!("A pattern can hold at most {MAX_NOTES} notes."));
                    }
                }
                None if !mods.shift && !mods.command => self.view.sel.clear(),
                None => {}
            }
            ui.data_mut(|d| d.insert_temp(slot, Drag { grab, tick, pitch: pitch as i32, notes }));
        } else if r.dragged_by(PointerButton::Primary)
            && let (Some(p), Some(d)) = (r.interact_pointer_pos(), ui.data(|x| x.get_temp::<Drag>(slot)))
        {
            let (tick, pitch) = at(p);
            // Alt gives free placement for the length of the drag.
            let unit = if mods.alt { 1.0 } else { snap as f32 };
            let dt = ((tick - d.tick) / unit).round() as i64 * unit as i64;
            match d.grab {
                Grab::Box(from) => {
                    let area = Rect::from_two_pos(from, p);
                    ui.painter().rect(
                        area,
                        0.0,
                        ACCENT.gamma_multiply(0.15),
                        Stroke::new(1.0, ACCENT),
                        StrokeKind::Inside,
                    );
                    if area.size().max_elem() > 4.0 {
                        let inside =
                            pat.notes.iter().filter(|n| n.start < pat.len_ticks() && note_rect(n).intersects(area));
                        self.view.sel = inside.map(|n| n.id).collect();
                    }
                }
                Grab::Move | Grab::Resize(false) => {
                    if (p - ui.input(|i| i.pointer.press_origin()).unwrap_or(p)).length() > 3.0 {
                        self.apply_drag(&d, dt, pitch as i32 - d.pitch);
                    }
                }
                Grab::Resize(true) => {
                    // A new note only grows once the pointer passes its end.
                    let end = d.notes.first().map_or(0, Note::end) as f32;
                    if tick > end
                        || self.pattern().and_then(|p| p.note(d.notes[0].id)).is_some_and(|n| n.len != d.notes[0].len)
                    {
                        let want = ((tick - d.notes[0].start as f32) / unit).ceil().max(1.0) as i64 * unit as i64;
                        self.apply_drag(&d, want - d.notes[0].len as i64, 0);
                    }
                }
            }
        }
        if r.secondary_clicked()
            && let Some(p) = r.interact_pointer_pos()
        {
            match hit(p) {
                Some(n) if !self.view.sel.contains(&n.id) => self.view.sel = vec![n.id],
                None => self.view.sel.clear(),
                _ => {}
            }
        }
        r.context_menu(|ui| self.note_menu(ui, drum));

        own_arrows(ui, r);
        if r.has_focus() {
            let (mut dx, mut dy, mut enter) = (0i64, 0i32, false);
            ui.input_mut(|i| {
                let mut key = |k| i.consume_key(Modifiers::NONE, k);
                dx = key(Key::ArrowRight) as i64 - key(Key::ArrowLeft) as i64;
                dy = key(Key::ArrowDown) as i32 - key(Key::ArrowUp) as i32;
                enter = key(Key::Enter);
            });
            if self.view.sel.is_empty() {
                self.view.cursor.1 = (self.view.cursor.1 as i64 + dx).clamp(0, pat.steps as i64 - 1) as u32;
                self.view.roll_pitch = (self.view.roll_pitch as i32 + dy).clamp(0, rows.len() as i32 - 1) as u8;
                if enter {
                    let pitch = rows[self.view.roll_pitch as usize];
                    let mut n = Note::new(self.view.cursor.1 * pat.step_ticks, self.view.last_len, pitch);
                    n.vel = self.view.velocity;
                    let (t, pid) = (track.id, pat.id);
                    self.view.sel = self.doc.edit("Add note", |p| p.add_note(t, pid, n)).into_iter().collect();
                    self.audio.tap(ti, pitch, self.view.velocity);
                }
            } else if dx != 0 || dy != 0 {
                let notes = self.selected(pat).into_iter().cloned().collect();
                let d = Drag { grab: Grab::Move, tick: 0.0, pitch: 0, notes };
                // Lanes count downwards, pitches upwards.
                self.apply_drag(&d, dx * i64::max(snap as i64, 1), if drum { dy } else { -dy });
            } else if enter {
                self.view.sel.clear();
            }
        }
    }
}
