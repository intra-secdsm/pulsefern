//! Hardware-style controls. Each returns the new value when the user changes it.
use crate::theme::*;
use egui::*;
use pf_model::{Curve, ParamSpec};
use std::f32::consts::PI;

/// Extra marks around a knob.
#[derive(Clone, Copy, Default)]
pub struct KnobMark {
    /// Value held by a step lock on the selected notes.
    pub lock: Option<f32>,
    pub automated: bool,
    /// Moved by a route of the modulation matrix.
    pub modulated: bool,
    /// Where performance macros currently put it.
    pub moved: Option<f32>,
    /// Show the value where the name would be, which stands elsewhere.
    pub named: bool,
}

pub struct KnobResult {
    pub changed: Option<f32>,
    pub response: Response,
}

fn arc(c: Pos2, r: f32, from: f32, to: f32) -> Vec<Pos2> {
    let a = |t: f32| PI * (0.75 + 1.5 * t);
    let n = ((to - from).abs() * 40.0).ceil().max(1.0) as usize;
    (0..=n)
        .map(|i| {
            let t = a(from + (to - from) * i as f32 / n as f32);
            c + r * vec2(t.cos(), t.sin())
        })
        .collect()
}

/// A parameter's name without what the title of its group already says.
fn short(spec: &ParamSpec) -> String {
    let n = spec.name;
    let numbered = ["Op ", "Route "].iter().find_map(|p| n.strip_prefix(p)?.get(2..));
    let n = numbered.or_else(|| n.strip_prefix("Mod LFO ")).or_else(|| n.strip_prefix("Mod ")).unwrap_or(n);
    let mut c = n.chars();
    c.next().map_or(String::new(), |a| a.to_uppercase().chain(c).collect())
}

/// Rotary control: drag vertically, Shift for fine steps, wheel or arrow keys
/// to nudge, double-click to reset, right-click for typed entry.
pub fn knob(ui: &mut Ui, spec: &ParamSpec, value: f32, color: Color32, mark: KnobMark) -> KnobResult {
    let size = vec2(58.0, 68.0);
    let (rect, r) = ui.allocate_exact_size(size, Sense::click_and_drag().union(Sense::focusable_noninteractive()));
    let shown = mark.lock.unwrap_or(value);
    let mut norm = spec.to_norm(shown);
    let mut changed = None;

    let steps = if spec.curve == Curve::Stepped { spec.max - spec.min } else { 0.0 };
    // Dragging works on a remembered fine position so that stepped values move evenly.
    let fine = ui.input(|i| i.modifiers.shift);
    if r.drag_started() {
        ui.data_mut(|d| d.insert_temp(r.id, norm));
    }
    if r.dragged() {
        let mut at: f32 = ui.data(|d| d.get_temp(r.id)).unwrap_or(norm);
        let m = r.drag_motion();
        at = (at + (m.x * 0.4 - m.y) * if fine { 0.0008 } else { 0.006 }).clamp(0.0, 1.0);
        ui.data_mut(|d| d.insert_temp(r.id, at));
        changed = Some(spec.from_norm(at));
        ui.ctx().set_cursor_icon(CursorIcon::ResizeVertical);
    }
    let mut nudge = 0.0;
    if r.hovered() {
        let s = ui.input_mut(|i| std::mem::take(&mut i.smooth_scroll_delta.y));
        if s != 0.0 {
            let acc: f32 = ui.data(|d| d.get_temp(r.id.with("wheel"))).unwrap_or(0.0) + s;
            let unit = 25.0;
            nudge = (acc / unit).trunc();
            ui.data_mut(|d| d.insert_temp(r.id.with("wheel"), acc - nudge * unit));
        }
    }
    if r.has_focus() {
        ui.input_mut(|i| {
            for (k, d) in [(Key::ArrowUp, 1.0), (Key::ArrowDown, -1.0)] {
                if i.consume_key(Modifiers::NONE, k) || i.consume_key(Modifiers::SHIFT, k) {
                    nudge += d;
                }
            }
        });
    }
    if nudge != 0.0 {
        let by = if steps > 0.0 { nudge / steps } else { nudge * if fine { 0.002 } else { 0.02 } };
        changed = Some(spec.from_norm(norm + by));
    }
    if r.double_clicked() {
        changed = Some(spec.default);
    }
    if r.clicked() {
        r.request_focus();
    }
    if let Some(v) = changed {
        norm = spec.to_norm(v);
    }

    let p = ui.painter();
    let c = pos2(rect.center().x, rect.top() + 24.0);
    let hot = r.hovered() || r.dragged() || r.has_focus();
    p.add(Shape::line(arc(c, 18.0, 0.0, 1.0), Stroke::new(3.0, WELL)));
    let origin = if spec.min < 0.0 && spec.max > 0.0 { spec.to_norm(0.0) } else { 0.0 };
    let tint = if mark.lock.is_some() { LOCK } else { color };
    if (norm - origin).abs() > 0.001 {
        p.add(Shape::line(arc(c, 18.0, origin, norm), Stroke::new(3.0, tint)));
    }
    p.circle(c, 13.5, if hot { Color32::from_rgb(66, 72, 84) } else { RAISED }, Stroke::new(1.0, LINE));
    let a = PI * (0.75 + 1.5 * norm);
    let dir = vec2(a.cos(), a.sin());
    p.line_segment([c + dir * 5.0, c + dir * 12.0], Stroke::new(2.0, TEXT));
    if mark.automated {
        p.circle_filled(pos2(rect.right() - 7.0, rect.top() + 6.0), 3.0, ACCENT);
    }
    if mark.modulated {
        p.circle_filled(pos2(rect.left() + 7.0, rect.top() + 6.0), 3.0, GOOD);
    }
    if let Some(m) = mark.moved {
        // A second pointer outside the ring: the knob as the macro has it.
        let a = PI * (0.75 + 1.5 * spec.to_norm(m));
        let dir = vec2(a.cos(), a.sin());
        p.line_segment([c + dir * 16.0, c + dir * 23.0], Stroke::new(3.0, MACRO));
    }
    if r.has_focus() {
        p.rect_stroke(rect, 4.0, Stroke::new(1.0, ACCENT), StrokeKind::Inside);
    }
    let text = if hot || mark.named { spec.format(changed.unwrap_or(shown)) } else { short(spec) };
    let g = p.layout(text, FontId::proportional(10.5), if hot { TEXT } else { DIM }, size.x);
    let g_pos = pos2(c.x - g.size().x * 0.5, rect.top() + 45.0);
    p.with_clip_rect(rect.expand(2.0)).galley(g_pos, g, TEXT);

    let val = spec.format(shown);
    r.widget_info(|| WidgetInfo::slider(true, shown as f64, format!("{} {}", spec.name, val)));
    let help = format!("{}: {}\nRange {} to {}", spec.name, val, spec.format(spec.min), spec.format(spec.max));
    let response = if r.dragged() { r } else { r.on_hover_text(help) };
    KnobResult { changed, response }
}

/// Choice between named options, used for stepped parameters with labels.
pub fn choice(ui: &mut Ui, spec: &ParamSpec, value: f32, mark: KnobMark) -> KnobResult {
    let shown = mark.lock.unwrap_or(value);
    let mut changed = None;
    let longest = spec.labels.iter().map(|l| l.len()).max().unwrap_or(0);
    let width = if longest > 11 { 142.0 } else { 92.0 };
    let r = ui
        .allocate_ui_with_layout(vec2(width, 68.0), Layout::top_down(Align::Min), |ui| {
            ui.set_min_size(vec2(width, 68.0));
            ui.add_space(8.0);
            let ink = match (mark.lock, mark.moved) {
                (Some(_), _) => LOCK,
                (_, Some(_)) => MACRO,
                _ => DIM,
            };
            ui.label(RichText::new(short(spec)).size(10.5).color(ink));
            if spec.labels.len() == 2 {
                let on = shown >= 0.5;
                let b = ui.selectable_label(on, spec.labels[usize::from(on)]);
                if b.clicked() {
                    changed = Some(if on { 0.0 } else { 1.0 });
                }
                b
            } else {
                ComboBox::from_id_salt((ui.scope_id(), spec.key))
                    .width(width - 8.0)
                    .selected_text(spec.format(shown))
                    .show_ui(ui, |ui| {
                        for (i, l) in spec.labels.iter().enumerate() {
                            if ui.selectable_label(shown as usize == i, *l).clicked() {
                                changed = Some(i as f32);
                            }
                        }
                    })
                    .response
            }
        })
        .inner;
    if spec.labels.len() != 2 {
        let val = spec.format(shown);
        r.widget_info(|| {
            let mut i = WidgetInfo::labeled(Role::ComboBox, true, spec.name);
            i.current_text_value = Some(val.clone());
            i
        });
    }
    KnobResult { changed, response: r }
}

/// Position of a level on a meter that spans -60..+6 dB.
fn meter_pos(v: f32) -> f32 {
    ((20.0 * v.max(1e-6).log10() + 60.0) / 66.0).clamp(0.0, 1.0)
}

pub fn meter(ui: &Ui, rect: Rect, (l, r): (f32, f32), vertical: bool) {
    let p = ui.painter();
    p.rect_filled(rect, 1.0, WELL);
    let half = if vertical { rect.width() } else { rect.height() } * 0.5;
    for (i, v) in [l, r].into_iter().enumerate() {
        let full = meter_pos(v);
        for (from, to, c) in [(0.0, 0.73, GOOD), (0.73, 0.909, WARN), (0.909, 1.0, BAD)] {
            if full > from {
                let to = f32::min(to, full);
                let o = i as f32 * half;
                let bar = if vertical {
                    Rect::from_x_y_ranges(
                        rect.left() + o + 0.5..=rect.left() + o + half - 0.5,
                        rect.bottom() - rect.height() * to..=rect.bottom() - rect.height() * from,
                    )
                } else {
                    Rect::from_x_y_ranges(
                        rect.left() + rect.width() * from..=rect.left() + rect.width() * to,
                        rect.top() + o + 0.5..=rect.top() + o + half - 0.5,
                    )
                };
                p.rect_filled(bar, 0.0, c);
            }
        }
    }
}

/// Vertical fader with a meter beside it.
pub fn fader(ui: &mut Ui, spec: &ParamSpec, value: f32, level: (f32, f32), height: f32) -> KnobResult {
    let (rect, r) = ui.allocate_exact_size(vec2(44.0, height), Sense::click_and_drag());
    let track = Rect::from_min_size(rect.min + vec2(12.0, 8.0), vec2(4.0, height - 16.0));
    let mut changed = None;
    // Square-law travel gives the useful range near 0 dB more room.
    let to_y = |v: f32| track.bottom() - spec.to_norm(v).powi(2) * track.height();
    let fine = ui.input(|i| i.modifiers.shift);
    if r.drag_started() {
        ui.data_mut(|d| d.insert_temp(r.id, spec.to_norm(value).powi(2)));
    }
    if r.dragged() {
        let mut t: f32 = ui.data(|d| d.get_temp(r.id)).unwrap_or(0.0);
        t = (t - r.drag_motion().y / track.height() * if fine { 0.15 } else { 1.0 }).clamp(0.0, 1.0);
        ui.data_mut(|d| d.insert_temp(r.id, t));
        changed = Some(spec.from_norm(t.sqrt()));
    }
    if r.hovered() {
        let s = ui.input_mut(|i| std::mem::take(&mut i.smooth_scroll_delta.y));
        if s != 0.0 {
            changed = Some(spec.sanitize(value + s * 0.02));
        }
    }
    if r.double_clicked() {
        changed = Some(spec.default);
    }
    let v = changed.unwrap_or(value);
    let p = ui.painter();
    p.rect_filled(track, 2.0, WELL);
    p.hline(track.left() - 5.0..=track.right() + 5.0, to_y(0.0), Stroke::new(1.0, LINE));
    let cap = Rect::from_center_size(pos2(track.center().x, to_y(v)), vec2(22.0, 13.0));
    p.rect(cap, 3.0, if r.hovered() { DIM } else { RAISED }, Stroke::new(1.0, LINE), StrokeKind::Inside);
    p.hline(cap.x_range().shrink(4.0), cap.center().y, Stroke::new(1.5, TEXT));
    let m = Rect::from_min_size(pos2(rect.right() - 14.0, track.top()), vec2(11.0, track.height()));
    meter(ui, m, level, true);
    r.widget_info(|| WidgetInfo::slider(true, v as f64, format!("{} {}", spec.name, spec.format(v))));
    let text = format!("{}: {}", spec.name, spec.format(v));
    let response = if r.dragged() {
        r.show_tooltip_text(text);
        r
    } else {
        r.on_hover_text(text)
    };
    KnobResult { changed, response }
}

/// Small lit button such as mute or solo.
pub fn lamp(ui: &mut Ui, text: &str, on: bool, color: Color32, tip: &str) -> Response {
    let w = ui.painter().layout_no_wrap(text.into(), FontId::proportional(11.5), TEXT).size().x;
    let (rect, r) = ui.allocate_exact_size(vec2(f32::max(22.0, w + 12.0), 20.0), Sense::click());
    let fill = if on {
        color
    } else if r.hovered() {
        Color32::from_rgb(58, 63, 74)
    } else {
        RAISED
    };
    ui.painter().rect(rect, 3.0, fill, Stroke::new(1.0, if r.has_focus() { ACCENT } else { LINE }), StrokeKind::Inside);
    let ink = if on { WELL } else { DIM };
    ui.painter().text(rect.center(), Align2::CENTER_CENTER, text, FontId::proportional(11.5), ink);
    r.widget_info(|| WidgetInfo::selected(Role::Button, true, on, tip));
    r.on_hover_text(tip)
}

/// Drop-down list with a name for screen readers and a tooltip.
pub fn combo(ui: &mut Ui, name: &str, width: f32, text: impl Into<WidgetText>, add: impl FnOnce(&mut Ui)) -> Response {
    let text: WidgetText = text.into();
    let value = text.text().to_owned();
    let r = ComboBox::from_id_salt(name).width(width).height(420.0).selected_text(text).show_ui(ui, add).response;
    r.widget_info(|| {
        let mut i = WidgetInfo::labeled(Role::ComboBox, true, name);
        i.current_text_value = Some(value.clone());
        i
    });
    r.on_hover_text(name)
}

/// Places boxes left to right and starts a new row when one does not fit.
/// egui's own wrapping only works for single widgets. Widths come from the
/// previous frame, so the first frame after a change may be laid out wrongly
/// and is drawn again at once.
pub struct Flow {
    /// Several flows can follow each other in one panel.
    id: Id,
    origin: Pos2,
    width: f32,
    at: Vec2,
    row: f32,
    used: f32,
    n: usize,
}

impl Flow {
    pub fn show(ui: &mut Ui, add: impl FnOnce(&mut Ui, &mut Flow)) {
        let mut f = Flow {
            id: ui.next_auto_id(),
            origin: ui.cursor().min,
            width: ui.available_width(),
            at: Vec2::ZERO,
            row: 0.0,
            used: 0.0,
            n: 0,
        };
        add(ui, &mut f);
        ui.allocate_rect(Rect::from_min_size(f.origin, vec2(f.used, f.at.y + f.row)), Sense::hover());
    }
    pub fn item(&mut self, ui: &mut Ui, add: impl FnOnce(&mut Ui)) {
        const GAP: f32 = 6.0;
        let key = self.id.with(("flow", self.n));
        self.n += 1;
        let known: Option<Vec2> = ui.data(|d| d.get_temp(key));
        if self.at.x > 0.0 && self.at.x + known.map_or(0.0, |s| s.x) > self.width {
            self.at = vec2(0.0, self.at.y + self.row + GAP);
            self.row = 0.0;
        }
        let max = Rect::from_min_size(self.origin + self.at, vec2(self.width, 2_000.0));
        let mut child = ui.new_child(UiBuilder::new().max_rect(max).layout(Layout::top_down(Align::Min)).id_salt(key));
        add(&mut child);
        let size = child.min_rect().size();
        if known != Some(size) {
            ui.data_mut(|d| d.insert_temp(key, size));
            ui.ctx().request_repaint();
        }
        self.at.x += size.x + GAP;
        self.row = f32::max(self.row, size.y);
        self.used = f32::max(self.used, f32::min(self.at.x, self.width));
    }
}
