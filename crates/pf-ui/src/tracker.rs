//! Tracker: a text view of the same notes. See `docs/tracker.md`.
//!
//! Nothing is converted or stored separately. Each command stands for one
//! field of [`Note`], so switching editors cannot lose anything.
use crate::app::*;
use crate::theme::*;
use egui::Key;
use egui::*;
use pf_model::*;

const ROW: f32 = 18.0;
const NUM: f32 = 40.0;
const HEAD: f32 = 34.0;
/// Characters before the first effect: note, instrument, velocity.
const FIXED: usize = 10;

pub const COMMANDS: &[(char, &str, &str)] = &[
    ('P', "Chance to play, in percent", "00 to 64 (100 %)"),
    ('R', "Ratchet: number of hits within the note", "01 to 08"),
    ('D', "Play later, in ticks (a sixteenth is F0)", "01 to 78"),
    ('E', "Play earlier, in ticks", "01 to 78"),
    ('U', "Slide up by semitones until the note ends", "01 to 18"),
    ('V', "Slide down by semitones until the note ends", "01 to 18"),
    ('G', "Glide from the previous note", "01 on, 00 off"),
    ('A', "Accent", "01 on, 00 off"),
    ('S', "Sample start offset (sampler tracks)", "00 to FF"),
    ('F', "Filter cutoff, or tone on drums", "00 to FF"),
    ('Q', "Filter resonance", "00 to FF"),
    ('T', "Decay time", "00 to FF"),
    ('K', "Tune", "00 to FF"),
    ('L', "Track volume", "00 to FF"),
    ('M', "Track pan", "00 to FF, 80 is center"),
    ('X', "Send A", "00 to FF"),
    ('Y', "Send B", "00 to FF"),
    ('*', "Any other locked control; made in lock mode", "00 to FF"),
];

/// Three characters: "C-4", "C#4". The octave below 0 is shown as "C--".
fn cell_name(pitch: u8) -> String {
    let full = note_name(pitch);
    let letter = full.trim_end_matches(|c: char| c == '-' || c.is_ascii_digit());
    let octave = (pitch as i32 / 12 - 1).try_into().map_or("-".into(), |o: u8| o.to_string());
    format!("{letter:-<2}{octave}")
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Fx {
    Chance,
    Ratchet,
    Shift,
    Slide,
    Glide,
    Accent,
    Lock(Target),
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Cursor {
    pub row: u32,
    pub voice: usize,
    /// 0 note, 1 instrument, 2 velocity, then command and argument pairs.
    pub field: usize,
    pub anchor: Option<(u32, usize)>,
    /// First of two typed digits.
    pub pending: Option<u8>,
}

/// What the computer keyboard types into.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Entry {
    Play,
    TrackerNote,
    TrackerText,
}

fn letter_target(t: &Track, lane: u8, c: char) -> Option<Target> {
    use InstrumentKind::*;
    let kind = t.instrument.kind;
    let inst =
        |i: usize| Some(Target::Inst(if kind == Drum { lane as u16 * DRUM_STRIDE + i as u16 } else { i as u16 }));
    match (c, kind) {
        ('L', _) => Some(Target::Strip(strip::VOLUME as u8)),
        ('M', _) => Some(Target::Strip(strip::PAN as u8)),
        ('X', _) => Some(Target::Strip(strip::SEND_A as u8)),
        ('Y', _) => Some(Target::Strip(strip::SEND_B as u8)),
        ('S', Sampler) => inst(sampler::OFFSET),
        ('S', Granular) => inst(granular::POSITION),
        ('F', Drum) => inst(drum::TONE),
        ('F', _) => kind.cutoff_param().and_then(inst),
        ('Q', Sampler) => inst(sampler::RESONANCE),
        ('Q', Bass | Poly) => inst(synth::RESONANCE),
        ('Q', Fm | Wavetable | Granular) => inst(voice::RESONANCE),
        ('T', Drum) => inst(drum::DECAY),
        ('T', Sampler) => inst(sampler::DECAY),
        ('T', Bass | Poly) => inst(synth::A_DECAY),
        ('T', _) => inst(voice::A_DECAY),
        ('K', Drum) => inst(drum::TUNE),
        ('K', Sampler) => inst(sampler::TUNE),
        ('K', Bass | Poly) => inst(synth::TUNE),
        ('K', _) => inst(voice::TUNE),
        _ => None,
    }
}

/// Everything about a note beyond pitch and velocity, as commands.
pub fn effects(n: &Note, t: &Track) -> Vec<(char, u8, Fx)> {
    let mut v = vec![];
    if n.prob != 100 {
        v.push(('P', n.prob, Fx::Chance));
    }
    if n.ratchet != 1 {
        v.push(('R', n.ratchet, Fx::Ratchet));
    }
    if n.micro != 0 {
        v.push((if n.micro > 0 { 'D' } else { 'E' }, n.micro.unsigned_abs() as u8, Fx::Shift));
    }
    if n.slide != 0 {
        v.push((if n.slide > 0 { 'U' } else { 'V' }, n.slide.unsigned_abs(), Fx::Slide));
    }
    if n.glide {
        v.push(('G', 1, Fx::Glide));
    }
    if n.accent {
        v.push(('A', 1, Fx::Accent));
    }
    for l in &n.locks {
        let c = "LMXYSFQTK".chars().find(|c| letter_target(t, n.pitch, *c) == Some(l.target)).unwrap_or('*');
        let arg = t.spec(l.target).map_or(0, |s| (s.to_norm(l.value) * 255.0).round() as u8);
        v.push((c, arg, Fx::Lock(l.target)));
    }
    v
}

fn remove(n: &mut Note, f: Fx) {
    match f {
        Fx::Chance => n.prob = 100,
        Fx::Ratchet => n.ratchet = 1,
        Fx::Shift => n.micro = 0,
        Fx::Slide => n.slide = 0,
        Fx::Glide => n.glide = false,
        Fx::Accent => n.accent = false,
        Fx::Lock(t) => {
            n.set_lock(t, None);
        }
    }
}

/// Carry out a command, or explain why it cannot work here.
pub fn apply(n: &mut Note, t: &Track, c: char, arg: u8, star: Option<Target>) -> Result<Fx, String> {
    let info = COMMANDS.iter().find(|x| x.0 == c).ok_or_else(|| format!("There is no command {c}. See Commands."))?;
    let within = |lo: u8, hi: u8| {
        if (lo..=hi).contains(&arg) { Ok(arg) } else { Err(format!("{c} accepts {}.", info.2)) }
    };
    Ok(match c {
        'P' => {
            n.prob = within(0, 100)?;
            Fx::Chance
        }
        'R' => {
            n.ratchet = within(1, MAX_RATCHET)?;
            Fx::Ratchet
        }
        'D' | 'E' => {
            let v = within(0, MAX_MICRO as u8)? as i16;
            n.micro = if c == 'D' { v } else { -v };
            Fx::Shift
        }
        'U' | 'V' => {
            let v = within(0, 24)? as i8;
            n.slide = if c == 'U' { v } else { -v };
            Fx::Slide
        }
        'G' => {
            n.glide = within(0, 1)? == 1;
            Fx::Glide
        }
        'A' => {
            n.accent = within(0, 1)? == 1;
            Fx::Accent
        }
        _ => {
            let target = if c == '*' { star } else { letter_target(t, n.pitch, c) };
            let Some((target, spec)) = target.and_then(|x| Some((x, t.spec(x)?))) else {
                return Err(match c {
                    '*' => "Use lock mode and a knob to lock other controls.".into(),
                    _ => format!("{c} ({}) does not apply to this instrument.", info.1),
                });
            };
            if !n.set_lock(target, Some(spec.from_norm(arg as f32 / 255.0))) {
                return Err(format!("A note can hold at most {MAX_LOCKS} locks."));
            }
            Fx::Lock(target)
        }
    })
}

/// Spread the notes over as few columns as possible, at most one per row and
/// column. Returns note indices per column.
pub fn columns(p: &Pattern, drum: bool, rt: u32) -> Vec<Vec<usize>> {
    let mut cols: Vec<Vec<usize>> = vec![];
    for (i, n) in p.notes.iter().enumerate().filter(|(_, n)| n.start < p.len_ticks()) {
        let free = cols.iter_mut().find(|c| {
            c.last().is_none_or(|l| {
                let l = &p.notes[*l];
                n.start / rt > l.start / rt && (drum || n.start >= l.end())
            })
        });
        match free {
            Some(c) => c.push(i),
            None => cols.push(vec![i]),
        }
    }
    cols
}

struct Block {
    ti: usize,
    id: TrackId,
    x: f32,
    fx: usize,
    cols: Vec<Vec<usize>>,
    /// Number of columns including the empty one for new notes.
    n: usize,
}

impl Block {
    fn chars(&self) -> usize {
        FIXED + self.fx * 4
    }
    fn width(&self, cw: f32) -> f32 {
        self.n as f32 * self.chars() as f32 * cw + 10.0
    }
}

/// First character and width of a field.
fn field_span(f: usize) -> (usize, usize) {
    match f {
        0 => (0, 3),
        1 => (4, 2),
        2 => (7, 2),
        f if f % 2 == 1 => (FIXED + (f - 3) / 2 * 4, 1),
        f => (FIXED + 1 + (f - 4) / 2 * 4, 2),
    }
}

impl App {
    fn track_columns(&self, pat: &Pattern) -> Vec<Vec<usize>> {
        columns(pat, self.track().is_some_and(|t| t.instrument.is_drum()), pat.step_ticks)
    }
    /// Note that starts at the cursor.
    fn tracker_note_at(&self) -> Option<Note> {
        let (p, c) = (self.pattern()?, self.view.trk);
        let cols = self.track_columns(p);
        cols.get(c.voice)?.iter().map(|i| &p.notes[*i]).find(|n| n.start / p.step_ticks == c.row).cloned()
    }
    /// Note still sounding at the start of the cursor's row.
    fn tracker_sounding(&self) -> Option<Note> {
        let (p, c) = (self.pattern()?, self.view.trk);
        let t = c.row * p.step_ticks;
        let cols = self.track_columns(p);
        cols.get(c.voice)?.iter().map(|i| &p.notes[*i]).find(|n| n.start < t && n.end() > t).cloned()
    }
    /// Where a note at the cursor must end: the next note in its column.
    fn tracker_room(&self) -> u32 {
        let (Some(p), c) = (self.pattern(), self.view.trk) else { return STEP };
        let t = c.row * p.step_ticks;
        let cols = self.track_columns(p);
        let next = cols.get(c.voice).and_then(|v| v.iter().map(|i| p.notes[*i].start).find(|s| *s > t));
        next.unwrap_or(p.len_ticks()) - t
    }
    fn tracker_advance(&mut self) {
        let Some(steps) = self.pattern().map(|p| p.steps) else { return };
        let c = &mut self.view.trk;
        c.row = (c.row + self.view.advance) % steps;
        c.anchor = None;
        c.pending = None;
        self.view.trk_scroll = true;
    }

    /// A note played on the computer keyboard while the note field is active.
    pub fn tracker_enter(&mut self, pitch: u8) {
        let Some(p) = self.pattern() else { return };
        let (t, pid, rt) = (self.view.track, p.id, p.step_ticks);
        let drum = self.track().is_some_and(|t| t.instrument.is_drum());
        let start = self.view.trk.row * rt;
        if let Some(n) = self.tracker_note_at() {
            self.edit_pattern("Change note", |p| {
                if let Some(x) = p.note_mut(n.id) {
                    x.pitch = pitch;
                }
            });
        } else {
            let (cut, room, vel) = (self.tracker_sounding(), self.tracker_room(), self.view.velocity);
            let made = self.doc.edit("Enter note", |p| {
                if let Some(c) = cut.filter(|_| !drum)
                    && let Some(x) = p.track_mut(t).and_then(|t| t.pattern_mut(pid)).and_then(|p| p.note_mut(c.id))
                {
                    x.len = start - c.start;
                }
                let mut n = Note::new(start, if drum { rt } else { room }, pitch);
                n.vel = vel;
                p.add_note(t, pid, n)
            });
            // The leftmost free column takes the note; follow it there.
            if let (Some(id), Some(p)) = (made, self.pattern()) {
                let cols = self.track_columns(p);
                self.view.trk.voice = cols.iter().position(|c| c.iter().any(|i| p.notes[*i].id == id)).unwrap_or(0);
            }
        }
        self.tracker_advance();
    }

    fn tracker_off(&mut self) {
        if self.track().is_some_and(|t| t.instrument.is_drum()) {
            self.toast("Drum hits end by themselves and have no note-off.");
            return;
        }
        let Some(rt) = self.pattern().map(|p| p.step_ticks) else { return };
        let t = self.view.trk.row * rt;
        if self.tracker_note_at().is_some() {
            self.toast("A note starts here. Delete it first to place a note-off.");
        } else if let Some(n) = self.tracker_sounding() {
            self.edit_pattern("Note off", |p| {
                if let Some(x) = p.note_mut(n.id) {
                    x.len = t - n.start;
                }
            });
            self.tracker_advance();
        } else {
            self.toast("No note is sounding here.");
        }
    }

    /// Delete key: clears the field under the cursor.
    pub fn tracker_delete(&mut self) {
        let c = self.view.trk;
        let Some(track) = self.track().cloned() else { return };
        if let Some(n) = self.tracker_note_at() {
            let fx = effects(&n, &track);
            self.edit_pattern("Clear field", |p| match c.field {
                0 | 1 => p.clear(&[n.id]),
                f => {
                    if let Some(x) = p.note_mut(n.id) {
                        match fx.get(f.wrapping_sub(3) / 2) {
                            _ if f == 2 => x.vel = 100,
                            Some(e) => remove(x, e.2),
                            None => {}
                        }
                    }
                }
            });
        } else if c.field == 0
            && let Some(p) = self.pattern()
        {
            // On a note-off: let the note before it ring on.
            let (rt, cols) = (p.step_ticks, self.track_columns(p));
            let before =
                cols.get(c.voice).and_then(|v| v.iter().rev().map(|i| &p.notes[*i]).find(|n| n.start < c.row * rt));
            if let Some(n) = before.filter(|n| n.end().div_ceil(rt) == c.row).cloned() {
                let end = c.row * rt + self.tracker_room();
                self.edit_pattern("Remove note-off", |p| {
                    if let Some(x) = p.note_mut(n.id) {
                        x.len = end - n.start;
                    }
                });
            }
        }
        self.tracker_advance();
    }

    fn tracker_digit(&mut self, d: u8) {
        let c = self.view.trk;
        let Some(track) = self.track().cloned() else { return };
        let Some(n) = self.tracker_note_at() else {
            self.toast("Enter a note first; its other fields belong to it.");
            return;
        };
        let Some(high) = c.pending else {
            self.view.trk.pending = Some(d);
            return;
        };
        let v = high << 4 | d;
        self.view.trk.pending = None;
        match c.field {
            1 if track.instrument.is_drum() => {
                if v == 0 || v as usize > track.instrument.lanes.len() {
                    self.fail(format!("This kit has lanes 01 to {:02X}.", track.instrument.lanes.len()));
                    return;
                }
                self.edit_pattern("Change lane", |p| {
                    if let Some(x) = p.note_mut(n.id) {
                        x.pitch = v - 1;
                    }
                });
            }
            1 => {
                self.toast("Each track plays one instrument. Change it in the Sound panel.");
                return;
            }
            2 => {
                if !(1..=127).contains(&v) {
                    self.fail("Velocity accepts 01 to 7F.");
                    return;
                }
                self.edit_pattern("Velocity", |p| {
                    if let Some(x) = p.note_mut(n.id) {
                        x.vel = v;
                    }
                });
            }
            f => {
                let list = effects(&n, &track);
                let Some((ch, _, kind)) = list.get(f.wrapping_sub(4) / 2).copied() else {
                    self.toast("Type a command letter first.");
                    return;
                };
                let star = if let Fx::Lock(t) = kind { Some(t) } else { None };
                let mut changed = n.clone();
                match apply(&mut changed, &track, ch, v, star) {
                    Ok(_) => self.edit_pattern("Command value", |p| {
                        if let Some(x) = p.note_mut(n.id) {
                            *x = changed;
                        }
                    }),
                    Err(e) => {
                        self.fail(e);
                        return;
                    }
                }
            }
        }
        self.tracker_advance();
    }

    fn tracker_letter(&mut self, ch: char) {
        let f = self.view.trk.field;
        let Some(track) = self.track().cloned() else { return };
        let Some(n) = self.tracker_note_at() else {
            self.toast("Enter a note first; commands belong to a note.");
            return;
        };
        let list = effects(&n, &track);
        let mut next = n.clone();
        if let Some(old) = list.get((f - 3) / 2) {
            if old.0 == ch {
                self.view.trk.field += 1;
                return;
            }
            remove(&mut next, old.2);
        }
        let start = match ch {
            'P' => 50,
            'R' => 2,
            'D' | 'E' => 60,
            _ => letter_target(&track, n.pitch, ch)
                .and_then(|t| Some((track.spec(t)?.to_norm(track.base_value(t)?) * 255.0).round() as u8))
                .unwrap_or(1),
        };
        match apply(&mut next, &track, ch, start, None) {
            Ok(kind) => {
                let at = effects(&next, &track).iter().position(|e| e.2 == kind).unwrap_or(0);
                self.edit_pattern("Command", |p| {
                    if let Some(x) = p.note_mut(n.id) {
                        *x = next;
                    }
                });
                self.view.trk.field = 4 + at * 2;
            }
            Err(e) => self.fail(e),
        }
    }

    /// Fill the field under the cursor evenly between the first and last
    /// selected note.
    fn tracker_interpolate(&mut self) {
        let Some(track) = self.track().cloned() else { return };
        let f = self.view.trk.field;
        let notes: Vec<Note> =
            self.pattern().map(|p| self.selected(p).into_iter().cloned().collect()).unwrap_or_default();
        let (Some(a), Some(b)) = (notes.first(), notes.last()) else { return };
        if notes.len() < 3 || a.start == b.start {
            self.toast("Select at least three notes over several rows first.");
            return;
        }
        let kind = if f <= 2 {
            None
        } else {
            self.tracker_note_at().and_then(|n| effects(&n, &track).get((f - 3) / 2).copied())
        };
        let value = |n: &Note| match kind {
            None => Some(n.vel as f32),
            Some(k) => effects(n, &track).iter().find(|e| e.0 == k.0 && (k.0 != '*' || e.2 == k.2)).map(|e| e.1 as f32),
        };
        let (Some(x), Some(y)) = (value(a), value(b)) else {
            self.toast("The first and last selected notes both need this command.");
            return;
        };
        let star = kind.and_then(|k| if let Fx::Lock(t) = k.2 { Some(t) } else { None });
        let mut error = None;
        self.edit_pattern("Interpolate", |p| {
            for n in &notes {
                let v = x + (y - x) * (n.start - a.start) as f32 / (b.start - a.start) as f32;
                if let Some(q) = p.note_mut(n.id) {
                    match kind {
                        None => q.vel = v.round() as u8,
                        Some(k) => error = apply(q, &track, k.0, v.round() as u8, star).err().or(error.take()),
                    }
                }
            }
        });
        if let Some(e) = error {
            self.fail(e);
        }
    }

    pub fn tracker(&mut self, ui: &mut Ui) {
        let Some(pat) = self.pattern().cloned() else { return };
        ui.horizontal_wrapped(|ui| {
            self.lock_choice(ui);
            ui.label(RichText::new("Octave").color(DIM));
            ui.add(DragValue::new(&mut self.view.octave).range(0..=8).speed(0.05))
                .on_hover_text("Minus and Equals change it");
            ui.label(RichText::new("Advance").color(DIM));
            ui.add(DragValue::new(&mut self.view.advance).range(0..=16).speed(0.05))
                .on_hover_text("Rows the cursor moves down after each entry");
            ui.label(RichText::new("Velocity").color(DIM));
            ui.add(DragValue::new(&mut self.view.velocity).range(1..=127).speed(0.3)).on_hover_text("For new notes");
            ui.checkbox(&mut self.prefs.hex_rows, "Hex rows");
            ui.checkbox(&mut self.view.follow, "Follow").on_hover_text("Keep the playing row in view");
            ui.label(RichText::new("Commands per note").color(DIM));
            ui.add(DragValue::new(&mut self.view.fx_cols).range(1..=4).speed(0.05))
                .on_hover_text("Columns shown at least; more appear when notes need them");
            if ui.button("Interpolate").on_hover_text("Blend the current field across the selection").clicked() {
                self.tracker_interpolate();
            }
            ui.menu_button("Commands", |ui| {
                Grid::new("commands").num_columns(3).spacing([14.0, 3.0]).show(ui, |ui| {
                    for (c, what, args) in COMMANDS {
                        ui.label(RichText::new(c.to_string()).monospace().strong().color(ACCENT));
                        ui.label(*what);
                        ui.label(RichText::new(*args).color(DIM));
                        ui.end_row();
                    }
                });
            });
        });
        self.tracker_status(ui);

        let font = FontId::monospace(13.0);
        let cw = ui.painter().layout_no_wrap("0".into(), font.clone(), TEXT).size().x;
        let rt = pat.step_ticks;
        let mut blocks = vec![];
        let mut x = NUM;
        let mut rows = pat.steps;
        for (ti, t) in self.project().tracks.iter().enumerate() {
            let p = self.scene_pattern(t);
            let drum = t.instrument.is_drum();
            let cols = p.map(|p| columns(p, drum, rt)).unwrap_or_default();
            let most = p.map_or(0, |p| p.notes.iter().map(|n| effects(n, t).len()).max().unwrap_or(0));
            // One spare command column on the selected track, to type into.
            let spare = usize::from(t.id == self.view.track && most >= self.view.fx_cols);
            let n = (cols.len() + usize::from(t.id == self.view.track)).max(1);
            let b = Block { ti, id: t.id, x, fx: usize::max(self.view.fx_cols, most + spare), cols, n };
            x += b.width(cw);
            rows = rows.max(p.map_or(0, |p| p.len_ticks().div_ceil(rt)));
            blocks.push(b);
        }
        let playhead =
            self.track_index().and_then(|ti| self.audio.track_tick(ti).filter(|_| self.playing_visible_pattern(ti)));
        let h = f32::max(ui.available_height() - 34.0, 60.0);
        ScrollArea::both().id_salt("tracker").auto_shrink(false).max_height(h).show(ui, |ui| {
            let (rect, _) = ui.allocate_exact_size(vec2(x + 20.0, HEAD + rows as f32 * ROW + 8.0), Sense::hover());
            let cells = Rect::from_min_max(rect.min + vec2(NUM, HEAD), rect.max);
            let r = ui.interact(cells, ui.scope_id().with("tracker-cells"), Sense::click_and_drag());
            r.widget_info(|| WidgetInfo::labeled(Role::Canvas, true, "Tracker rows"));
            self.tracker_draw(ui, rect, &blocks, rows, rt, cw, &font, playhead, r.has_focus());
            self.tracker_mouse(ui, &r, rect, &blocks, cw);
            self.tracker_keys(ui, &r, &blocks);
            let row_rect = |row: u32| {
                let y = rect.top() + HEAD + row as f32 * ROW;
                Rect::from_min_size(pos2(ui.clip_rect().left(), y), vec2(10.0, ROW))
            };
            if let Some(t) = playhead.filter(|_| self.view.follow) {
                ui.scroll_to_rect_animation(row_rect(t / rt), Some(Align::Center), style::ScrollAnimation::none());
            } else if std::mem::take(&mut self.view.trk_scroll) {
                let mut at = row_rect(self.view.trk.row).expand2(vec2(0.0, HEAD));
                if let Some(b) = blocks.iter().find(|b| b.id == self.view.track) {
                    let left = rect.left() + b.x + (self.view.trk.voice * b.chars()) as f32 * cw;
                    at.min.x = left - NUM;
                    at.max.x = left + b.chars() as f32 * cw;
                }
                ui.scroll_to_rect_animation(at, None, style::ScrollAnimation::none());
            }
        });
        self.inspector(ui);
    }

    fn scene_pattern<'a>(&self, t: &'a Track) -> Option<&'a Pattern> {
        t.pattern(*self.project().scene(self.view.scene)?.slots.get(&t.id)?)
    }

    /// Explains the field under the cursor in words.
    fn tracker_status(&mut self, ui: &mut Ui) {
        let c = self.view.trk;
        let Some(t) = self.track() else { return };
        let text = match (self.tracker_note_at(), c.field) {
            (None, 0) => {
                "Type notes on the lower two keyboard rows and Q to P. 1 enters a note-off, Delete clears.".to_string()
            }
            (None, _) => "Empty. Enter a note first; its other fields belong to it.".into(),
            (Some(n), 0) => {
                let rt = self.pattern().map_or(STEP, |p| p.step_ticks);
                let late =
                    if n.start % rt != 0 { format!(", {} ticks after the row", n.start % rt) } else { String::new() };
                format!("Note, {} ticks long{late}", n.len)
            }
            (Some(_), 1) if t.instrument.is_drum() => "Drum lane number".into(),
            (Some(_), 1) => "Instrument of this track (fixed)".into(),
            (Some(n), 2) => format!("Velocity {} of 127", n.vel),
            (Some(n), f) => match effects(&n, t).get((f - 3) / 2) {
                None => "Command: type a letter, then two digits. The Commands button lists them.".into(),
                Some((ch, arg, kind)) => {
                    let what = COMMANDS.iter().find(|x| x.0 == *ch).map_or("", |x| x.1);
                    match kind {
                        Fx::Lock(l) => {
                            let v = n.lock(*l).and_then(|v| Some(t.spec(*l)?.format(v))).unwrap_or_default();
                            format!("{ch}: {} locked at {v}", t.target_name(*l))
                        }
                        _ => format!("{ch}: {what} = {arg}"),
                    }
                }
            },
        };
        let hint = if c.pending.is_some() { " (one more digit)" } else { "" };
        ui.label(RichText::new(text + hint).color(DIM));
    }

    #[allow(clippy::too_many_arguments)]
    fn tracker_draw(
        &self,
        ui: &Ui,
        rect: Rect,
        blocks: &[Block],
        rows: u32,
        rt: u32,
        cw: f32,
        font: &FontId,
        playhead: Option<u32>,
        focus: bool,
    ) {
        let (p, clip) = (ui.painter(), ui.clip_rect());
        let (bar, beat) = (self.project().sig.bar_ticks(), self.project().sig.beat_ticks());
        let top = rect.top() + HEAD;
        let first = (((clip.top() - top) / ROW).floor().max(0.0) as u32).min(rows);
        let last = (((clip.bottom() - top) / ROW).ceil().max(0.0) as u32).min(rows);
        let y_of = |row: u32| top + row as f32 * ROW;
        let c = self.view.trk;
        for row in first..last {
            let t = row * rt;
            let fill = if playhead.is_some_and(|p| p / rt == row) {
                Color32::from_rgb(78, 60, 28)
            } else if t.is_multiple_of(bar) {
                Color32::from_rgb(38, 42, 51)
            } else if t.is_multiple_of(beat) {
                Color32::from_rgb(29, 32, 38)
            } else {
                BG
            };
            p.rect_filled(Rect::from_x_y_ranges(clip.x_range(), y_of(row)..=y_of(row) + ROW), 0.0, fill);
        }
        for b in blocks {
            let t = &self.project().tracks[b.ti];
            let x0 = rect.left() + b.x;
            let whole = Rect::from_min_size(pos2(x0, clip.top()), vec2(b.width(cw), clip.height()));
            if !clip.intersects(whole) {
                continue;
            }
            let color = rgb(t.color);
            let drum = t.instrument.is_drum();
            let pat = self.scene_pattern(t);
            let steps = pat.map_or(0, |p| p.len_ticks().div_ceil(rt));
            if steps < rows {
                let dead = Rect::from_min_max(pos2(x0, y_of(steps)), pos2(whole.right(), y_of(rows)));
                p.rect_filled(dead, 0.0, Color32::from_black_alpha(120));
            }
            let here = b.id == self.view.track;
            for v in 0..b.n {
                let vx = x0 + (v * b.chars()) as f32 * cw + 5.0;
                let notes: Vec<&Note> =
                    b.cols.get(v).zip(pat).map(|(c, p)| c.iter().map(|i| &p.notes[*i]).collect()).unwrap_or_default();
                for row in first..last.min(steps) {
                    let y = y_of(row) + ROW / 2.0;
                    let put = |at: usize, s: String, c: Color32| {
                        p.text(pos2(vx + at as f32 * cw, y), Align2::LEFT_CENTER, s, font.clone(), c);
                    };
                    if here && let Some((ar, av)) = c.anchor {
                        let inside = (ar.min(c.row)..=ar.max(c.row)).contains(&row)
                            && (av.min(c.voice)..=av.max(c.voice)).contains(&v);
                        if inside {
                            let w = (b.chars() - 1) as f32 * cw;
                            let sel = Rect::from_min_size(pos2(vx - 2.0, y_of(row)), vec2(w, ROW));
                            p.rect_filled(sel, 0.0, Color32::from_rgb(52, 66, 96));
                        }
                    }
                    if here && row == c.row && v == c.voice {
                        let (a, n) = field_span(c.field);
                        let at = Rect::from_min_size(
                            pos2(vx + a as f32 * cw - 1.0, y_of(row)),
                            vec2(n as f32 * cw + 2.0, ROW),
                        );
                        p.rect(
                            at,
                            1.0,
                            if focus { mix(BG, ACCENT, 0.45) } else { RAISED },
                            Stroke::new(1.0, ACCENT),
                            StrokeKind::Inside,
                        );
                    }
                    let note = notes.iter().find(|n| n.start / rt == row);
                    let faint = Color32::from_rgb(70, 76, 88);
                    match note {
                        Some(n) => {
                            let name = if drum {
                                // Notes can outlive their lane when the kit is replaced by a smaller one.
                                let l = t.instrument.lanes.get(n.pitch as usize).map_or("??", |l| &l.name);
                                let mut s: String =
                                    l.chars().filter(|c| c.is_alphanumeric() || *c == '?').take(3).collect();
                                s.make_ascii_uppercase();
                                s
                            } else {
                                cell_name(n.pitch)
                            };
                            let shade = if n.start % rt == 0 { color } else { mix(color, Color32::WHITE, 0.55) };
                            put(0, name, shade);
                            put(4, format!("{:02X}", if drum { n.pitch as usize + 1 } else { b.ti + 1 }), DIM);
                            put(7, format!("{:02X}", n.vel), TEXT);
                            let fx = effects(n, t);
                            for k in 0..b.fx {
                                match fx.get(k) {
                                    Some((c, a, kind)) => {
                                        let ink = if matches!(kind, Fx::Lock(_)) { LOCK } else { GOOD };
                                        put(FIXED + k * 4, format!("{c}{a:02X}"), ink);
                                    }
                                    None => put(FIXED + k * 4, "...".into(), faint),
                                }
                            }
                        }
                        None => {
                            let off = !drum
                                && notes.iter().any(|n| {
                                    n.end() < pat.map_or(0, Pattern::len_ticks) && n.end().div_ceil(rt) == row
                                });
                            put(0, if off { "OFF" } else { "---" }.into(), if off { TEXT } else { faint });
                            put(4, ".. ..".into(), faint);
                            for k in 0..b.fx {
                                put(FIXED + k * 4, "...".into(), faint);
                            }
                        }
                    }
                    if here
                        && row == c.row
                        && v == c.voice
                        && let Some(d) = c.pending
                    {
                        let (a, _) = field_span(c.field);
                        let at =
                            Rect::from_min_size(pos2(vx + a as f32 * cw - 1.0, y_of(row)), vec2(2.0 * cw + 2.0, ROW));
                        p.rect_filled(at, 1.0, mix(BG, ACCENT, 0.45));
                        put(a, format!("{d:X}_"), Color32::WHITE);
                    }
                }
            }
            p.vline(whole.right() - 1.0, clip.y_range(), Stroke::new(1.0, LINE));
        }
        // Row numbers and track names stay in view.
        let left = Rect::from_min_size(clip.min, vec2(NUM - 4.0, clip.height()));
        p.rect_filled(left, 0.0, PANEL);
        for row in first..last {
            let s = if self.prefs.hex_rows { format!("{row:02X}") } else { format!("{row:03}") };
            let ink = if (row * rt).is_multiple_of(beat) { TEXT } else { DIM };
            p.text(pos2(left.center().x, y_of(row) + ROW / 2.0), Align2::CENTER_CENTER, s, font.clone(), ink);
        }
        p.rect_filled(Rect::from_min_size(clip.min, vec2(clip.width(), HEAD - 2.0)), 0.0, PANEL);
        for b in blocks {
            let t = &self.project().tracks[b.ti];
            let area = Rect::from_min_size(pos2(rect.left() + b.x, clip.top()), vec2(b.width(cw) - 6.0, HEAD));
            let p = p.with_clip_rect(area.intersect(clip.with_min_x(left.right())));
            p.text(area.min + vec2(5.0, 9.0), Align2::LEFT_CENTER, &t.name, FontId::proportional(12.5), rgb(t.color));
            let sub = format!("{:02X} {}", b.ti + 1, t.instrument.preset);
            p.text(area.min + vec2(5.0, 23.0), Align2::LEFT_CENTER, sub, FontId::proportional(10.0), DIM);
        }
    }

    fn tracker_mouse(&mut self, ui: &Ui, r: &Response, rect: Rect, blocks: &[Block], cw: f32) {
        let pressed = ui.input(|i| i.pointer.primary_pressed()) && r.contains_pointer();
        if !(pressed || r.dragged_by(PointerButton::Primary)) {
            return;
        }
        let Some(p) = r.interact_pointer_pos().or(r.hover_pos()) else { return };
        if p.y < ui.clip_rect().top() + HEAD && pressed {
            return;
        }
        let row = ((p.y - rect.top() - HEAD) / ROW).max(0.0) as u32;
        let x = p.x - rect.left();
        let Some(b) = blocks.iter().rev().find(|b| x >= b.x).or(blocks.first()) else { return };
        if pressed {
            r.request_focus();
            self.select_track(b.id);
        } else if b.id != self.view.track {
            return;
        }
        let ch = ((x - b.x - 5.0) / cw).max(0.0) as usize;
        let voice = (ch / b.chars()).min(b.n - 1);
        let within = ch % b.chars();
        let field = (0..3 + b.fx * 2).rev().find(|f| within >= field_span(*f).0).unwrap_or(0);
        let shift = ui.input(|i| i.modifiers.shift);
        let c = &mut self.view.trk;
        let old = (c.row, c.voice);
        let to = (row, voice);
        if pressed {
            c.anchor = if shift { c.anchor.or(Some(old)) } else { None };
            c.field = field;
        } else if to != old {
            c.anchor = c.anchor.or(Some(old));
        }
        (c.row, c.voice) = to;
        c.pending = None;
        self.tracker_select();
    }

    /// Mirror the cursor or block in the selection the other editors share.
    fn tracker_select(&mut self) {
        let Some(p) = self.pattern() else { return };
        let (cols, rt, steps) = (self.track_columns(p), p.step_ticks, p.steps);
        let mut c = self.view.trk;
        c.row = c.row.min(steps - 1);
        c.voice = c.voice.min(cols.len());
        let (r1, v1) = c.anchor.unwrap_or((c.row, c.voice));
        let (rows, voices) = (c.row.min(r1)..=c.row.max(r1), c.voice.min(v1)..=c.voice.max(v1));
        let mut sel = vec![];
        for (_, col) in cols.iter().enumerate().filter(|(v, _)| voices.contains(v)) {
            sel.extend(col.iter().map(|i| &p.notes[*i]).filter(|n| rows.contains(&(n.start / rt))).map(|n| n.id));
        }
        self.view.trk = c;
        self.view.sel = sel;
        self.view.cursor.1 = *rows.start();
    }

    fn tracker_keys(&mut self, ui: &Ui, r: &Response, blocks: &[Block]) {
        own_arrows(ui, r);
        if !r.has_focus() {
            return;
        }
        let field = self.view.trk.field;
        self.view.entry = if field == 0 { Entry::TrackerNote } else { Entry::TrackerText };
        let Some((steps, beat)) =
            self.pattern().map(|p| (p.steps as i64, (self.project().sig.beat_ticks() / p.step_ticks).max(1) as i64))
        else {
            return;
        };
        let Some(bi) = blocks.iter().position(|b| b.id == self.view.track) else { return };
        let (mut dy, mut dx, mut home, mut end, mut off, mut shift) = (0i64, 0i32, false, false, false, false);
        let mut typed = String::new();
        ui.input_mut(|i| {
            for (m, s) in [(Modifiers::NONE, false), (Modifiers::SHIFT, true)] {
                let mut key = |k| {
                    let hit = i.modifiers.matches_exact(m) && i.consume_key(m, k);
                    shift |= hit && s;
                    hit
                };
                dy += key(Key::ArrowDown) as i64 - key(Key::ArrowUp) as i64;
                dx += key(Key::ArrowRight) as i32 - key(Key::ArrowLeft) as i32;
                home |= key(Key::Home);
                end |= key(Key::End);
            }
            if i.modifiers.command {
                return;
            }
            if field == 0 {
                off = i.consume_key(Modifiers::NONE, Key::Num1);
            } else {
                typed = i
                    .events
                    .iter()
                    .filter_map(|e| if let Event::Text(t) = e { Some(t.as_str()) } else { None })
                    .collect();
            }
        });
        let before = self.view.trk;
        let c = &mut self.view.trk;
        if dy != 0 || home || end || dx != 0 {
            c.pending = None;
            c.anchor = if shift { c.anchor.or(Some((c.row, c.voice))) } else { None };
        }
        c.row = (c.row as i64 + dy).rem_euclid(steps) as u32;
        if home {
            c.row = 0;
        }
        if end {
            c.row = steps as u32 - 1;
        }
        let _ = beat;
        let fields = 3 + blocks[bi].fx * 2;
        let mut go = None;
        if shift {
            c.voice = (c.voice as i32 + dx).clamp(0, blocks[bi].n as i32 - 1) as usize;
        } else if dx > 0 {
            c.field += 1;
            if c.field >= fields {
                c.field = 0;
                c.voice += 1;
                if c.voice >= blocks[bi].n {
                    c.voice = 0;
                    go = Some((bi + 1) % blocks.len());
                }
            }
        } else if dx < 0 {
            if c.field > 0 {
                c.field -= 1;
            } else if c.voice > 0 {
                c.voice -= 1;
                c.field = fields - 1;
            } else {
                go = Some((bi + blocks.len() - 1) % blocks.len());
            }
        }
        if let Some(g) = go {
            let b = &blocks[g];
            self.select_track(b.id);
            if dx < 0 {
                self.view.trk.voice = b.n - 1;
                self.view.trk.field = 2 + b.fx * 2;
            }
        }
        if off {
            self.tracker_off();
        }
        for ch in typed.chars() {
            let f = self.view.trk.field;
            let is_letter_field = f >= 3 && f % 2 == 1;
            match ch.to_digit(16) {
                _ if is_letter_field => self.tracker_letter(ch.to_ascii_uppercase()),
                Some(d) => self.tracker_digit(d as u8),
                None if ch == ' ' => {}
                None => self.fail("Digits are 0 to 9 and A to F."),
            }
        }
        if self.view.trk != before {
            self.view.trk_scroll = true;
        }
        self.tracker_select();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn note_cells_are_three_characters() {
        for (p, n) in [(0, "C--"), (1, "C#-"), (12, "C-0"), (24, "C-1"), (60, "C-4"), (61, "C#4"), (127, "G-9")] {
            assert_eq!(cell_name(p), n);
        }
    }

    #[test]
    fn every_command_works_somewhere_and_round_trips() {
        let mut p = Project::empty();
        for k in InstrumentKind::ALL {
            p.add_track("t", Instrument::new(k));
        }
        for (c, ..) in COMMANDS.iter().filter(|c| c.0 != '*') {
            let mut worked = false;
            for t in &p.tracks {
                let mut n = Note::new(0, STEP, 3);
                if let Ok(kind) = apply(&mut n, t, *c, 1, None) {
                    worked = true;
                    // Ratchet 1 is the neutral value and shows no command.
                    if *c != 'R' {
                        assert_eq!(effects(&n, t), [(*c, 1, kind)], "{c}");
                    }
                    remove(&mut n, kind);
                    assert_eq!(n, Note::new(0, STEP, 3), "{c} is removed cleanly");
                }
            }
            assert!(worked, "{c} never applies");
        }
        let mut n = Note::new(0, STEP, 3);
        assert!(apply(&mut n, &p.tracks[0], 'Z', 1, None).is_err());
        assert!(apply(&mut n, &p.tracks[0], 'P', 101, None).is_err());
        assert_eq!(n, Note::new(0, STEP, 3));
    }

    #[test]
    fn lock_arguments_survive_a_round_trip() {
        let mut p = Project::empty();
        p.add_track("t", Instrument::new(InstrumentKind::Poly));
        for a in 0..=255u8 {
            let mut n = Note::new(0, STEP, 60);
            apply(&mut n, &p.tracks[0], 'F', a, None).expect("cutoff");
            assert_eq!(effects(&n, &p.tracks[0])[0].1, a);
        }
    }

    #[test]
    fn columns_never_overlap() {
        let mut p = Pattern::new(PatternId(1), "A", 16);
        let mut rng = Rng::new(9);
        for i in 0..200u64 {
            let mut n =
                Note::new((rng.unit() * 3800.0) as u32, 1 + (rng.unit() * 900.0) as u32, (rng.unit() * 127.0) as u8);
            n.id = NoteId(i + 1);
            p.notes.push(n);
        }
        p.sort();
        for drum in [false, true] {
            let cols = columns(&p, drum, STEP);
            assert_eq!(cols.iter().map(Vec::len).sum::<usize>(), 200, "every note is shown");
            for w in cols.iter().flat_map(|c| c.windows(2)) {
                let (a, b) = (&p.notes[w[0]], &p.notes[w[1]]);
                assert!(a.start / STEP < b.start / STEP && (drum || a.end() <= b.start));
            }
        }
    }
}
