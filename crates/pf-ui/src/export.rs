//! Everything that leaves or enters as audio or MIDI: mix, stems and MIDI
//! files, and recording a track into a sample. Long work runs on a thread.
use crate::app::*;
use crate::theme::*;
use crate::widgets::*;
use egui::*;
use pf_engine::{Bounce, RenderOptions};
use pf_export::{Done, Extras, write_mix, write_stems};
use pf_model::*;
use pf_project::{MidiFile, MidiScope, WavFormat};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering::Relaxed};
use std::sync::mpsc::{Receiver, TryRecvError, channel};
use std::sync::{Arc, Mutex};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Mix,
    Stems,
    Midi,
}

/// Which music to export.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Range {
    Song,
    /// First bar, counted from zero, and number of bars.
    Bars(u32, u32),
    /// The current scene, repeated for this many bars.
    Scene(u32),
    /// One pass of the current pattern; only for MIDI.
    Pattern,
}

pub struct ExportSettings {
    pub kind: Kind,
    pub rate: u32,
    pub bits: WavFormat,
    pub tail: f32,
    pub range: Range,
    pub extras: Extras,
    pub swing: bool,
}

impl Default for ExportSettings {
    fn default() -> Self {
        Self {
            kind: Kind::Mix,
            rate: 48_000,
            bits: WavFormat::Pcm24,
            tail: 3.0,
            range: Range::Song,
            extras: Extras { returns: true, mix: true },
            swing: true,
        }
    }
}

/// What a finished job leaves to do on the interface thread.
enum Outcome {
    Text(String),
    /// A recording, to be added to this scene in place of this track.
    Sample(SceneId, Option<TrackId>, Box<Asset>),
}

pub struct Job {
    title: &'static str,
    progress: Arc<AtomicU32>,
    cancel: Arc<AtomicBool>,
    done: Mutex<Receiver<Result<Outcome, String>>>,
}

/// Choices in the dialog for recording into a sample.
pub struct Resample {
    pub whole: bool,
    pub tail: f32,
}

/// Choices in the dialog for a MIDI file that has been read.
pub struct MidiImport {
    pub file: MidiFile,
    /// Put this track of the file into the current pattern, or make a project.
    pub into: Option<usize>,
}

/// The project as it should be rendered: a scene is moved to the front and the
/// arrangement removed.
fn prepare(p: &Project, scene: SceneId, range: Range) -> Project {
    let mut p = p.clone();
    if matches!(range, Range::Scene(_)) {
        p.song.clear();
        if let Some(i) = p.scenes.iter().position(|s| s.id == scene) {
            p.scenes.swap(0, i);
        }
    }
    p
}

fn describe(d: &Done, what: String) -> String {
    let mut text = format!("Exported {what} ({:.1} s", d.seconds());
    let peak = d.files.iter().fold(0.0f32, |m, f| m.max(f.report.peak));
    if d.files.len() == 1 && peak > 0.0 {
        text += &format!(", peak {:.1} dB", 20.0 * peak.log10());
    }
    text += ").";
    for w in d.warnings() {
        text += &format!("\n{w}");
    }
    text
}

impl App {
    fn start_job(
        &mut self,
        title: &'static str,
        work: impl FnOnce(&mut dyn FnMut(f32) -> bool) -> Result<Outcome, String> + Send + 'static,
    ) {
        let (progress, cancel) = (Arc::new(AtomicU32::new(0)), Arc::new(AtomicBool::new(false)));
        let (tx, rx) = channel();
        let (a, b) = (progress.clone(), cancel.clone());
        std::thread::spawn(move || {
            let r = work(&mut |x| {
                a.store(x.to_bits(), Relaxed);
                !b.load(Relaxed)
            });
            let _ = tx.send(r);
        });
        self.job = Some(Job { title, progress, cancel, done: Mutex::new(rx) });
    }

    /// The project as an export has it: live changes count once saved.
    pub fn start_export(&mut self, path: PathBuf) {
        let e = &self.export;
        let mut o = RenderOptions { rate: e.rate, tail_seconds: e.tail, ..Default::default() };
        match e.range {
            Range::Bars(first, n) => o.part = Some((first, n)),
            Range::Scene(n) => o.scene_bars = n,
            Range::Song | Range::Pattern => {}
        }
        let (bits, extras, stems) = (e.bits, e.extras, e.kind == Kind::Stems);
        let p = prepare(self.project(), self.view.scene, e.range);
        self.start_job("Exporting", move |progress| {
            let text = if stems {
                let (folder, d) = write_stems(&p, &o, bits, extras, &path, progress)?;
                describe(&d, format!("{} files to {}", d.files.len(), folder.display()))
            } else {
                describe(&write_mix(&p, &o, bits, &path, progress)?, path.display().to_string())
            };
            Ok(Outcome::Text(text))
        });
    }

    /// Progress window; keeps running while the user goes on editing.
    pub fn export_progress(&mut self, ctx: &Context) {
        let Some(j) = &self.job else { return };
        let r = j.done.lock().ok().and_then(|d| match d.try_recv() {
            Err(TryRecvError::Empty) => None,
            Err(_) => Some(Err(format!("{} stopped unexpectedly.", j.title))),
            Ok(r) => Some(r),
        });
        let Some(r) = r else {
            let v = f32::from_bits(j.progress.load(Relaxed));
            Window::new(j.title)
                .collapsible(false)
                .resizable(false)
                .anchor(Align2::RIGHT_TOP, vec2(-20.0, 110.0))
                .show(ctx, |ui| {
                    ui.add(ProgressBar::new(v).show_percentage().desired_width(240.0));
                    if ui.button("Cancel").clicked() {
                        j.cancel.store(true, Relaxed);
                    }
                });
            ctx.request_repaint_after(std::time::Duration::from_millis(50));
            return;
        };
        let canceled = j.cancel.load(Relaxed);
        self.job = None;
        match r {
            Ok(Outcome::Text(t)) => self.toast(t),
            Ok(Outcome::Sample(..)) if canceled => self.toast("Recording canceled."),
            Ok(Outcome::Sample(scene, source, asset)) => {
                let name = asset.name.clone();
                match self.doc.edit("Record to sample", |p| p.add_recording(scene, source, *asset)) {
                    Some(t) => {
                        self.view.scene = scene;
                        self.select_track(t);
                        self.toast(format!(
                            "\"{name}\" plays the recording in this scene. Undo brings the original back."
                        ));
                    }
                    None => self
                        .fail("The recording could not be added: the track or scene is gone, or the project is full."),
                }
            }
            Err(e) => self.fail(e),
        }
    }
    /// Another project is about to be opened: a recording has nowhere to go.
    pub fn abandon_recording(&mut self) {
        if let Some(j) = self.job.as_ref().filter(|j| j.title == "Recording") {
            j.cancel.store(true, Relaxed);
        }
    }

    /// Lines about where live changes stand, if they would be left out.
    fn unsaved_live(&mut self, ui: &mut Ui) {
        if !self.live.audible(self.doc.project()) {
            return;
        }
        ui.horizontal(|ui| {
            let text = "Live changes to macros, filter or mutes are not saved, so they are not exported.";
            ui.add(Label::new(RichText::new(text).color(WARN)).wrap());
        });
        if ui.button("Save them to the project now").clicked() {
            self.save_performance();
        }
    }

    fn range_choice(&mut self, ui: &mut Ui) {
        let p = self.project();
        let (bars, midi) = (p.song_bars(), self.export.kind == Kind::Midi);
        let scene = p.scene(self.view.scene).map_or(String::new(), |s| s.name.clone());
        let pattern = self.pattern().map(|x| x.name.clone());
        let track = self.track().map_or(String::new(), |t| t.name.clone());
        let section = self.section_index().map(|i| {
            let s = &p.song[i];
            (self.section_start(i), s.bars * s.repeats)
        });
        let usual = p.scene_bars(self.view.scene);
        let range = self.export.range;
        // Drop choices that this project or format does not have.
        self.export.range = match range {
            Range::Song | Range::Bars(..) if bars == 0 => Range::Scene(usual.max(8)),
            Range::Bars(..) if midi => Range::Song,
            Range::Pattern if !midi || pattern.is_none() => Range::Scene(usual.max(8)),
            Range::Bars(a, n) => {
                let a = a.min(bars - 1);
                Range::Bars(a, n.clamp(1, bars - a))
            }
            r => r,
        };
        let range = &mut self.export.range;
        ui.vertical(|ui| {
            let r =
                ui.add_enabled(bars > 0, RadioButton::new(*range == Range::Song, format!("Whole song, {bars} bars")));
            if r.on_disabled_hover_text("The Song view is empty").clicked() {
                *range = Range::Song;
            }
            if !midi && bars > 0 {
                ui.horizontal(|ui| {
                    let on = matches!(range, Range::Bars(..));
                    if ui.radio(on, "Part of the song").clicked() && !on {
                        let (a, n) = section.unwrap_or((0, bars.min(8)));
                        *range = Range::Bars(a, n);
                    }
                    if let Range::Bars(a, n) = range {
                        let mut first = *a + 1;
                        ui.add(DragValue::new(&mut first).range(1..=bars).prefix("from bar "));
                        *a = first - 1;
                        ui.add(DragValue::new(n).range(1..=bars - *a).suffix(" bars"));
                    }
                });
            }
            ui.horizontal(|ui| {
                let on = matches!(range, Range::Scene(_));
                if ui.radio(on, format!("Scene \"{scene}\"")).clicked() && !on {
                    *range = Range::Scene(usual.max(8));
                }
                if let (Range::Scene(n), false) = (&mut *range, midi) {
                    ui.add(DragValue::new(n).range(1..=1024).suffix(" bars"));
                }
            });
            if let (true, Some(name)) = (midi, pattern)
                && ui.radio(*range == Range::Pattern, format!("Pattern \"{name}\" of {track}")).clicked()
            {
                *range = Range::Pattern;
            }
        });
    }

    fn audio_choices(&mut self, ui: &mut Ui) {
        Grid::new("export").num_columns(2).spacing([16.0, 6.0]).show(ui, |ui| {
            ui.label("Sample rate");
            let mut rate = self.export.rate;
            combo(ui, "Export sample rate", 110.0, format!("{rate} Hz"), |ui| {
                for r in [44_100, 48_000, 88_200, 96_000] {
                    ui.selectable_value(&mut rate, r, format!("{r} Hz"));
                }
            });
            self.export.rate = rate;
            ui.end_row();
            ui.label("Format");
            ui.horizontal(|ui| {
                ui.selectable_value(&mut self.export.bits, WavFormat::Pcm24, "24-bit");
                ui.selectable_value(&mut self.export.bits, WavFormat::Pcm16, "16-bit, dithered");
                ui.selectable_value(&mut self.export.bits, WavFormat::Float, "32-bit float")
                    .on_hover_text("Never clips; meant for further work in another program");
            });
            ui.end_row();
            ui.label("Tail");
            ui.add(DragValue::new(&mut self.export.tail).range(0.0..=30.0).speed(0.1).suffix(" s"))
                .on_hover_text("Time after the last bar for reverb and delay to fade");
            ui.end_row();
        });
    }

    /// Returns true when the dialog should close.
    pub fn export_dialog(&mut self, ui: &mut Ui) -> bool {
        ui.heading("Export");
        ui.horizontal(|ui| {
            for (k, n) in [(Kind::Mix, "Mix (WAV)"), (Kind::Stems, "Stems (WAV)"), (Kind::Midi, "Notes (MIDI)")] {
                ui.selectable_value(&mut self.export.kind, k, RichText::new(n).strong());
            }
        });
        ui.add_space(4.0);
        self.range_choice(ui);
        ui.add_space(4.0);
        let kind = self.export.kind;
        if kind != Kind::Midi {
            self.audio_choices(ui);
        }
        let about = match kind {
            Kind::Mix => "The export uses the same engine as playback. The listening level does not affect it.",
            Kind::Stems => {
                let e = &mut self.export.extras;
                ui.checkbox(&mut e.returns, "Also the returns (reverb and delay)");
                ui.checkbox(&mut e.mix, "Also the finished mix");
                "One file for every track you can hear, after its effects, EQ, fader and pan. Together with the returns \
                 they add up to what enters the master channel, so they equal the mix except for what the performance \
                 filter and the master channel do. They go into a new folder."
            }
            Kind::Midi => {
                ui.checkbox(&mut self.export.swing, "Write swing into the notes");
                "Notes as they are played, with tempo, time signature and key. Sounds, step locks and automation have \
                 no place in a MIDI file; you will see a list of what was left out."
            }
        };
        ui.add(Label::new(RichText::new(about).color(DIM)).wrap());
        self.unsaved_live(ui);
        ui.add_space(6.0);
        let mut close = false;
        ui.horizontal(|ui| {
            let busy = self.job.is_some();
            let b = ui.add_enabled(!busy, Button::new("Export..."));
            if b.on_disabled_hover_text("Another export is still running").clicked() {
                close = self.choose_target(kind);
            }
            close |= ui.button("Close").clicked();
        });
        close
    }

    /// Ask where to and begin. False when the user changed their mind.
    fn choose_target(&mut self, kind: Kind) -> bool {
        let name = pf_export::file_name(&self.project().name);
        let d = rfd::FileDialog::new();
        let path = match kind {
            Kind::Mix => d.add_filter("WAV audio", &["wav"]).set_file_name(format!("{name}.wav")).save_file(),
            Kind::Stems => d.set_title("Folder to put the stems in").pick_folder(),
            Kind::Midi => d.add_filter("MIDI file", &["mid"]).set_file_name(format!("{name}.mid")).save_file(),
        };
        let Some(mut path) = path else { return false };
        match kind {
            Kind::Mix => {
                path.set_extension("wav");
                self.start_export(path);
            }
            Kind::Stems => self.start_export(path),
            Kind::Midi => {
                path.set_extension("mid");
                self.export_midi(path);
                // The report has taken the dialog's place.
                return self.dialog.is_some();
            }
        }
        true
    }

    pub fn export_midi(&mut self, path: PathBuf) {
        let scope = match self.export.range {
            Range::Scene(_) => MidiScope::Scene(self.view.scene),
            Range::Pattern => MidiScope::Pattern(self.view.scene, self.view.track),
            _ => MidiScope::Song,
        };
        match pf_project::save_midi(self.project(), scope, self.export.swing, &path) {
            Ok(m) => {
                let title = format!("Exported {} notes", m.notes);
                let intro =
                    format!("{} is written. A MIDI file cannot hold these, so they were left out:", path.display());
                self.dialog = Some(Dialog::Report { title, intro, lines: m.lost });
            }
            Err(e) => self.fail(format!("Could not export: {e}")),
        }
    }

    // ----- MIDI import -----

    pub fn open_midi(&mut self, path: &std::path::Path) {
        match pf_project::open_midi(path) {
            Ok(file) => self.dialog = Some(Dialog::Midi(Box::new(MidiImport { file, into: None }))),
            Err(e) => self.fail(format!("Could not import {}: {e}", path.display())),
        }
    }

    /// Returns true when the dialog should close.
    pub fn midi_dialog(&mut self, ui: &mut Ui, m: &mut MidiImport) -> bool {
        ui.heading("Import MIDI");
        let bars = m.file.len_ticks().div_ceil(m.file.sig.unwrap_or_default().bar_ticks() as u64);
        let tempo = m.file.tempo.map_or(String::new(), |t| format!(", {:.2} BPM", t.bpm()));
        ui.label(format!("\"{}\": {} tracks, {bars} bars{tempo}", m.file.name, m.file.tracks.len()));
        ui.add_space(4.0);
        if ui.radio(m.into.is_none(), "Open as a new project").clicked() {
            m.into = None;
        }
        let target = self.pattern().zip(self.track()).map(|(p, t)| format!("\"{}\" of {}", p.name, t.name));
        let on = m.into.is_some();
        let text = format!("Replace the notes of pattern {}", target.as_deref().unwrap_or("(none chosen)"));
        if ui.add_enabled(target.is_some(), RadioButton::new(on, text)).clicked() && !on {
            m.into = Some(0);
        }
        ui.add_space(4.0);
        ScrollArea::vertical().max_height(200.0).show(ui, |ui| {
            for (i, t) in m.file.tracks.iter().enumerate() {
                let kind = if t.drums { ", drums" } else { "" };
                let text = format!("{}, {} notes{kind}", t.name, t.notes.len());
                match &mut m.into {
                    Some(k) => {
                        if ui.radio(*k == i, text).clicked() {
                            *k = i;
                        }
                    }
                    None => {
                        ui.label(RichText::new(text).color(DIM));
                    }
                }
            }
        });
        ui.add_space(6.0);
        let mut close = false;
        ui.horizontal(|ui| {
            if ui.button("Import").clicked() {
                close = true;
                match m.into {
                    None => {
                        let (p, lost) = m.file.to_project(crate::browser::first_sound);
                        self.proceed(Next::Imported(Box::new((p, lost))));
                    }
                    Some(i) => self.import_pattern(&m.file, i),
                }
            }
            close |= ui.button("Cancel").clicked();
        });
        close
    }

    fn import_pattern(&mut self, file: &MidiFile, i: usize) {
        let (Some(t), Some(pid)) = (self.track(), self.pattern_id()) else { return };
        let id = t.id;
        let Some((pat, lost)) = file.to_pattern(i, &t.instrument, self.project().sig) else { return };
        self.view.sel.clear();
        let n = pat.notes.len();
        self.doc.edit("Import MIDI", |p| {
            if let Some(x) = p.track_mut(id).and_then(|t| t.pattern_mut(pid)) {
                (x.steps, x.step_ticks) = (pat.steps, pat.step_ticks);
                x.notes.clear();
            }
            for x in pat.notes {
                p.add_note(id, pid, x);
            }
        });
        self.report_import(n, lost);
    }
    pub fn report_import(&mut self, notes: usize, lost: Vec<String>) {
        let title = format!("Imported {notes} notes");
        if lost.is_empty() {
            self.toast(format!("{title}. Nothing was left out."));
        } else {
            let intro = "Not everything could be taken over:".into();
            self.dialog = Some(Dialog::Report { title, intro, lines: lost });
        }
    }

    // ----- Recording into a sample -----

    /// Returns true when the dialog should close.
    pub fn resample_dialog(&mut self, ui: &mut Ui, r: &mut Resample) -> bool {
        ui.heading("Record to sample");
        let scene = self.project().scene(self.view.scene).map_or(String::new(), |s| s.name.clone());
        let source = self.pattern().and(self.track()).map(|t| t.name.clone());
        r.whole |= source.is_none();
        let text = match &source {
            Some(t) => format!("{t}, one pass of its pattern"),
            None => "The selected track (it has no pattern in this scene)".into(),
        };
        if ui.add_enabled(source.is_some(), RadioButton::new(!r.whole, text)).clicked() {
            r.whole = false;
        }
        if ui.radio(r.whole, format!("Everything heard in \"{scene}\"")).clicked() {
            r.whole = true;
        }
        ui.horizontal(|ui| {
            ui.label("Tail");
            ui.add(DragValue::new(&mut r.tail).range(0.0..=10.0).speed(0.05).suffix(" s"))
                .on_hover_text("Time after the last step for notes and effects to fade");
        });
        let about = "Makes a sample of what you hear and a new sampler track that plays it in this scene. The original \
                     tracks and patterns stay as they are and only step aside in this scene. The master channel and \
                     beat repeat are not recorded, because the sample goes through them again.";
        ui.add(Label::new(RichText::new(about).color(DIM)).wrap());
        ui.add_space(6.0);
        let mut close = false;
        ui.horizontal(|ui| {
            let ready = self.job.is_none();
            if ui.add_enabled(ready, Button::new("Record")).on_disabled_hover_text("An export is running").clicked() {
                self.start_recording(r.whole, r.tail);
                close = true;
            }
            close |= ui.button("Close").clicked();
        });
        close
    }

    pub fn start_recording(&mut self, whole: bool, tail: f32) {
        let p = self.live.apply(self.doc.project()).into_owned();
        let scene = self.view.scene;
        let source = (!whole).then_some(self.view.track);
        let ticks = match source {
            Some(_) => self.pattern().map_or(0, |x| x.len_ticks()),
            None => (p.scene_bars(scene) * p.sig.bar_ticks()).min(MAX_STEPS * STEP),
        };
        let name = match source.and_then(|t| p.track(t)) {
            Some(t) => format!("{} rec", t.name),
            None => format!("{} rec", p.scene(scene).map_or("Scene", |s| &s.name)),
        };
        self.start_job("Recording", move |progress| {
            progress(0.0);
            let what = source.map_or(Bounce::Mix, Bounce::Track);
            let data = pf_engine::bounce(&p, scene, what, ticks as u64, 48_000, tail)
                .ok_or("There is nothing to record there, or it is too long for a sample.")?;
            if data.frames.iter().flatten().all(|x| x.abs() < 1e-5) {
                return Err("Nothing was recorded: this part is silent.".into());
            }
            let asset = pf_project::make_asset(&name, "Recorded in Pulsefern", data);
            Ok(Outcome::Sample(scene, source, Box::new(asset)))
        });
    }
}
