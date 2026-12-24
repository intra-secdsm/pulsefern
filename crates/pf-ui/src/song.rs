//! Song arrangement: sections in order, each playing a scene.
use crate::app::*;
use crate::theme::*;
use crate::widgets::*;
use egui::*;
use pf_engine::Command;
use pf_model::*;

const LEFT: f32 = 112.0;

impl App {
    pub fn section_start(&self, i: usize) -> u32 {
        self.project().song[..i].iter().map(|s| s.bars * s.repeats).sum()
    }
    pub fn add_section(&mut self, scene: SceneId, kind: SectionKind) {
        let after = self.section_index().map_or(self.project().song.len(), |i| i + 1);
        let id = self.doc.edit("Add section", |p| {
            if p.song.len() >= MAX_SECTIONS {
                return None;
            }
            let (id, bars) = (SectionId(p.fresh()), p.scene_bars(scene).max(4));
            p.song.insert(after, Section { id, scene, kind, bars, repeats: 1 });
            Some(id)
        });
        match id {
            Some(_) => self.view.section = id,
            None => self.fail(format!("A song can have at most {MAX_SECTIONS} sections.")),
        }
    }
    pub fn section_index(&self) -> Option<usize> {
        let id = self.view.section?;
        self.project().song.iter().position(|s| s.id == id)
    }
    fn move_section(&mut self, from: usize, to: usize) {
        self.doc.edit("Reorder song", |p| {
            let s = p.song.remove(from);
            p.song.insert(to.min(p.song.len()), s);
        });
    }
    fn set_loop(&mut self, range: Option<(u64, u64)>) {
        self.audio.looped = range;
        self.audio.send(Command::Loop(range));
    }

    pub fn song(&mut self, ui: &mut Ui) {
        let bar = self.project().sig.bar_ticks() as u64;
        ui.horizontal(|ui| {
            ui.menu_button("+ Add section", |ui| {
                let scenes: Vec<(SceneId, String)> =
                    self.project().scenes.iter().map(|s| (s.id, s.name.clone())).collect();
                for (id, name) in scenes {
                    if ui.button(name).clicked() {
                        self.add_section(id, SectionKind::Main);
                        ui.close();
                    }
                }
            });
            if ui.button("From all scenes").on_hover_text("Append every scene once, in order").clicked() {
                let scenes: Vec<SceneId> = self.project().scenes.iter().map(|s| s.id).collect();
                self.doc.edit("Arrange scenes", |p| {
                    for s in scenes {
                        if p.song.len() < MAX_SECTIONS {
                            let (id, bars) = (SectionId(p.fresh()), p.scene_bars(s).max(4));
                            p.song.push(Section { id, scene: s, kind: SectionKind::Main, bars, repeats: 1 });
                        }
                    }
                });
            }
            ui.separator();
            let bars = self.project().song_bars();
            let secs = pf_engine::music_frames(self.project(), &pf_engine::RenderOptions::default()) / 48_000;
            if bars > 0 {
                ui.label(RichText::new(format!("{bars} bars, {}:{:02}", secs / 60, secs % 60)).color(DIM));
            }
            if self.audio.looped.is_some() && ui.button(RichText::new("Stop looping").color(ACCENT)).clicked() {
                self.set_loop(None);
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| self.tempo_marks(ui));
        });
        if self.project().song.is_empty() {
            ui.vertical_centered(|ui| {
                ui.add_space(50.0);
                ui.label("The song is empty. Add sections to play scenes one after another.");
                ui.label(RichText::new("Each section plays one scene for a number of bars.").color(DIM));
            });
            return;
        }

        let total = self.project().song_bars();
        let avail = ui.available_size();
        let ppb = f32::max((avail.x - LEFT - 12.0) / total as f32, 5.0) * self.view.song_zoom;
        let tracks: Vec<(TrackId, String, [u8; 3])> =
            self.project().tracks.iter().map(|t| (t.id, t.name.clone(), t.color)).collect();
        let song = self.project().song.clone();
        let chosen = self.section_index();
        let playing = self.audio.song_mode() && self.audio.playing();
        let at = self.audio.tick() as f32 / bar as f32;
        ScrollArea::both().id_salt("song").auto_shrink(false).max_height(f32::max(avail.y - 74.0, 60.0)).show(
            ui,
            |ui| {
                let height = 20.0 + 56.0 + tracks.len() as f32 * 22.0;
                let (rect, _) = ui.allocate_exact_size(vec2(LEFT + ppb * total as f32 + 8.0, height), Sense::hover());
                let (p, clip) = (ui.painter().clone(), ui.clip_rect());
                let x0 = rect.left() + LEFT;
                let x_of = |bars: f32| x0 + bars * ppb;

                let ruler = Rect::from_min_size(pos2(x0, rect.top()), vec2(ppb * total as f32, 18.0));
                let rr = ui.interact(ruler, ui.scope_id().with("ruler"), Sense::click());
                rr.widget_info(|| WidgetInfo::labeled(Role::Button, true, "Play the song from a bar"));
                p.rect_filled(ruler, 2.0, WELL);
                let every = [1, 2, 4, 8, 16, 32, 64].into_iter().find(|n| *n as f32 * ppb > 28.0).unwrap_or(64);
                for b in (0..total).step_by(every) {
                    p.vline(x_of(b as f32), ruler.y_range(), Stroke::new(1.0, LINE));
                    p.text(
                        pos2(x_of(b as f32) + 3.0, ruler.center().y),
                        Align2::LEFT_CENTER,
                        (b + 1).to_string(),
                        small(),
                        DIM,
                    );
                }
                for m in &self.project().tempo_marks {
                    p.circle_filled(pos2(x_of(m.bar as f32), ruler.bottom() - 4.0), 4.0, LOCK);
                }
                if let Some((a, b)) = self.audio.looped {
                    let r = Rect::from_x_y_ranges(
                        x_of(a as f32 / bar as f32)..=x_of(b as f32 / bar as f32),
                        ruler.y_range(),
                    );
                    p.rect_filled(r, 0.0, ACCENT.gamma_multiply(0.3));
                }
                if rr.clicked()
                    && let Some(pos) = rr.interact_pointer_pos()
                {
                    let b = ((pos.x - x0) / ppb).max(0.0) as u64;
                    self.set_song_mode(true);
                    self.play(b * bar);
                }
                rr.on_hover_text("Click a bar to play the song from there");

                let mut start = 0u32;
                for (i, s) in song.iter().enumerate() {
                    let bars = s.bars * s.repeats;
                    let block = Rect::from_min_size(
                        pos2(x_of(start as f32), rect.top() + 20.0),
                        vec2(bars as f32 * ppb - 2.0, 52.0),
                    );
                    let r = ui.interact(block, ui.scope_id().with(("section", s.id.0)), Sense::click_and_drag());
                    let scene = self.project().scene(s.scene).cloned();
                    let name = scene.as_ref().map_or(String::new(), |s| s.name.clone());
                    r.widget_info(|| WidgetInfo::labeled(Role::Button, true, format!("Section {}: {name}", i + 1)));
                    let hue = rgb(TRACK_COLORS[s.kind as usize % TRACK_COLORS.len()]);
                    let on = chosen == Some(i);
                    p.rect(
                        block,
                        4.0,
                        mix(PANEL, hue, if on { 0.55 } else { 0.3 }),
                        Stroke::new(if on { 2.0 } else { 1.0 }, if on { Color32::WHITE } else { LINE }),
                        StrokeKind::Inside,
                    );
                    let inner = p.with_clip_rect(block.shrink(3.0).intersect(clip));
                    inner.text(
                        block.min + vec2(6.0, 12.0),
                        Align2::LEFT_CENTER,
                        &name,
                        FontId::proportional(13.0),
                        TEXT,
                    );
                    let sub = if s.repeats > 1 {
                        format!("{} x {} bars", s.repeats, s.bars)
                    } else {
                        format!("{} bars", s.bars)
                    };
                    inner.text(block.min + vec2(6.0, 27.0), Align2::LEFT_CENTER, s.kind.name(), small(), DIM);
                    inner.text(block.min + vec2(6.0, 41.0), Align2::LEFT_CENTER, sub, small(), DIM);
                    for k in 1..s.repeats {
                        p.vline(
                            block.left() + (k * s.bars) as f32 * ppb,
                            block.bottom() - 8.0..=block.bottom(),
                            Stroke::new(1.0, TEXT),
                        );
                    }
                    if r.clicked() || r.drag_started() {
                        self.view.section = Some(s.id);
                        self.view.scene = s.scene;
                        self.view.sel.clear();
                    }
                    if r.double_clicked() {
                        self.set_song_mode(true);
                        self.play(start as u64 * bar);
                    }
                    r.dnd_set_drag_payload(i);
                    if r.dnd_hover_payload::<usize>().is_some() {
                        p.vline(block.left() - 1.0, block.y_range(), Stroke::new(3.0, ACCENT));
                    }
                    if let Some(from) = r.dnd_release_payload::<usize>()
                        && *from != i
                    {
                        self.move_section(*from, i);
                    }
                    for (row, (tid, _, color)) in tracks.iter().enumerate() {
                        let cell = Rect::from_min_size(
                            pos2(block.left(), rect.top() + 76.0 + row as f32 * 22.0),
                            vec2(block.width(), 20.0),
                        );
                        let pat = scene
                            .as_ref()
                            .and_then(|s| s.slots.get(tid))
                            .and_then(|x| self.project().track(*tid)?.pattern(*x));
                        let Some(pat) = pat.cloned() else { continue };
                        let empty = pat.notes.iter().all(|n| n.start >= pat.len_ticks());
                        p.rect_filled(cell, 3.0, mix(BG, rgb(*color), if empty { 0.12 } else { 0.5 }));
                        let cp = p.with_clip_rect(cell.intersect(clip));
                        cp.text(cell.left_center() + vec2(5.0, 0.0), Align2::LEFT_CENTER, &pat.name, small(), TEXT);
                        let c = ui.interact(cell, ui.scope_id().with(("cell", s.id.0, tid.0)), Sense::click());
                        c.widget_info(|| {
                            WidgetInfo::labeled(Role::Button, true, format!("Edit {} in section {}", pat.name, i + 1))
                        });
                        if c.on_hover_text("Click to edit this pattern").clicked() {
                            self.view.scene = s.scene;
                            self.view.section = Some(s.id);
                            self.select_track(*tid);
                            self.view.editor = Editor::Roll;
                        }
                    }
                    start += bars;
                }
                let label = Rect::from_min_size(pos2(clip.left(), clip.top()), vec2(LEFT - 6.0, clip.height()));
                p.rect_filled(label, 0.0, BG);
                for (row, (_, name, color)) in tracks.iter().enumerate() {
                    let y = rect.top() + 86.0 + row as f32 * 22.0;
                    p.with_clip_rect(label).text(
                        pos2(label.left() + 4.0, y),
                        Align2::LEFT_CENTER,
                        name,
                        small(),
                        rgb(*color),
                    );
                }
                if playing {
                    let x = x_of(at);
                    p.vline(x, rect.y_range(), Stroke::new(2.0, ACCENT));
                    if self.view.follow && !clip.shrink(20.0).x_range().contains(x) {
                        let to = Rect::from_min_size(pos2(x, clip.top()), vec2(1.0, 1.0));
                        ui.scroll_to_rect_animation(to, Some(Align::Center), style::ScrollAnimation::none());
                    }
                }
            },
        );
        self.section_bar(ui, bar);
    }

    fn section_bar(&mut self, ui: &mut Ui, bar: u64) {
        let Some(i) = self.section_index() else {
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new("Click a section to change it. Drag to reorder, double-click to play from it.")
                        .color(DIM),
                );
                ui.spacing_mut().slider_width = 90.0;
                ui.add(Slider::new(&mut self.view.song_zoom, 1.0..=8.0).show_value(false)).on_hover_text("Zoom");
            });
            return;
        };
        let s = self.project().song[i].clone();
        let count = self.project().song.len();
        let start = self.section_start(i) as u64 * bar;
        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new(format!("Section {}", i + 1)).strong().color(ACCENT));
            let name = self.project().scene(s.scene).map_or(String::new(), |s| s.name.clone());
            let scenes: Vec<(SceneId, String)> = self.project().scenes.iter().map(|s| (s.id, s.name.clone())).collect();
            combo(ui, "Scene of this section", 110.0, name, |ui| {
                for (id, n) in scenes {
                    if ui.selectable_label(id == s.scene, n).clicked() && id != s.scene {
                        self.doc.edit("Section scene", |p| p.song[i].scene = id);
                        self.view.scene = id;
                    }
                }
            });
            combo(ui, "Section type", 90.0, s.kind.name(), |ui| {
                for (k, n) in SectionKind::ALL {
                    if ui.selectable_label(k == s.kind, n).clicked() {
                        self.doc.edit("Section type", |p| p.song[i].kind = k);
                    }
                }
            });
            let mut bars = s.bars;
            ui.label(RichText::new("Bars").color(DIM));
            if ui.add(DragValue::new(&mut bars).range(1..=256).speed(0.05)).changed() {
                self.doc.drag(60, "Section length", |p| p.song[i].bars = bars);
            }
            let mut reps = s.repeats;
            ui.label(RichText::new("Repeats").color(DIM));
            if ui.add(DragValue::new(&mut reps).range(1..=64).speed(0.05)).changed() {
                self.doc.drag(61, "Section repeats", |p| p.song[i].repeats = reps);
            }
            if ui.button("Play from here").clicked() {
                self.set_song_mode(true);
                self.play(start);
            }
            if ui.button("Loop it").on_hover_text("Repeat this section until stopped").clicked() {
                self.set_song_mode(true);
                self.set_loop(Some((start, start + (s.bars * s.repeats) as u64 * bar)));
                self.play(start);
            }
            if ui.add_enabled(i > 0, Button::new("Move left")).clicked() {
                self.move_section(i, i - 1);
            }
            if ui.add_enabled(i + 1 < count, Button::new("Move right")).clicked() {
                self.move_section(i, i + 1);
            }
            if ui.button("Duplicate").clicked() {
                self.view.section = Some(self.doc.edit("Duplicate section", |p| {
                    let id = SectionId(p.fresh());
                    if p.song.len() < MAX_SECTIONS {
                        p.song.insert(i + 1, Section { id, ..s.clone() });
                    }
                    id
                }));
            }
            if ui
                .button("New variation")
                .on_hover_text("Give this section its own scene with its own copies of the patterns")
                .clicked()
            {
                self.vary_section(i);
            }
            if ui.button(RichText::new("Delete").color(BAD)).clicked() {
                self.doc.edit("Delete section", |p| p.song.remove(i));
            }
        });
        let bar = self.project().sig.bar_ticks();
        let odd = self.project().scene(s.scene).into_iter().flat_map(|x| &x.slots);
        let odd: Vec<&str> = odd
            .filter_map(|(t, p)| {
                let t = self.project().track(*t)?;
                let l = t.pattern(*p)?.len_ticks();
                (!(s.bars * bar).is_multiple_of(l)).then_some(t.name.as_str())
            })
            .collect();
        if !odd.is_empty() {
            let text = format!("{} will be cut off mid-pattern at the end of this section.", odd.join(", "));
            ui.label(RichText::new(text).color(WARN));
        }
    }

    fn vary_section(&mut self, i: usize) {
        let made = self.doc.edit("New variation", |p| {
            let old = p.scene(p.song[i].scene)?.clone();
            if p.scenes.len() >= MAX_SCENES {
                return None;
            }
            let id = SceneId(p.fresh());
            p.scenes.push(pf_model::Scene { id, name: format!("{} var", old.name), slots: old.slots.clone() });
            for t in old.slots.keys() {
                p.make_unique(id, *t);
            }
            p.song[i].scene = id;
            Some(id)
        });
        match made {
            Some(id) => self.view.scene = id,
            None => self.fail(format!("A project can have at most {MAX_SCENES} scenes.")),
        }
    }

    fn tempo_marks(&mut self, ui: &mut Ui) {
        let marks = self.project().tempo_marks.clone();
        let text = if marks.is_empty() { "Tempo changes".into() } else { format!("Tempo changes ({})", marks.len()) };
        let popup = ui.button(text).on_hover_text("Tempo at given bars of the song");
        Popup::menu(&popup).close_behavior(PopupCloseBehavior::CloseOnClickOutside).show(|ui| {
            for (i, m) in marks.iter().enumerate() {
                ui.horizontal(|ui| {
                    let (mut bar, mut bpm) = (m.bar + 1, m.tempo.bpm());
                    ui.label("Bar");
                    let a = ui.add(DragValue::new(&mut bar).range(1..=9999).speed(0.1)).changed();
                    ui.label("BPM");
                    let b =
                        ui.add(DragValue::new(&mut bpm).range(MIN_BPM..=MAX_BPM).speed(0.1).max_decimals(2)).changed();
                    if a || b {
                        self.doc.drag(70 + i as u64, "Tempo change", |p| {
                            // Two marks on one bar would be ambiguous.
                            if !p.tempo_marks.iter().enumerate().any(|(j, m)| j != i && m.bar == bar - 1) {
                                p.tempo_marks[i].bar = bar - 1;
                            }
                            p.tempo_marks[i].tempo = Tempo::from_bpm(bpm);
                        });
                    }
                    if ui.small_button("x").clicked() {
                        self.doc.edit("Remove tempo change", |p| p.tempo_marks.remove(i));
                    }
                });
            }
            if ui.button("+ Add").clicked() {
                self.doc.edit("Add tempo change", |p| {
                    let start = p.song.iter().take(1).map(|s| s.bars * s.repeats).sum::<u32>();
                    let bar = (start..).find(|b| !p.tempo_marks.iter().any(|m| m.bar == *b)).unwrap_or(0);
                    p.tempo_marks.push(TempoMark { bar, tempo: p.tempo });
                    p.tempo_marks.sort_by_key(|m| m.bar);
                });
            }
        });
    }
}
