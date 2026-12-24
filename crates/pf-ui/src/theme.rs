use egui::*;

pub const BG: Color32 = Color32::from_rgb(19, 21, 25);
pub const PANEL: Color32 = Color32::from_rgb(28, 31, 37);
pub const RAISED: Color32 = Color32::from_rgb(40, 44, 52);
pub const WELL: Color32 = Color32::from_rgb(13, 15, 18);
pub const LINE: Color32 = Color32::from_rgb(56, 61, 71);
pub const TEXT: Color32 = Color32::from_rgb(222, 226, 232);
pub const DIM: Color32 = Color32::from_rgb(148, 156, 168);
pub const ACCENT: Color32 = Color32::from_rgb(255, 176, 59);
pub const GOOD: Color32 = Color32::from_rgb(96, 211, 132);
pub const WARN: Color32 = Color32::from_rgb(255, 199, 64);
pub const BAD: Color32 = Color32::from_rgb(255, 92, 92);
pub const MACRO: Color32 = Color32::from_rgb(110, 190, 255);
pub const LOCK: Color32 = Color32::from_rgb(255, 120, 200);

pub fn rgb(c: [u8; 3]) -> Color32 {
    Color32::from_rgb(c[0], c[1], c[2])
}
/// Mix two colours; `t` = 1 gives `b`.
pub fn mix(a: Color32, b: Color32, t: f32) -> Color32 {
    a.lerp_to_gamma(b, t.clamp(0.0, 1.0))
}

pub fn install(ctx: &Context) {
    ctx.set_theme(Theme::Dark);
    let mut v = Visuals::dark();
    v.panel_fill = PANEL;
    v.window_fill = PANEL;
    v.extreme_bg_color = WELL;
    v.faint_bg_color = Color32::from_rgb(33, 36, 43);
    v.override_text_color = Some(TEXT);
    v.selection.bg_fill = Color32::from_rgb(120, 82, 24);
    v.selection.stroke = Stroke::new(1.0, ACCENT);
    v.window_stroke = Stroke::new(1.0, LINE);
    let r = CornerRadius::same(4);
    for w in [&mut v.widgets.inactive, &mut v.widgets.hovered, &mut v.widgets.active, &mut v.widgets.open] {
        w.corner_radius = r;
    }
    v.widgets.noninteractive.bg_stroke = Stroke::new(1.0, LINE);
    v.widgets.inactive.weak_bg_fill = RAISED;
    v.widgets.inactive.bg_fill = RAISED;
    v.widgets.hovered.weak_bg_fill = Color32::from_rgb(54, 59, 69);
    v.widgets.hovered.bg_stroke = Stroke::new(1.0, DIM);
    v.widgets.active.weak_bg_fill = Color32::from_rgb(70, 76, 88);
    ctx.set_visuals_of(Theme::Dark, v);
    ctx.all_styles_mut(|s| {
        s.spacing.item_spacing = vec2(6.0, 5.0);
        s.spacing.button_padding = vec2(8.0, 4.0);
        s.spacing.interact_size.y = 24.0;
        s.interaction.tooltip_delay = 0.45;
        for (style, size) in [
            (TextStyle::Small, 11.0),
            (TextStyle::Body, 13.0),
            (TextStyle::Button, 13.0),
            (TextStyle::Monospace, 12.5),
            (TextStyle::Heading, 18.0),
        ] {
            if let Some(f) = s.text_styles.get_mut(&style) {
                f.size = size;
            }
        }
    });
}

pub fn small() -> FontId {
    FontId::proportional(11.0)
}
