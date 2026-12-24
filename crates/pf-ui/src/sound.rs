//! Bottom panel: instrument controls and insert effects of the selected track.
use crate::app::*;
use crate::theme::*;
use crate::widgets::*;
use egui::*;
use pf_engine::ChannelId;
use pf_model::*;

/// Synth controls in signal order.
const SYNTH_GROUPS: &[(&str, &[usize])] = {
    use synth::*;
    &[
        ("Oscillators", &[OSC1_WAVE, OSC2_WAVE, OSC_MIX, OSC2_SEMI, OSC2_FINE, PULSE_WIDTH, PWM, SUB, NOISE, TUNE]),
        ("Voice", &[UNISON, SPREAD, WIDTH, GLIDE, VELOCITY, ACCENT, LEVEL]),
        ("Filter", &[FILTER_TYPE, CUTOFF, RESONANCE, FILTER_ENV, KEY_TRACK, FILTER_DRIVE]),
        ("Filter envelope", &[F_ATTACK, F_DECAY, F_SUSTAIN, F_RELEASE]),
        ("Amp envelope", &[A_ATTACK, A_DECAY, A_SUSTAIN, A_RELEASE]),
        ("LFO", &[LFO_WAVE, LFO_DEST, LFO_DEPTH, LFO_RATE, LFO_SYNC, LFO_DIV, LFO_RETRIG]),
    ]
};
const SAMPLER_GROUPS: &[(&str, &[usize])] = {
    use sampler::*;
    &[
        ("Playback", &[MODE, POLY, REVERSE, ROOT, TUNE, GAIN, PAN, VELOCITY]),
        ("Region", &[START, END, OFFSET, LOOP, LOOP_START, LOOP_FADE]),
        ("Envelope", &[ATTACK, DECAY, SUSTAIN, RELEASE]),
        ("Filter", &[FILTER_TYPE, CUTOFF, RESONANCE]),
    ]
};

/// Controls the FM, wavetable and granular synths have in common.
const VOICE_GROUPS: &[(&str, &[usize])] = {
    use voice::*;
    &[
        ("Voice", &[VOICES, TUNE, GLIDE, VELOCITY, ACCENT, WIDTH, LEVEL]),
        ("Amp envelope", &[A_ATTACK, A_DECAY, A_SUSTAIN, A_RELEASE]),
        ("Filter", &[FILTER_TYPE, CUTOFF, RESONANCE, FILTER_ENV, KEY_TRACK, FILTER_DRIVE]),
        ("Filter envelope", &[F_ATTACK, F_DECAY, F_SUSTAIN, F_RELEASE]),
    ]
};
const FM_GROUPS: &[(&str, &[usize])] = {
    use fm::*;
    const fn op(n: usize) -> [usize; STRIDE] {
        let at = OPS + (n - 1) * STRIDE;
        [at, at + 1, at + 2, at + 3, at + 4, at + 5, at + 6, at + 7]
    }
    &[
        ("Routing", &[ALGORITHM, INDEX, FEEDBACK]),
        ("Operator 1", &op(1)),
        ("Operator 2", &op(2)),
        ("Operator 3", &op(3)),
        ("Operator 4", &op(4)),
    ]
};
const TABLE_GROUPS: &[(&str, &[usize])] = {
    use wavetable::*;
    &[
        ("Tables", &[TABLE_A, POS_A, MIX, TABLE_B, POS_B, B_SEMI, B_FINE]),
        ("Layers", &[UNISON, SPREAD, PHASE, SUB, NOISE]),
    ]
};
const GRAIN_GROUPS: &[(&str, &[usize])] = {
    use granular::*;
    &[
        ("Source", &[ROOT, POSITION, SCAN, JITTER]),
        ("Grains", &[SIZE, DENSITY, TIMING, WINDOW, REVERSE]),
        ("Variation", &[PITCH_SPREAD, PAN_SPREAD, SEED, REPEAT]),
    ]
};

fn group(ui: &mut Ui, title: &str, add: impl FnOnce(&mut Ui)) {
    Frame::new().fill(Color32::from_rgb(33, 36, 43)).corner_radius(5.0).inner_margin(Margin::symmetric(8, 5)).show(
        ui,
        |ui| {
            ui.vertical(|ui| {
                ui.label(RichText::new(title).size(11.0).color(DIM));
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing.x = 2.0;
                    add(ui);
                });
            });
        },
    );
}

/// One cycle of each table at its position, as the knobs stand.
fn table_picture(ui: &mut Ui, i: &Instrument, color: Color32) {
    use wavetable::*;
    let lib = pf_instruments::Library::get();
    let v = |k: usize| i.params[k];
    ui.horizontal(|ui| {
        for (name, table, pos, on) in
            [("A", v(TABLE_A), v(POS_A), v(MIX) < 1.0), ("B", v(TABLE_B), v(POS_B), v(MIX) > 0.0)]
        {
            let (rect, r) = ui.allocate_exact_size(vec2(180.0, 54.0), Sense::hover());
            let p = ui.painter();
            p.rect_filled(rect, 3.0, WELL);
            let cycle = lib.cycle(table as usize, pos, 180);
            let at = |(x, y): (usize, &f32)| {
                pos2(rect.left() + x as f32, rect.center().y - (y / 1.5).clamp(-1.0, 1.0) * rect.height() * 0.46)
            };
            let c = if on { color } else { color.gamma_multiply(0.3) };
            p.add(Shape::line(cycle.iter().enumerate().map(at).collect(), Stroke::new(1.5, c)));
            p.text(rect.left_top() + vec2(5.0, 3.0), Align2::LEFT_TOP, name, FontId::proportional(11.0), DIM);
            r.on_hover_text(format!("{} at {:.0} %", TABLES[(table as usize).min(TABLES.len() - 1)], pos * 100.0));
        }
    });
    ui.add_space(4.0);
}

impl App {
    fn bottom_tabs(&mut self, ui: &mut Ui) {
        ui.selectable_value(&mut self.view.bottom, Bottom::Sound, RichText::new("Sound").strong());
        ui.selectable_value(&mut self.view.bottom, Bottom::Mixer, RichText::new("Mixer").strong());
        ui.selectable_value(&mut self.view.bottom, Bottom::Perform, RichText::new("Perform").strong());
        ui.selectable_value(&mut self.view.bottom, Bottom::Generate, RichText::new("Generate").strong());
    }
    pub fn bottom_header(&mut self, ui: &mut Ui, add: impl FnOnce(&mut Self, &mut Ui)) {
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            self.bottom_tabs(ui);
            ui.separator();
            add(self, ui);
        });
        ui.add_space(2.0);
    }

    pub fn sound(&mut self, ui: &mut Ui) {
        self.bottom_header(ui, |app, ui| app.sound_header(ui));
        let Some(track) = self.track().cloned() else { return };
        let color = rgb(track.color);
        ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
            match track.instrument.kind {
                InstrumentKind::Drum => self.drum_panel(ui, &track, color),
                InstrumentKind::Sampler => {
                    self.sample_panel(ui, &track, color);
                    self.param_groups(ui, SAMPLER_GROUPS, color);
                }
                InstrumentKind::Fm => {
                    self.param_groups(ui, FM_GROUPS, color);
                    ui.add_space(4.0);
                    self.param_groups(ui, VOICE_GROUPS, color);
                }
                InstrumentKind::Wavetable => {
                    table_picture(ui, &track.instrument, color);
                    self.param_groups(ui, TABLE_GROUPS, color);
                    ui.add_space(4.0);
                    self.param_groups(ui, VOICE_GROUPS, color);
                }
                InstrumentKind::Granular => {
                    self.sample_panel(ui, &track, color);
                    self.param_groups(ui, GRAIN_GROUPS, color);
                    ui.add_space(4.0);
                    self.param_groups(ui, VOICE_GROUPS, color);
                }
                _ => self.param_groups(ui, SYNTH_GROUPS, color),
            }
            if !track.instrument.is_drum() {
                ui.add_space(4.0);
                self.modulation_panel(ui, &track, color);
                ui.add_space(4.0);
                self.arp_panel(ui, &track);
            }
            ui.add_space(4.0);
            self.midi_out_panel(ui, &track);
            ui.add_space(4.0);
            let i = self.track_index().unwrap_or(0) as u16;
            self.effects(ui, ChannelId::Track(i), &track.effects, color);
        });
    }

    fn sound_header(&mut self, ui: &mut Ui) {
        let Some(t) = self.track() else { return };
        ui.label(RichText::new(&t.name).strong().color(rgb(t.color)));
        ui.label(RichText::new(t.instrument.kind.name()).color(DIM));
        if self.view.lock_mode {
            let text = match self.view.sel.len() {
                0 => "Lock mode: select notes first".to_string(),
                n => format!("Lock mode: knobs change {n} selected note{}", if n == 1 { "" } else { "s" }),
            };
            ui.label(RichText::new(text).color(LOCK));
        }
    }

    pub fn param_groups(&mut self, ui: &mut Ui, groups: &[(&str, &[usize])], color: Color32) {
        Flow::show(ui, |ui, flow| {
            for (name, ids) in groups {
                flow.item(ui, |ui| {
                    group(ui, name, |ui| {
                        for i in *ids {
                            self.track_param(ui, Target::Inst(*i as u16), color);
                        }
                    });
                });
            }
        });
    }

    fn arp_panel(&mut self, ui: &mut Ui, track: &Track) {
        let i = self.track_index().unwrap_or(0);
        crate::generate::section(ui, "Arpeggiator", |ui| {
            ui.horizontal(|ui| {
                let mut a = track.arp;
                if lamp(ui, "On", a.on, GOOD, "Play held chords one note at a time").clicked() {
                    a.on ^= true;
                }
                let name = ArpMode::ALL.iter().find(|m| m.0 == a.mode).map_or("", |m| m.1);
                combo(ui, "Arpeggiator order", 90.0, name, |ui| {
                    for (m, n) in ArpMode::ALL {
                        ui.selectable_value(&mut a.mode, m, n);
                    }
                });
                let name = Pattern::GRIDS.iter().find(|g| g.1 == a.rate).map_or("custom", |g| g.0);
                combo(ui, "Arpeggiator speed", 58.0, name, |ui| {
                    for (n, t) in Pattern::GRIDS {
                        ui.selectable_value(&mut a.rate, t, n);
                    }
                });
                let l = ui.label(RichText::new("Octaves").color(DIM));
                ui.add(DragValue::new(&mut a.octaves).range(1..=4).speed(0.05)).labelled_by(l.id);
                let l = ui.label(RichText::new("Gate").color(DIM));
                ui.add(DragValue::new(&mut a.gate).range(1..=100).speed(0.3).suffix(" %")).labelled_by(l.id);
                if a != track.arp {
                    self.doc.drag(35, "Arpeggiator", |p| p.tracks[i].arp = a);
                }
            });
        });
    }

    fn drum_panel(&mut self, ui: &mut Ui, track: &Track, color: Color32) {
        let lane = (self.view.lane as usize).min(track.instrument.lanes.len().saturating_sub(1));
        let i = self.track_index().unwrap_or(0);
        ui.horizontal_wrapped(|ui| {
            for (n, l) in track.instrument.lanes.iter().enumerate() {
                if ui.selectable_label(n == lane, &l.name).clicked() {
                    self.view.lane = n as u8;
                    self.audio.tap(i, n as u8, self.view.velocity);
                }
            }
        });
        let Some(l) = track.instrument.lanes.get(lane) else { return };
        Flow::show(ui, |ui, flow| {
            flow.item(ui, |ui| {
                group(ui, &l.name, |ui| {
                    for p in 0..drum::COUNT {
                        if p == drum::SAMPLE_MIX && l.sample.is_none() {
                            continue;
                        }
                        self.track_param(ui, Target::Inst(lane as u16 * DRUM_STRIDE + p as u16), color);
                    }
                })
            });
            flow.item(ui, |ui| {
                group(ui, "Lane", |ui| {
                    ui.vertical(|ui| {
                        ui.horizontal(|ui| {
                            ui.label("Sound");
                            let mut m = l.model;
                            combo(ui, "Drum sound", 100.0, m.name(), |ui| {
                                for x in DrumModel::ALL {
                                    ui.selectable_value(&mut m, x, x.name());
                                }
                            });
                            if m != l.model {
                                self.doc.edit("Drum sound", |p| p.tracks[i].instrument.lanes[lane].model = m);
                            }
                        });
                        ui.horizontal(|ui| {
                            ui.label("Choke group");
                            let mut c = l.choke;
                            let r = ui.add(DragValue::new(&mut c).range(0..=8).speed(0.05));
                            if r.on_hover_text("Lanes in the same group cut each other off; 0 is none").changed() {
                                self.doc.drag(30, "Choke group", |p| p.tracks[i].instrument.lanes[lane].choke = c);
                            }
                        });
                        let name = l.sample.and_then(|s| self.project().asset(s)).map(|a| a.name.clone());
                        ui.horizontal(|ui| {
                            if ui.button("Layer a sample...").clicked()
                                && let Some(id) = self.pick_sample()
                            {
                                self.doc.edit("Layer sample", |p| {
                                    let l = &mut p.tracks[i].instrument.lanes[lane];
                                    l.sample = Some(id);
                                    l.params[drum::SAMPLE_MIX] = 0.5;
                                });
                            }
                            if let Some(n) = name {
                                ui.label(RichText::new(n).color(DIM));
                                if ui.small_button("Remove").clicked() {
                                    self.doc
                                        .edit("Remove sample", |p| p.tracks[i].instrument.lanes[lane].sample = None);
                                }
                            }
                        });
                    });
                })
            });
        });
    }

    /// Ask for an audio file and add it to the project.
    pub fn pick_sample(&mut self) -> Option<AssetId> {
        let path = rfd::FileDialog::new().add_filter("Audio", &["wav", "flac", "ogg", "mp3"]).pick_file()?;
        self.add_sample(&path)
    }
    pub fn add_sample(&mut self, path: &std::path::Path) -> Option<AssetId> {
        match pf_project::import_sample(path) {
            Ok(a) => self.add_asset(a),
            Err(e) => {
                self.fail(format!("Could not import {}: {e}", path.display()));
                None
            }
        }
    }
    /// Reuses an identical sample that is already in the project.
    pub fn add_asset(&mut self, mut a: Asset) -> Option<AssetId> {
        if let Some(x) = self.project().assets.iter().find(|x| x.hash == a.hash && x.data.is_some()) {
            return Some(x.id);
        }
        let id = self.doc.edit("Add sample", |p| {
            (p.assets.len() < MAX_ASSETS).then(|| {
                a.id = AssetId(p.fresh());
                let id = a.id;
                p.assets.push(a);
                id
            })
        });
        if id.is_none() {
            self.fail(format!("A project can hold at most {MAX_ASSETS} samples."));
        }
        id
    }

    fn sample_panel(&mut self, ui: &mut Ui, track: &Track, color: Color32) {
        let i = self.track_index().unwrap_or(0);
        let grains = track.instrument.kind == InstrumentKind::Granular;
        let asset = track.instrument.sample.and_then(|s| self.project().asset(s)).cloned();
        ui.horizontal(|ui| {
            if ui.button(if asset.is_some() { "Replace sample..." } else { "Load sample..." }).clicked()
                && let Some(id) = self.pick_sample()
            {
                self.doc.edit("Load sample", |p| p.tracks[i].instrument.sample = Some(id));
            }
            if let Some(a) = &asset {
                ui.label(RichText::new(&a.name).strong());
                match &a.data {
                    Some(d) => {
                        ui.label(
                            RichText::new(format!("{:.2} s, {} Hz", d.frames.len() as f32 / d.rate as f32, d.rate))
                                .color(DIM),
                        );
                    }
                    None => {
                        ui.label(RichText::new("File missing. Use Replace to relink it.").color(BAD));
                    }
                }
                if ui.button("Play").clicked() {
                    let root = if grains { granular::ROOT } else { sampler::ROOT };
                    let root = track.instrument.params[root] as u8;
                    self.audio.tap(i, root, self.view.velocity);
                }
            }
        });
        let Some(d) = asset.and_then(|a| a.data) else { return };
        let (rect, r) = ui.allocate_exact_size(vec2(ui.available_width(), 72.0), Sense::click_and_drag());
        let p = ui.painter();
        p.rect_filled(rect, 3.0, WELL);
        let cols = rect.width() as usize;
        let n = d.frames.len();
        for c in 0..cols {
            let (a, b) = (c * n / cols, ((c + 1) * n / cols).min(n));
            // Long files are thinned; this is only a picture.
            let step = ((b - a) / 48).max(1);
            let top = d.frames[a..b].iter().step_by(step).fold(0.0f32, |m, f| m.max(f[0].abs().max(f[1].abs())));
            let x = rect.left() + c as f32;
            let h = top.min(1.0) * rect.height() * 0.48;
            p.vline(x, rect.center().y - h..=rect.center().y + h, Stroke::new(1.0, color.gamma_multiply(0.8)));
        }
        let par = &track.instrument.params;
        let x_of = |v: f32| rect.left() + v * rect.width();
        let marks = if grains {
            // The stretch that grains are taken from.
            let (at, reach) = (par[granular::POSITION], par[granular::JITTER] * 0.5);
            let area = Rect::from_x_y_ranges(x_of((at - reach).max(0.0))..=x_of((at + reach).min(1.0)), rect.y_range());
            p.rect_filled(area, 0.0, ACCENT.gamma_multiply(0.2));
            vec![(granular::POSITION, ACCENT)]
        } else {
            let shade = Color32::from_black_alpha(150);
            p.rect_filled(Rect::from_x_y_ranges(rect.left()..=x_of(par[sampler::START]), rect.y_range()), 0.0, shade);
            p.rect_filled(Rect::from_x_y_ranges(x_of(par[sampler::END])..=rect.right(), rect.y_range()), 0.0, shade);
            let mut marks = vec![(sampler::START, GOOD), (sampler::END, BAD)];
            if par[sampler::LOOP] >= 0.5 {
                marks.push((sampler::LOOP_START, ACCENT));
            }
            marks
        };
        for (m, c) in &marks {
            p.vline(x_of(par[*m]), rect.y_range(), Stroke::new(2.0, *c));
        }
        // Drag whichever marker was nearest when the drag began.
        if let Some(pos) = r.interact_pointer_pos() {
            let v = ((pos.x - rect.left()) / rect.width()).clamp(0.0, 1.0);
            if r.drag_started() {
                let near =
                    marks.iter().min_by(|a, b| (par[a.0] - v).abs().total_cmp(&(par[b.0] - v).abs())).map(|m| m.0);
                ui.data_mut(|d| d.insert_temp(r.id, near.unwrap_or(0)));
            }
            if r.dragged()
                && let Some(m) = ui.data(|d| d.get_temp::<usize>(r.id))
            {
                let name = track.instrument.kind.specs()[m].name;
                self.doc.drag(40 + m as u64, name, |p| p.tracks[i].instrument.set_param(m as u16, v));
            }
        }
        r.on_hover_text(if grains {
            "Drag the marker to where grains are taken from; the band shows the position jitter"
        } else {
            "Drag the markers: green start, red end, amber loop start"
        });
        ui.add_space(4.0);
    }

    /// A mixer channel by name instead of by position.
    pub fn place(&self, c: ChannelId) -> Place {
        match c {
            ChannelId::Track(i) => Place::Track(self.project().tracks.get(i as usize).map_or(TrackId(0), |t| t.id)),
            ChannelId::Return(i) => Place::Return(i),
            ChannelId::Master => Place::Master,
        }
    }
    fn channel_effects(p: &mut Project, c: ChannelId) -> Option<&mut Vec<Effect>> {
        match c {
            ChannelId::Track(i) => p.tracks.get_mut(i as usize).map(|t| &mut t.effects),
            ChannelId::Return(i) => p.returns.get_mut(i as usize).map(|b| &mut b.effects),
            ChannelId::Master => Some(&mut p.master.effects),
        }
    }
    /// Reorder or remove inserts, keeping locks and automation attached.
    fn move_effect(&mut self, label: &str, c: ChannelId, from: usize, to: Option<usize>) {
        let place = self.place(c);
        self.doc.edit(label, |p| {
            let Some(fx) = Self::channel_effects(p, c) else { return };
            let mut order: Vec<usize> = (0..fx.len()).collect();
            let e = order.remove(from);
            if let Some(t) = to {
                order.insert(t, e);
            }
            *fx = order.iter().map(|i| fx[*i].clone()).collect();
            let map: Vec<Option<u8>> =
                (0..=order.len()).map(|old| order.iter().position(|o| *o == old).map(|n| n as u8)).collect();
            p.remap_effects(place, &map);
        });
    }

    /// Insert chain of any channel.
    pub fn effects(&mut self, ui: &mut Ui, c: ChannelId, fx: &[Effect], color: Color32) {
        Flow::show(ui, |ui, flow| {
            for (s, e) in fx.iter().enumerate() {
                flow.item(ui, |ui| {
                    Frame::new()
                        .fill(Color32::from_rgb(33, 36, 43))
                        .stroke(Stroke::new(1.0, if e.bypass { LINE } else { color.gamma_multiply(0.6) }))
                        .corner_radius(5.0)
                        .inner_margin(Margin::symmetric(8, 5))
                        .show(ui, |ui| {
                            ui.vertical(|ui| {
                                ui.horizontal(|ui| {
                                    if lamp(ui, "On", !e.bypass, GOOD, "Effect on, or bypassed").clicked() {
                                        self.doc.edit("Bypass", |p| {
                                            if let Some(f) = Self::channel_effects(p, c) {
                                                f[s].bypass ^= true;
                                            }
                                        });
                                    }
                                    ui.label(RichText::new(e.kind.name()).strong());
                                    if s > 0 && ui.small_button("<").on_hover_text("Move earlier").clicked() {
                                        self.move_effect("Reorder effects", c, s, Some(s - 1));
                                    }
                                    if s + 1 < fx.len() && ui.small_button(">").on_hover_text("Move later").clicked() {
                                        self.move_effect("Reorder effects", c, s, Some(s + 1));
                                    }
                                    if ui.small_button("x").on_hover_text("Remove").clicked() {
                                        self.move_effect("Remove effect", c, s, None);
                                    }
                                });
                                ui.horizontal(|ui| {
                                    ui.spacing_mut().item_spacing.x = 2.0;
                                    if e.kind == EffectKind::Sidechain {
                                        self.key_choice(ui, c, s, e);
                                    }
                                    for i in 0..e.kind.specs().len() {
                                        self.effect_param(ui, c, s, i, e, color);
                                    }
                                });
                            });
                        });
                });
            }
            if fx.len() < MAX_INSERTS {
                flow.item(ui, |ui| {
                    ui.menu_button("+ Effect", |ui| {
                        for k in EffectKind::ALL {
                            if ui.button(k.name()).clicked() {
                                self.doc.edit("Add effect", |p| {
                                    let e = Effect::new(SlotId(p.fresh()), k);
                                    if let Some(f) = Self::channel_effects(p, c) {
                                        f.push(e);
                                    }
                                });
                                ui.close();
                            }
                        }
                    });
                });
            }
        });
    }

    /// Which track a sidechain listens to.
    fn key_choice(&mut self, ui: &mut Ui, c: ChannelId, s: usize, e: &Effect) {
        let own = if let ChannelId::Track(i) = c { Some(i as usize) } else { None };
        let tracks: Vec<(TrackId, String)> = self.project().tracks.iter().map(|t| (t.id, t.name.clone())).collect();
        let name = tracks.iter().find(|t| Some(t.0) == e.key).map_or("Choose a track", |t| &t.1);
        ui.allocate_ui_with_layout(vec2(142.0, 68.0), Layout::top_down(Align::Min), |ui| {
            ui.set_min_size(vec2(142.0, 68.0));
            ui.add_space(8.0);
            let missing = e.key.is_none();
            ui.label(RichText::new("Listen to").size(10.5).color(if missing { ACCENT } else { DIM }));
            let mut key = e.key;
            ui.push_id(e.id.0, |ui| {
                combo(ui, "Sidechain source", 134.0, name, |ui| {
                    ui.selectable_value(&mut key, None, "None");
                    for (i, (id, name)) in tracks.iter().enumerate() {
                        if own != Some(i) {
                            ui.selectable_value(&mut key, Some(*id), name);
                        }
                    }
                });
            });
            if key != e.key {
                self.doc.edit("Sidechain source", |p| {
                    if let Some(f) = Self::channel_effects(p, c) {
                        f[s].key = key;
                    }
                });
            }
        });
    }

    fn effect_param(&mut self, ui: &mut Ui, c: ChannelId, s: usize, i: usize, e: &Effect, color: Color32) {
        // Only tracks have notes and automation, so only they can hold locks.
        if matches!(c, ChannelId::Track(n) if Some(n as usize) == self.track_index()) {
            self.track_param(ui, Target::Fx { slot: s as u8, param: i as u8 }, color);
            return;
        }
        let spec = &e.kind.specs()[i];
        let (place, target) = (self.place(c), Target::Fx { slot: s as u8, param: i as u8 });
        let mark = KnobMark { moved: self.moved(place, target, spec, e.params[i]), ..Default::default() };
        let r = if spec.curve == Curve::Stepped && !spec.labels.is_empty() {
            choice(ui, spec, e.params[i], mark)
        } else {
            knob(ui, spec, e.params[i], color, mark)
        };
        if let Some(v) = r.changed {
            self.doc.drag(hash64(&[e.id.0, i as u64]) | 1 << 63, spec.name, |p| {
                if let Some(f) = Self::channel_effects(p, c) {
                    f[s].params[i] = v;
                }
            });
        }
        r.response.context_menu(|ui| self.macro_menu(ui, place, target));
    }
}
