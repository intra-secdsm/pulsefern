//! WAV export on a worker thread.
use crate::app::*;
use crate::theme::*;
use crate::widgets::*;
use egui::*;
use pf_engine::RenderOptions;
use pf_model::*;
use pf_project::WavFormat;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering::Relaxed};
use std::sync::mpsc::{Receiver, channel};
use std::sync::{Arc, Mutex};

/// The render is held in memory; at 96 kHz this is about 2.8 GB.
const MAX_FRAMES: u64 = 48_000 * 3600 * 2;

pub struct ExportSettings {
    pub rate: u32,
    pub bits: WavFormat,
    pub tail: f32,
    /// Bars of the current scene, or `None` for the song.
    pub scene_bars: Option<u32>,
}

impl Default for ExportSettings {
    fn default() -> Self {
        Self { rate: 48_000, bits: WavFormat::Pcm24, tail: 3.0, scene_bars: None }
    }
}

pub struct Job {
    progress: Arc<AtomicU32>,
    cancel: Arc<AtomicBool>,
    done: Mutex<Receiver<Result<String, String>>>,
}

/// The project as it should be rendered: a scene is moved to the front and the
/// arrangement removed.
fn prepare(p: &Project, scene: SceneId, bars: Option<u32>) -> Project {
    let mut p = p.clone();
    if bars.is_some() {
        p.song.clear();
        if let Some(i) = p.scenes.iter().position(|s| s.id == scene) {
            p.scenes.swap(0, i);
        }
    }
    p
}

pub fn render_to_file(
    p: &Project,
    o: &RenderOptions,
    bits: WavFormat,
    path: &std::path::Path,
    progress: impl FnMut(f32) -> bool,
) -> Result<String, String> {
    let frames = pf_engine::music_frames(p, o) + (o.tail_seconds * o.rate as f32) as u64;
    if frames > MAX_FRAMES {
        return Err("This is over an hour of audio. Export a shorter part.".into());
    }
    let r = pf_engine::render(p, o, progress).ok_or("Export canceled.")?;
    let w =
        pf_project::write_wav(path, &r.frames, o.rate, bits, bits == WavFormat::Pcm16).map_err(|e| e.to_string())?;
    let mut text = format!("Exported {} ({:.1} s", path.display(), r.frames.len() as f64 / o.rate as f64);
    if w.peak > 0.0 {
        text += &format!(", peak {:.1} dB", 20.0 * w.peak.log10());
    }
    text += ")";
    if w.clipped > 0 {
        text += &format!(". {} samples were too loud and got clipped; lower the master volume.", w.clipped);
    }
    if r.dropped > 0 {
        text += &format!(". {} events were dropped because the project is too dense.", r.dropped);
    }
    Ok(text)
}

impl App {
    fn start_export(&mut self, path: PathBuf) {
        let e = &self.export;
        let o = RenderOptions { rate: e.rate, tail_seconds: e.tail, scene_bars: e.scene_bars.unwrap_or(1) };
        let (bits, p) = (e.bits, prepare(self.project(), self.view.scene, e.scene_bars));
        let (progress, cancel) = (Arc::new(AtomicU32::new(0)), Arc::new(AtomicBool::new(false)));
        let (tx, rx) = channel();
        let (a, b) = (progress.clone(), cancel.clone());
        std::thread::spawn(move || {
            let r = render_to_file(&p, &o, bits, &path, |x| {
                a.store(x.to_bits(), Relaxed);
                !b.load(Relaxed)
            });
            let _ = tx.send(r);
        });
        self.job = Some(Job { progress, cancel, done: Mutex::new(rx) });
    }

    /// Progress window; keeps running while the user goes on editing.
    pub fn export_progress(&mut self, ctx: &Context) {
        let Some(j) = &self.job else { return };
        let r = j.done.lock().ok().and_then(|d| match d.try_recv() {
            Err(std::sync::mpsc::TryRecvError::Empty) => None,
            Err(_) => Some(Err("The export stopped unexpectedly.".into())),
            Ok(r) => Some(r),
        });
        match r {
            None => {
                let v = f32::from_bits(j.progress.load(Relaxed));
                Window::new("Exporting")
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
            }
            Some(r) => {
                self.job = None;
                match r {
                    Ok(t) => self.toast(t),
                    Err(e) => self.fail(e),
                }
            }
        }
    }

    /// Returns true when the dialog should close.
    pub fn export_dialog(&mut self, ui: &mut Ui) -> bool {
        ui.heading("Export WAV");
        let has_song = !self.project().song.is_empty();
        if !has_song && self.export.scene_bars.is_none() {
            self.export.scene_bars = Some(self.project().scene_bars(self.view.scene).max(8));
        }
        let scene = self.project().scene(self.view.scene).map_or(String::new(), |s| s.name.clone());
        ui.horizontal(|ui| {
            let song = self.export.scene_bars.is_none();
            if ui
                .add_enabled(has_song, RadioButton::new(song, "Whole song"))
                .on_disabled_hover_text("The Song view is empty")
                .clicked()
            {
                self.export.scene_bars = None;
            }
            if ui.radio(!song, format!("Scene \"{scene}\"")).clicked() && song {
                self.export.scene_bars = Some(self.project().scene_bars(self.view.scene).max(8));
            }
            if let Some(b) = &mut self.export.scene_bars {
                ui.add(DragValue::new(b).range(1..=1024).suffix(" bars"));
            }
        });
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
            });
            ui.end_row();
            ui.label("Tail");
            ui.add(DragValue::new(&mut self.export.tail).range(0.0..=30.0).speed(0.1).suffix(" s"))
                .on_hover_text("Time after the last bar for reverb and delay to fade");
            ui.end_row();
        });
        ui.label(
            RichText::new("The export uses the same engine as playback. The listening level does not affect it.")
                .color(DIM),
        );
        ui.add_space(6.0);
        let mut close = false;
        ui.horizontal(|ui| {
            if ui.add_enabled(self.job.is_none(), Button::new("Export...")).clicked() {
                let name = format!("{}.wav", self.project().name);
                if let Some(mut p) =
                    rfd::FileDialog::new().add_filter("WAV audio", &["wav"]).set_file_name(name).save_file()
                {
                    p.set_extension("wav");
                    self.start_export(p);
                    close = true;
                }
            }
            close |= ui.button("Close").clicked();
        });
        close
    }
}
