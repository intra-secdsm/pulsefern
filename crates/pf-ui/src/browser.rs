//! Right-hand browser: genre starters, presets, samples and saved patterns.
use crate::app::*;
use crate::theme::*;
use egui::*;
use pf_model::*;
use pf_project::LibraryEntry;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shelf {
    Starters,
    Presets,
    Samples,
    Patterns,
}

pub struct Browser {
    pub shelf: Shelf,
    pub search: String,
    /// Name typed for "save as".
    pub name: String,
    user: Option<(InstrumentKind, Vec<LibraryEntry>)>,
    patterns: Option<Vec<LibraryEntry>>,
}

impl Default for Browser {
    fn default() -> Self {
        Self { shelf: Shelf::Starters, search: String::new(), name: String::new(), user: None, patterns: None }
    }
}

/// Build a factory preset, adding its sample to the project if it has one.
fn factory(f: &pf_content::Preset, p: &mut Project) -> Option<Instrument> {
    let mut i = f.build();
    if let Some(name) = f.sample {
        if p.assets.len() >= MAX_ASSETS {
            return None;
        }
        i.sample = Some(pf_content::add_sample(p, name)?);
    }
    Some(i)
}

/// What a new track plays: the first factory preset of its kind.
pub fn first_sound(p: &mut Project, kind: InstrumentKind) -> Instrument {
    let room = p.tracks.len() < MAX_TRACKS;
    let preset = pf_content::presets(kind).first().filter(|_| room);
    preset.and_then(|f| factory(f, p)).unwrap_or_else(|| Instrument::new(kind))
}

/// A short phrase that shows off an instrument: start, length, pitch.
fn phrase(i: &Instrument) -> &'static [(u64, u64, u8)] {
    // The newer synths play basses too; those are the ones set to one voice.
    let mono = i.kind.mod_base() == Some(voice::MOD) && i.params[voice::VOICES] < 0.5;
    match i.kind {
        InstrumentKind::Drum => &[
            (0, 100, 0),
            (240, 100, 3),
            (480, 100, 2),
            (480, 100, 0),
            (720, 100, 3),
            (840, 100, 3),
            (960, 100, 1),
            (1200, 200, 4),
        ],
        _ if mono || i.kind == InstrumentKind::Bass => &[(0, 200, 36), (240, 200, 36), (480, 200, 48), (720, 450, 39)],
        InstrumentKind::Sampler => &[(0, 2500, 60)],
        _ => &[(0, 1100, 48), (0, 1100, 60), (0, 1100, 63), (0, 1100, 67)],
    }
}

impl App {
    fn try_instrument(&mut self, i: Instrument, assets: &[Asset]) {
        let notes = phrase(&i);
        let mut p = Project::empty();
        if let Some(id) = p.add_track("Preview", i)
            && let Some(t) = p.track(id)
        {
            self.audio.preview(t, assets, notes);
        }
    }
    /// Give the selected track an instrument, remembering the old one so that
    /// the two can be compared.
    fn use_instrument(&mut self, name: &str, make: impl FnOnce(&mut Project) -> Result<Instrument, String>) {
        let id = self.view.track;
        let Some(old) = self.track().map(|t| t.instrument.clone()) else { return };
        let r = self.doc.edit(&format!("Load {name}"), |p| {
            let before = p.clone();
            match make(p) {
                Ok(i) => {
                    if let Some(t) = p.track_mut(id) {
                        t.instrument = i;
                    }
                    if let Err(e) = p.validate() {
                        *p = before;
                        return Err(e);
                    }
                    Ok(())
                }
                Err(e) => Err(e),
            }
        });
        match r {
            Ok(()) => {
                self.audio.stop_preview();
                self.view.compare = Some((id, old));
            }
            Err(e) => self.fail(format!("Could not load {name}: {e}")),
        }
    }

    /// Return the instrument to its preset, or to the initial patch.
    pub fn reset_instrument(&mut self) {
        let Some(i) = self.track().map(|t| t.instrument.clone()) else { return };
        let user = pf_project::list_presets(i.kind).into_iter().find(|e| e.name == i.preset);
        if let Some(f) = pf_content::presets(i.kind).iter().find(|p| p.name == i.preset) {
            self.use_instrument(f.name, |p| factory(f, p).ok_or_else(|| "the project is full".into()));
        } else if let Some(u) = user {
            self.use_user_preset(&u);
        } else {
            self.use_instrument("Init", |_| {
                let mut n = Instrument::new(i.kind);
                n.sample = i.sample;
                Ok(n)
            });
        }
    }
    pub fn compare_instrument(&mut self) {
        let Some((id, other)) = self.view.compare.take() else { return };
        let old =
            self.doc.edit("Compare sounds", |p| p.track_mut(id).map(|t| std::mem::replace(&mut t.instrument, other)));
        self.view.compare = old.map(|o| (id, o));
    }
    fn use_user_preset(&mut self, e: &LibraryEntry) {
        match pf_project::load_preset(&e.path) {
            Ok(l) => {
                self.use_instrument(&e.name, |p| l.install(p).map_err(|e| e.to_string()));
                l.warnings.iter().for_each(|w| self.fail(w.clone()));
            }
            Err(e) => self.fail(e.to_string()),
        }
    }

    pub fn browser(&mut self, ui: &mut Ui) {
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            for (s, n) in [
                (Shelf::Starters, "Starters"),
                (Shelf::Presets, "Presets"),
                (Shelf::Samples, "Samples"),
                (Shelf::Patterns, "Patterns"),
            ] {
                ui.selectable_value(&mut self.browser.shelf, s, n);
            }
        });
        ui.add(TextEdit::singleline(&mut self.browser.search).hint_text("Search").desired_width(f32::INFINITY));
        ui.add_space(4.0);
        ScrollArea::vertical().auto_shrink(false).show(ui, |ui| match self.browser.shelf {
            Shelf::Starters => self.starters(ui),
            Shelf::Presets => self.presets(ui),
            Shelf::Samples => self.samples(ui),
            Shelf::Patterns => self.patterns(ui),
        });
    }
    fn matches(&self, texts: &[&str]) -> bool {
        let q = self.browser.search.to_lowercase();
        q.split_whitespace().all(|w| texts.iter().any(|t| t.to_lowercase().contains(w)))
    }

    fn starters(&mut self, ui: &mut Ui) {
        ui.label(
            RichText::new("Complete songs to change and build on. Opening one replaces the current project.")
                .color(DIM),
        );
        if self.matches(&["Demo"]) && ui.button("Demo").clicked() {
            self.proceed(Next::Starter(None));
        }
        for g in Genre::ALL {
            if !self.matches(&[g.name()]) {
                continue;
            }
            ui.horizontal(|ui| {
                if ui.add(Button::new(g.name()).min_size(vec2(170.0, 0.0))).on_hover_text("Open this starter").clicked()
                {
                    self.proceed(Next::Starter(Some(*g)));
                }
                ui.label(RichText::new(format!("{:.0} BPM", g.bpm())).color(DIM));
            });
        }
    }

    fn presets(&mut self, ui: &mut Ui) {
        let Some(track) = self.track().cloned() else {
            ui.label("Add a track first.");
            return;
        };
        let kind = track.instrument.kind;
        ui.label(RichText::new(format!("For {} ({})", track.name, kind.name())).color(rgb(track.color)));
        ui.horizontal(|ui| {
            if ui.button("Reset").on_hover_text("Back to the preset as it was loaded").clicked() {
                self.reset_instrument();
            }
            let can = self.view.compare.as_ref().is_some_and(|c| c.0 == track.id);
            if ui.add_enabled(can, Button::new("Compare")).on_hover_text("Swap with the previous sound").clicked() {
                self.compare_instrument();
            }
        });
        ui.horizontal(|ui| {
            ui.add(TextEdit::singleline(&mut self.browser.name).hint_text("Name").desired_width(120.0).char_limit(60));
            let name = self.browser.name.trim().to_string();
            if ui.add_enabled(!name.is_empty(), Button::new("Save as preset")).clicked() {
                let mut i = track.instrument.clone();
                i.preset = name.clone();
                match pf_project::save_preset_with(&name, &i, &self.project().assets) {
                    Ok(_) => {
                        self.doc.edit("Name sound", |p| {
                            if let Some(t) = p.track_mut(track.id) {
                                t.instrument.preset = name.clone();
                            }
                        });
                        self.toast(format!("Saved preset {name}"));
                        self.browser.name.clear();
                        self.browser.user = None;
                    }
                    Err(e) => self.fail(e.to_string()),
                }
            }
        });
        if self.browser.user.as_ref().is_none_or(|u| u.0 != kind) {
            self.browser.user = Some((kind, pf_project::list_presets(kind)));
        }
        let user = self.browser.user.as_ref().map(|u| u.1.clone()).unwrap_or_default();
        let user: Vec<_> = user.into_iter().filter(|e| self.matches(&[&e.name, "yours"])).collect();
        if !user.is_empty() {
            ui.label(RichText::new("Yours").strong().color(ACCENT));
        }
        for e in user {
            match row(ui, &e.name, track.instrument.preset == e.name) {
                Some(true) => self.use_user_preset(&e),
                Some(false) => match pf_project::load_preset(&e.path) {
                    Ok(l) => {
                        let mut p = Project::empty();
                        match l.install(&mut p) {
                            Ok(i) => self.try_instrument(i, &p.assets),
                            Err(e) => self.fail(e.to_string()),
                        }
                    }
                    Err(e) => self.fail(e.to_string()),
                },
                None => {}
            }
        }
        let mut last = "";
        let found: Vec<_> = pf_content::presets(kind).iter().filter(|f| self.matches(&[f.name, f.category])).collect();
        for f in found {
            if f.category != last {
                ui.label(RichText::new(f.category).strong().color(ACCENT));
                last = f.category;
            }
            match row(ui, f.name, track.instrument.preset == f.name) {
                Some(true) => {
                    self.use_instrument(f.name, |p| factory(f, p).ok_or_else(|| "the project is full".into()))
                }
                Some(false) => {
                    let mut p = Project::empty();
                    if let Some(i) = factory(f, &mut p) {
                        self.try_instrument(i, &p.assets);
                    }
                }
                None => {}
            }
        }
    }

    fn try_sample(&mut self, a: Asset) {
        let mut i = Instrument::new(InstrumentKind::Sampler);
        i.sample = Some(a.id);
        self.try_instrument(i, &[a]);
    }
    /// Play an asset on the selected track if it uses samples, or on a new sampler.
    fn use_sample(&mut self, id: AssetId, name: &str) {
        if self.track().is_none_or(|t| !t.instrument.kind.uses_sample()) {
            self.add_track(InstrumentKind::Sampler);
        }
        let t = self.view.track;
        self.doc.edit("Load sample", |p| {
            if let Some(t) = p.track_mut(t) {
                t.instrument.sample = Some(id);
                t.instrument.preset = name.into();
            }
        });
    }

    fn samples(&mut self, ui: &mut Ui) {
        if ui.button("Import audio file...").on_hover_text("WAV, FLAC, OGG or MP3").clicked()
            && let Some(id) = self.pick_sample()
        {
            let name = self.project().asset(id).map(|a| a.name.clone()).unwrap_or_default();
            self.use_sample(id, &name);
        }
        let used = |p: &Project, id: AssetId| {
            p.tracks
                .iter()
                .any(|t| t.instrument.sample == Some(id) || t.instrument.lanes.iter().any(|l| l.sample == Some(id)))
        };
        let list: Vec<Asset> = self.project().assets.iter().filter(|a| self.matches(&[&a.name])).cloned().collect();
        if !list.is_empty() {
            ui.label(RichText::new("In this project").strong().color(ACCENT));
        }
        for a in list {
            ui.horizontal(|ui| {
                if a.data.is_some() {
                    match row(ui, &a.name, false) {
                        Some(true) => self.use_sample(a.id, &a.name),
                        Some(false) => self.try_sample(a.clone()),
                        None => {}
                    }
                } else {
                    ui.label(RichText::new(&a.name).color(BAD));
                    if ui.button("Find file...").on_hover_text("The audio of this sample is missing").clicked() {
                        self.relink(a.id);
                    }
                }
                if !used(self.project(), a.id)
                    && ui.small_button("Remove").on_hover_text("Not used by any track").clicked()
                {
                    self.doc.edit("Remove sample", |p| p.assets.retain(|x| x.id != a.id));
                }
            });
        }
        ui.label(RichText::new("Factory").strong().color(ACCENT));
        // The first preset made with a sample presents it; the rest are in Presets.
        let kinds = [InstrumentKind::Sampler, InstrumentKind::Granular];
        let mut seen = vec![];
        for f in kinds.into_iter().flat_map(pf_content::presets) {
            let Some(name) = f.sample.filter(|n| self.matches(&[n]) && !seen.contains(n)) else { continue };
            seen.push(name);
            match row(ui, name, false) {
                // A granular track takes the sample and keeps its sound.
                Some(true) if self.track().is_some_and(|t| t.instrument.kind == InstrumentKind::Granular) => {
                    let id = self.doc.edit("Add sample", |p| {
                        if p.assets.len() < MAX_ASSETS { pf_content::add_sample(p, name) } else { None }
                    });
                    if let Some(id) = id {
                        self.use_sample(id, name);
                    }
                }
                Some(true) if f.kind == InstrumentKind::Granular => {
                    self.add_track(InstrumentKind::Granular);
                    self.use_instrument(f.name, |p| factory(f, p).ok_or_else(|| "the project is full".into()));
                }
                Some(true) => {
                    if self.track().is_none_or(|t| t.instrument.kind != InstrumentKind::Sampler) {
                        self.add_track(InstrumentKind::Sampler);
                    }
                    self.use_instrument(f.name, |p| factory(f, p).ok_or_else(|| "the project is full".into()));
                }
                Some(false) => {
                    let mut p = Project::empty();
                    if let Some(i) = factory(f, &mut p) {
                        self.try_instrument(i, &p.assets);
                    }
                }
                None => {}
            }
        }
    }

    fn relink(&mut self, id: AssetId) {
        let Some(path) = rfd::FileDialog::new().add_filter("Audio", &["wav", "flac", "ogg", "mp3"]).pick_file() else {
            return;
        };
        match pf_project::import_sample(&path) {
            Ok(new) => {
                let same = self.project().asset(id).is_some_and(|a| a.hash == new.hash);
                self.doc.edit("Find sample", |p| {
                    if let Some(a) = p.assets.iter_mut().find(|a| a.id == id) {
                        a.hash = new.hash;
                        a.data = new.data;
                    }
                });
                if !same {
                    self.toast("This is a different recording from the original; it is used instead.");
                }
            }
            Err(e) => self.fail(e.to_string()),
        }
    }

    fn patterns(&mut self, ui: &mut Ui) {
        ui.label(RichText::new("Save patterns here to use them in other projects.").color(DIM));
        let (t, pid) = (self.track().cloned(), self.pattern_id());
        if let (Some(t), Some(pid)) = (&t, pid) {
            ui.horizontal(|ui| {
                ui.add(
                    TextEdit::singleline(&mut self.browser.name).hint_text("Name").desired_width(120.0).char_limit(60),
                );
                let name = self.browser.name.trim().to_string();
                if ui.add_enabled(!name.is_empty(), Button::new("Save this pattern")).clicked() {
                    match pf_project::save_pattern(&name, t, pid) {
                        Ok(_) => {
                            self.toast(format!("Saved pattern {name}"));
                            self.browser.name.clear();
                            self.browser.patterns = None;
                        }
                        Err(e) => self.fail(e.to_string()),
                    }
                }
            });
        }
        let list = self.browser.patterns.get_or_insert_with(pf_project::list_patterns).clone();
        let found: Vec<LibraryEntry> = list.iter().filter(|e| self.matches(&[&e.name])).cloned().collect();
        for e in found {
            if ui.button(&e.name).on_hover_text("Add to the selected track and scene").clicked()
                && let Some(t) = &t
            {
                let (id, scene) = (t.id, self.view.scene);
                let r = self.doc.edit("Import pattern", |p| {
                    let r = pf_project::import_pattern(&e.path, p, id)?;
                    if let Some(s) = p.scene_mut(scene) {
                        s.slots.insert(id, r.id);
                    }
                    Ok::<_, pf_project::ProjectError>(r)
                });
                match r {
                    Ok(r) if r.dropped > 0 => {
                        self.toast(format!(
                            "Added. {} locks or automation lanes do not exist on this track and were left out.",
                            r.dropped
                        ));
                    }
                    Ok(_) => {}
                    Err(e) => self.fail(e.to_string()),
                }
            }
        }
        if list.is_empty() {
            ui.label(RichText::new("Nothing saved yet.").color(DIM));
        }
    }
}

/// List row: the small button listens, the name loads.
fn row(ui: &mut Ui, name: &str, on: bool) -> Option<bool> {
    ui.horizontal(|ui| {
        let (rect, r) = ui.allocate_exact_size(vec2(20.0, 20.0), Sense::click());
        let c = rect.center();
        let ink = if r.hovered() || r.has_focus() { ACCENT } else { DIM };
        let tri = vec![c + vec2(-3.0, -5.0), c + vec2(5.0, 0.0), c + vec2(-3.0, 5.0)];
        ui.painter().add(Shape::convex_polygon(tri, ink, Stroke::NONE));
        r.widget_info(|| WidgetInfo::labeled(Role::Button, true, format!("Listen to {name}")));
        if r.on_hover_text("Listen without changing the project").clicked() {
            return Some(false);
        }
        ui.selectable_label(on, name).on_hover_text("Load into the selected track").clicked().then_some(true)
    })
    .inner
}
