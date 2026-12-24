use crate::actions::{Action, parse};
use crate::audio::Audio;
use crate::doc::Doc;
use crate::prefs::Prefs;
use crate::theme;
use crate::tracker::Entry;
use egui::Key;
use egui::*;
use pf_engine::{Command, Mode, Quant};
use pf_midi_io::{Midi, System};
use pf_model::*;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Editor {
    Steps,
    Roll,
    Tracker,
    Song,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Bottom {
    Sound,
    Mixer,
    Perform,
    Generate,
    Hidden,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tool {
    Draw,
    Select,
}

/// What to do once unsaved work has been dealt with.
#[derive(Clone, Debug, PartialEq)]
pub enum Next {
    New,
    /// A genre starter, or the demo.
    Starter(Option<Genre>),
    Open(Option<PathBuf>),
    /// A project made from a MIDI file, and what was lost on the way.
    Imported(Box<(Project, Vec<String>)>),
    Quit,
}

pub enum Dialog {
    Settings,
    Help,
    Welcome,
    Export,
    Midi(Box<crate::export::MidiImport>),
    Resample(crate::export::Resample),
    /// Something finished, with details worth reading.
    Report {
        title: String,
        intro: String,
        lines: Vec<String>,
    },
    Details,
    Unsaved(Next),
    Recover(PathBuf),
}

/// Interface state; none of it is saved in the project.
pub struct View {
    pub editor: Editor,
    pub bottom: Bottom,
    pub track: TrackId,
    pub scene: SceneId,
    pub sel: Vec<NoteId>,
    pub tool: Tool,
    /// Knob moves write step locks to the selected notes.
    pub lock_mode: bool,
    pub lane: u8,
    pub low_pitch: u8,
    pub prop: crate::steps::Prop,
    pub cursor: (usize, u32),
    /// Width of one step as last drawn.
    pub cell_w: f32,
    pub octave: i32,
    pub velocity: u8,
    pub quant: Quant,
    pub count_in: bool,
    pub rename: Option<(u64, String)>,
    /// Control shown in the automation lane, per track.
    pub auto: Option<(TrackId, Target)>,
    pub snap: u32,
    /// Length of the last note touched; new notes copy it.
    pub last_len: u32,
    pub roll_zoom: f32,
    pub roll_h: f32,
    /// Pattern the piano roll last scrolled to.
    pub roll_seen: Option<PatternId>,
    pub roll_pitch: u8,
    pub trk: crate::tracker::Cursor,
    pub trk_scroll: bool,
    pub entry: crate::tracker::Entry,
    pub advance: u32,
    pub fx_cols: usize,
    pub follow: bool,
    pub record: bool,
    pub section: Option<SectionId>,
    pub song_zoom: f32,
    pub browser: bool,
    /// Side panels have been chosen for the first window size.
    pub sized: bool,
    /// Previous instrument of a track, for comparing sounds.
    pub compare: Option<(TrackId, Instrument)>,
    /// Macro whose destinations are shown.
    pub macro_at: usize,
    /// Beat repeat stays on without a button being held.
    pub latch: bool,
    pub display: crate::scope::Display,
    /// The display was drawn in this frame and needs the audio thread's copy.
    pub scope_shown: bool,
    /// Levels of the spectrum as last drawn.
    pub spectrum: Vec<f32>,
}

pub struct App {
    pub doc: Doc,
    pub audio: Audio,
    pub prefs: Prefs,
    pub view: View,
    /// What is being performed on top of the project.
    pub live: Live,
    pub dialog: Option<Dialog>,
    pub clip: Vec<Note>,
    toasts: Vec<(String, bool, Instant)>,
    taps: Vec<Instant>,
    keys: Vec<(Key, usize, u8)>,
    autosaved: (u64, Instant),
    quitting: bool,
    pub learning: Option<Action>,
    pub controls: crate::controls::Controls,
    pub recorder: crate::midi::Recorder,
    pub generator: crate::generate::GenPanel,
    pub browser: crate::browser::Browser,
    pub export: crate::export::ExportSettings,
    pub job: Option<crate::export::Job>,
}

/// The computer keyboard as two octaves of piano keys.
const PIANO: [(Key, u8); 29] = [
    (Key::Z, 0),
    (Key::S, 1),
    (Key::X, 2),
    (Key::D, 3),
    (Key::C, 4),
    (Key::V, 5),
    (Key::G, 6),
    (Key::B, 7),
    (Key::H, 8),
    (Key::N, 9),
    (Key::J, 10),
    (Key::M, 11),
    (Key::Q, 12),
    (Key::Num2, 13),
    (Key::W, 14),
    (Key::Num3, 15),
    (Key::E, 16),
    (Key::R, 17),
    (Key::Num5, 18),
    (Key::T, 19),
    (Key::Num6, 20),
    (Key::Y, 21),
    (Key::Num7, 22),
    (Key::U, 23),
    (Key::I, 24),
    (Key::Num9, 25),
    (Key::O, 26),
    (Key::Num0, 27),
    (Key::P, 28),
];

/// Like `consume_shortcut`, but extra modifiers do not match: egui would let
/// Ctrl+Shift+Z trigger Ctrl+Z.
fn take_exact(i: &mut InputState, s: &KeyboardShortcut) -> bool {
    let before = i.events.len();
    i.events.retain(|e| {
        !matches!(e, Event::Key { key, pressed: true, modifiers, .. }
            if *key == s.logical_key && modifiers.matches_exact(s.modifiers))
    });
    i.events.len() != before
}

/// Keep arrow keys for `r` while it has focus instead of moving the focus.
pub fn own_arrows(ui: &Ui, r: &Response) {
    // The editor on screen has the keyboard unless something else took it.
    if ui.memory(|m| m.focused().is_none() && m.top_modal_layer().is_none()) {
        r.request_focus();
    }
    if r.has_focus() {
        let f = EventFilter { horizontal_arrows: true, vertical_arrows: true, ..Default::default() };
        ui.memory_mut(|m| m.set_focus_lock_filter(r.id, f));
    }
}

/// First-run project: a playable beat with nothing to load.
pub fn starting_project() -> Project {
    let mut p = Project::empty();
    let kit = crate::browser::first_sound(&mut p, InstrumentKind::Drum);
    let t = p.add_track("Drums", kit).expect("an empty project has room");
    let pid = p.tracks[0].patterns[0].id;
    for s in 0..16u32 {
        let mut hit = |lane: u8, vel: u8| {
            let mut n = Note::new(s * STEP, STEP, lane);
            n.vel = vel;
            p.add_note(t, pid, n);
        };
        if s % 4 == 0 {
            hit(0, 110);
        }
        if s % 8 == 4 {
            hit(2, 100);
        }
        match s % 4 {
            2 => hit(4, 90),
            _ => hit(3, if s % 2 == 0 { 85 } else { 60 }),
        }
    }
    p
}

impl App {
    pub fn new(ctx: &Context, open: Option<PathBuf>) -> Self {
        theme::install(ctx);
        let prefs = Prefs::load();
        ctx.set_zoom_factor(prefs.zoom);
        let mut app = Self::with_project(pf_content::demo(), prefs);
        app.audio.rescan();
        let wake = ctx.clone();
        let midi = Midi::new(System::new(), app.prefs.midi.clone(), move || wake.request_repaint());
        midi.router().set_mapped(app.prefs.controls.iter().map(|m| m.source));
        app.audio.midi = Some(midi);
        if let Some(p) = open {
            app.load(&p);
        } else if let Some(r) = pf_project::pending_recovery() {
            app.dialog = Some(Dialog::Recover(r));
        } else if app.prefs.show_welcome {
            app.dialog = Some(Dialog::Welcome);
        }
        app.audio.open(app.doc.project());
        app
    }

    /// Everything except audio and disk access, which tests do without.
    pub fn with_project(p: Project, prefs: Prefs) -> Self {
        let view = View {
            editor: Editor::Steps,
            bottom: Bottom::Sound,
            track: p.tracks.first().map_or(TrackId(0), |t| t.id),
            scene: p.scenes[0].id,
            sel: vec![],
            tool: Tool::Draw,
            lock_mode: false,
            lane: 0,
            low_pitch: 48,
            prop: crate::steps::Prop::Velocity,
            cursor: (0, 0),
            cell_w: 30.0,
            octave: 4,
            velocity: 100,
            quant: Quant::Bar,
            count_in: false,
            rename: None,
            auto: None,
            snap: STEP,
            last_len: STEP,
            roll_zoom: 1.0,
            roll_h: 14.0,
            roll_seen: None,
            roll_pitch: 67,
            trk: Default::default(),
            trk_scroll: false,
            entry: crate::tracker::Entry::Play,
            advance: 1,
            fx_cols: 1,
            follow: true,
            record: false,
            section: None,
            song_zoom: 1.0,
            browser: true,
            sized: false,
            compare: None,
            macro_at: 0,
            latch: false,
            display: Default::default(),
            scope_shown: false,
            spectrum: vec![],
        };
        Self {
            audio: Audio::new(prefs.audio(), prefs.monitor_gain()),
            doc: Doc::new(p),
            prefs,
            view,
            live: Live::default(),
            dialog: None,
            clip: vec![],
            toasts: vec![],
            taps: vec![],
            keys: vec![],
            autosaved: (0, Instant::now()),
            quitting: false,
            learning: None,
            controls: Default::default(),
            recorder: Default::default(),
            generator: Default::default(),
            browser: Default::default(),
            export: Default::default(),
            job: None,
        }
    }

    // ----- Access -----

    pub fn project(&self) -> &Project {
        self.doc.project()
    }
    pub fn track(&self) -> Option<&Track> {
        self.project().track(self.view.track)
    }
    pub fn track_index(&self) -> Option<usize> {
        self.project().tracks.iter().position(|t| t.id == self.view.track)
    }
    pub fn pattern_id(&self) -> Option<PatternId> {
        self.project().scene(self.view.scene)?.slots.get(&self.view.track).copied()
    }
    pub fn pattern(&self) -> Option<&Pattern> {
        self.track()?.pattern(self.pattern_id()?)
    }
    pub fn scene_index(&self) -> usize {
        self.project().scenes.iter().position(|s| s.id == self.view.scene).unwrap_or(0)
    }

    /// One undoable change to the visible pattern.
    pub fn edit_pattern(&mut self, label: &str, f: impl FnOnce(&mut Pattern)) {
        let (t, Some(p)) = (self.view.track, self.pattern_id()) else { return };
        self.doc.edit(label, |x| {
            if let Some(p) = x.track_mut(t).and_then(|t| t.pattern_mut(p)) {
                f(p);
                p.sort();
            }
        });
    }
    /// Continuous change to the visible pattern; see [`Doc::drag`].
    pub fn drag_pattern(&mut self, key: u64, label: &str, f: impl FnOnce(&mut Pattern)) {
        let (t, Some(p)) = (self.view.track, self.pattern_id()) else { return };
        self.doc.drag(key, label, |x| {
            if let Some(p) = x.track_mut(t).and_then(|t| t.pattern_mut(p)) {
                f(p);
                p.sort();
            }
        });
    }
    /// Notes an operation applies to: the selection, or everything.
    pub fn selected<'a>(&self, p: &'a Pattern) -> Vec<&'a Note> {
        p.notes.iter().filter(|n| self.view.sel.contains(&n.id)).collect()
    }

    /// Drop references to things that no longer exist, e.g. after undo.
    pub fn repair_view(&mut self) {
        let p = self.doc.project();
        if p.track(self.view.track).is_none() {
            self.view.track = p.tracks.first().map_or(TrackId(0), |t| t.id);
            self.view.sel.clear();
        }
        if p.scene(self.view.scene).is_none() {
            self.view.scene = p.scenes[0].id;
        }
        let ids: Vec<NoteId> = self.pattern().map(|p| p.notes.iter().map(|n| n.id).collect()).unwrap_or_default();
        self.view.sel.retain(|s| ids.contains(s));
        self.live.prune(self.doc.project());
    }

    pub fn select_track(&mut self, t: TrackId) {
        if self.view.track != t {
            self.view.track = t;
            self.view.sel.clear();
            self.view.lane = 0;
            self.view.trk.voice = 0;
            self.view.trk.field = 0;
            self.view.trk.anchor = None;
        }
    }
    pub fn select_scene(&mut self, s: SceneId) {
        self.view.scene = s;
        self.view.sel.clear();
        // While the song plays, looking at a scene must not disturb it.
        if !self.audio.song_mode() {
            let i = self.scene_index();
            self.audio.send(Command::Launch(i, self.view.quant));
        }
    }

    pub fn toast(&mut self, text: impl Into<String>) {
        self.toasts.push((text.into(), false, Instant::now()));
    }
    pub fn fail(&mut self, text: impl Into<String>) {
        self.toasts.push((text.into(), true, Instant::now()));
    }

    /// Pass the current state on to the engine and the MIDI devices.
    pub fn sync(&mut self) {
        let selected = self.track_index();
        let p = self.live.apply(self.doc.project());
        self.audio.update(&p);
        self.audio.update_midi(&p, &self.prefs.midi, selected);
    }

    // ----- Files -----

    fn replace(&mut self, p: Project, path: Option<PathBuf>) {
        self.audio.send(Command::Stop);
        self.abandon_recording();
        self.recorder.clear();
        self.live = Live::default();
        self.view.latch = false;
        self.view.macro_at = 0;
        self.doc = Doc::new(p);
        self.doc.path = path;
        self.view.scene = self.doc.project().scenes[0].id;
        self.view.track = self.doc.project().tracks.first().map_or(TrackId(0), |t| t.id);
        self.view.sel.clear();
        self.view.lane = 0;
        self.view.section = None;
        self.view.compare = None;
        self.view.trk = Default::default();
        self.generator.genre = Genre::from_name(&self.doc.project().genre).unwrap_or(self.generator.genre);
        self.set_song_mode(false);
        self.audio.looped = None;
        self.audio.send(Command::Loop(None));
        self.audio.send(Command::Launch(0, Quant::Now));
        self.autosaved = (self.doc.rev(), Instant::now());
    }
    pub fn load(&mut self, path: &Path) {
        match pf_project::load(path) {
            Ok(l) => {
                self.replace(l.project, Some(path.to_path_buf()));
                for w in l.warnings {
                    self.fail(w);
                }
            }
            Err(e) => self.fail(format!("Could not open {}: {e}", path.display())),
        }
    }
    fn dialog_for(&self) -> rfd::FileDialog {
        rfd::FileDialog::new().add_filter("Pulsefern project", &[pf_project::EXTENSION])
    }
    /// Returns whether the project is now safely on disk.
    pub fn save(&mut self, ask: bool) -> bool {
        let path = match (&self.doc.path, ask) {
            (Some(p), false) => p.clone(),
            _ => {
                let name = format!("{}.{}", self.project().name, pf_project::EXTENSION);
                let Some(mut p) = self.dialog_for().set_file_name(name).save_file() else { return false };
                if p.extension().is_none() {
                    p.set_extension(pf_project::EXTENSION);
                }
                p
            }
        };
        let mut copy = self.doc.committed().clone();
        if let Some(n) = path.file_stem() {
            copy.name = n.to_string_lossy().into_owned();
        }
        match pf_project::save(&copy, &path) {
            Ok(()) => {
                self.doc.path = Some(path.clone());
                self.doc.mark_saved();
                pf_project::clear_recovery();
                self.toast(format!("Saved {}", path.display()));
                true
            }
            Err(e) => {
                self.fail(format!("Could not save: {e}"));
                false
            }
        }
    }
    /// Go on to `next`, asking first if work would be lost.
    pub fn proceed(&mut self, next: Next) {
        if self.doc.dirty() {
            self.dialog = Some(Dialog::Unsaved(next));
        } else {
            self.finish(next);
        }
    }
    pub fn finish(&mut self, next: Next) {
        match next {
            Next::New => self.replace(starting_project(), None),
            Next::Starter(g) => {
                self.replace(g.map_or_else(pf_content::demo, pf_content::starter), None);
                self.toast(format!("Opened {}. Press Space to play.", g.map_or("the demo", Genre::name)));
            }
            Next::Open(Some(p)) => self.load(&p),
            Next::Open(None) => {
                if let Some(p) = self.dialog_for().pick_file() {
                    self.load(&p);
                }
            }
            Next::Imported(x) => {
                let (p, lost) = *x;
                let notes = p.tracks.iter().flat_map(|t| &t.patterns).map(|x| x.notes.len()).sum();
                self.replace(p, None);
                self.doc.mark_unsaved();
                self.set_song_mode(true);
                self.view.editor = Editor::Song;
                self.report_import(notes, lost);
            }
            Next::Quit => self.quitting = true,
        }
    }
    pub fn recover(&mut self, path: &Path) {
        match pf_project::load(path) {
            Ok(l) => {
                self.replace(l.project, None);
                self.doc.mark_unsaved();
                self.toast("Recovered your unsaved work. Save it to keep it.");
            }
            Err(e) => self.fail(format!("The recovery file could not be read: {e}")),
        }
    }
    fn autosave(&mut self) {
        let due = self.autosaved.1.elapsed() > Duration::from_secs(20);
        if due && self.doc.dirty() && self.doc.rev() != self.autosaved.0 {
            self.autosaved = (self.doc.rev(), Instant::now());
            let p = self.doc.committed().clone();
            std::thread::spawn(move || {
                let _ = pf_project::autosave(&p);
            });
        }
    }

    // ----- Commands -----

    pub fn shortcut(&self, a: Action) -> Option<KeyboardShortcut> {
        self.prefs.shortcuts.get(&a).and_then(|s| parse(s)).or_else(|| parse(a.default_keys()))
    }
    pub fn shortcut_text(&self, ctx: &Context, a: Action) -> String {
        self.shortcut(a).map_or_else(String::new, |s| ctx.format_shortcut(&s))
    }

    pub fn play(&mut self, tick: u64) {
        let count_in = u32::from(self.view.count_in);
        self.audio.send(Command::Play { tick, count_in });
    }
    pub fn set_song_mode(&mut self, on: bool) {
        self.audio.send(Command::SetMode(if on { Mode::Song } else { Mode::Scene }));
    }

    pub fn run(&mut self, a: Action) {
        match a {
            Action::PlayPause => {
                if self.audio.playing() {
                    self.audio.send(Command::Pause);
                } else {
                    self.play(self.audio.tick());
                }
            }
            Action::Stop => self.audio.send(Command::Stop),
            Action::Restart => self.play(0),
            Action::Metronome => {
                self.audio.metronome ^= true;
                self.audio.send(Command::Metronome(self.audio.metronome));
            }
            Action::TapTempo => self.tap(),
            Action::Panic => self.audio.send(Command::Panic),
            Action::New => self.proceed(Next::New),
            Action::Open => self.proceed(Next::Open(None)),
            Action::Save => {
                self.save(false);
            }
            Action::SaveAs => {
                self.save(true);
            }
            Action::Undo | Action::Redo => {
                let undo = a == Action::Undo;
                let label = if undo { self.doc.undo_label() } else { self.doc.redo_label() }.map(str::to_owned);
                if if undo { self.doc.undo() } else { self.doc.redo() } {
                    self.toast(format!("{}: {}", if undo { "Undid" } else { "Redid" }, label.unwrap_or_default()));
                }
                self.repair_view();
            }
            Action::Copy | Action::Cut => {
                if let Some(p) = self.pattern() {
                    let mut c: Vec<Note> = self.selected(p).into_iter().cloned().collect();
                    let first = c.iter().map(|n| n.start).min().unwrap_or(0);
                    // Keep positions relative to the grid step the selection starts in.
                    let base = first - first % p.step_ticks;
                    c.iter_mut().for_each(|n| n.start -= base);
                    if !c.is_empty() {
                        self.clip = c;
                    }
                }
                if a == Action::Cut {
                    self.run(Action::Delete);
                }
            }
            Action::Paste => self.paste(),
            Action::Duplicate => {
                let (t, s) = (self.view.track, self.view.scene);
                if self.doc.edit("Duplicate pattern", |p| p.make_unique(s, t)).is_some() {
                    self.view.sel.clear();
                }
            }
            Action::SelectAll => {
                self.view.sel = self.pattern().map(|p| p.notes.iter().map(|n| n.id).collect()).unwrap_or_default();
            }
            Action::Delete if self.view.editor == Editor::Tracker && self.view.trk.anchor.is_none() => {
                self.tracker_delete()
            }
            Action::Delete => {
                let sel = std::mem::take(&mut self.view.sel);
                if !sel.is_empty() {
                    self.edit_pattern("Delete notes", |p| p.clear(&sel));
                }
            }
            Action::TransposeUp => self.transpose(1),
            Action::TransposeDown => self.transpose(-1),
            Action::RotateLeft | Action::RotateRight => {
                let by = if a == Action::RotateLeft { -1 } else { 1 };
                let sel = self.view.sel.clone();
                self.edit_pattern("Rotate", |p| p.rotate(&sel, by));
            }
            Action::PrevTrack | Action::NextTrack => {
                let n = self.project().tracks.len();
                if let (Some(i), true) = (self.track_index(), n > 0) {
                    let j = if a == Action::PrevTrack { (i + n - 1) % n } else { (i + 1) % n };
                    let id = self.project().tracks[j].id;
                    self.select_track(id);
                }
            }
            Action::Mute | Action::Solo => {
                self.toggle_mute(self.view.track, a == Action::Solo);
            }
            Action::OctaveDown => self.view.octave = (self.view.octave - 1).max(0),
            Action::OctaveUp => self.view.octave = (self.view.octave + 1).min(8),
            Action::EditorSteps => self.view.editor = Editor::Steps,
            Action::EditorPiano => self.view.editor = Editor::Roll,
            Action::EditorTracker => self.view.editor = Editor::Tracker,
            Action::EditorSong => self.view.editor = Editor::Song,
            Action::ToggleBrowser => self.view.browser ^= true,
            Action::Record => self.view.record ^= true,
            Action::Export => self.dialog = Some(Dialog::Export),
            Action::ImportMidi => {
                if let Some(p) = rfd::FileDialog::new().add_filter("MIDI file", &["mid", "midi"]).pick_file() {
                    self.open_midi(&p);
                }
            }
            Action::Resample => {
                self.dialog = Some(Dialog::Resample(crate::export::Resample { whole: false, tail: 1.0 }));
            }
            Action::Perform => {
                let on = self.view.bottom == Bottom::Perform;
                self.view.bottom = if on { Bottom::Sound } else { Bottom::Perform };
            }
            Action::Repeat => self.view.latch ^= true,
            Action::LockMode => self.view.lock_mode ^= true,
            Action::Help => self.dialog = Some(Dialog::Help),
        }
    }

    /// Drums are never transposed by accident: lanes are not pitches.
    pub fn transpose(&mut self, by: i32) {
        let Some(t) = self.track() else { return };
        if t.instrument.is_drum() {
            self.toast("Drum lanes are not transposed. Move notes between lanes instead.");
            return;
        }
        let (lock, key, sel) = (t.scale_lock, self.project().key, self.view.sel.clone());
        self.edit_pattern("Transpose", |p| {
            if lock && by.abs() < 12 {
                p.transpose_in_key(&sel, key, by);
            } else {
                p.transpose(&sel, by);
            }
        });
    }

    fn paste(&mut self) {
        let (t, Some(pid)) = (self.view.track, self.pattern_id()) else { return };
        let Some(pat) = self.pattern() else { return };
        let (len, at) = (pat.len_ticks(), self.view.cursor.1 * pat.step_ticks);
        let drum = self.track().is_some_and(|t| t.instrument.is_drum());
        let lanes = self.track().map_or(0, |t| t.instrument.lanes.len()) as u8;
        let clip: Vec<Note> = self
            .clip
            .iter()
            .filter(|n| at + n.start < len && (!drum || n.pitch < lanes))
            .map(|n| Note { start: at + n.start, ..n.clone() })
            .collect();
        if clip.is_empty() {
            return;
        }
        self.view.sel =
            self.doc.edit("Paste notes", |p| clip.into_iter().filter_map(|n| p.add_note(t, pid, n)).collect());
    }

    fn tap(&mut self) {
        let now = Instant::now();
        if self.taps.last().is_some_and(|t| now - *t > Duration::from_secs(2)) {
            self.taps.clear();
        }
        self.taps.push(now);
        if self.taps.len() > 8 {
            self.taps.remove(0);
        }
        if self.taps.len() >= 3 {
            let span = (now - self.taps[0]).as_secs_f64() / (self.taps.len() - 1) as f64;
            let bpm = (60.0 / span * 10.0).round() / 10.0;
            self.doc.drag(1, "Tap tempo", |p| p.tempo = Tempo::from_bpm(bpm));
        }
    }

    /// Enter a note played on the computer keyboard at the step cursor when
    /// playback is stopped, or just sound it while playing.
    fn piano_keys(&mut self, ctx: &Context) {
        let entry = std::mem::replace(&mut self.view.entry, Entry::Play);
        self.midi_input(entry);
        if ctx.text_edit_focused() || self.dialog.is_some() || entry == Entry::TrackerText {
            return;
        }
        let Some(i) = self.track_index() else { return };
        let drum = self.track().is_some_and(|t| t.instrument.is_drum());
        let lanes = self.track().map_or(0, |t| t.instrument.lanes.len()) as u8;
        let (down, up): (Vec<_>, Vec<_>) = ctx.input(|inp| {
            let plain = inp.modifiers.is_none();
            (
                PIANO.iter().filter(|k| plain && inp.key_pressed(k.0)).copied().collect(),
                self.keys.iter().filter(|k| !inp.key_down(k.0)).copied().collect(),
            )
        });
        for k in up {
            self.audio.note_off(k.1, k.2);
            self.keys.retain(|x| x.0 != k.0);
        }
        for (key, semi) in down {
            if self.keys.iter().any(|k| k.0 == key) {
                continue; // key repeat
            }
            let pitch = if drum { semi } else { (self.view.octave * 12 + 12 + semi as i32).clamp(0, 127) as u8 };
            if drum && pitch >= lanes {
                continue;
            }
            let locked = self.track().is_some_and(|t| t.scale_lock) && !drum;
            let pitch = if locked { self.project().key.snap(pitch) } else { pitch };
            self.audio.note(i, pitch, self.view.velocity);
            self.keys.push((key, i, pitch));
            if drum {
                self.view.lane = pitch;
            }
            if entry == Entry::TrackerNote {
                self.tracker_enter(pitch);
            } else if self.view.record {
                self.record_note(i, pitch);
            }
        }
    }

    /// While recording, a played note lands on the nearest step of the running
    /// pattern, or at the cursor when stopped, which then moves on.
    fn record_note(&mut self, ti: usize, pitch: u8) {
        let Some((grid, steps, pid)) = self.pattern().map(|p| (p.step_ticks, p.steps, p.id)) else { return };
        let step = match self.audio.track_tick(ti) {
            Some(t) if self.playing_visible_pattern(ti) => (t + grid / 2) / grid % steps,
            Some(_) => return self.toast("The scene being played is not the one shown, so nothing was recorded."),
            None => {
                let at = self.view.cursor.1.min(steps - 1);
                self.view.cursor.1 = (at + 1) % steps;
                at
            }
        };
        if self.pattern().is_some_and(|p| p.at_step(step, pitch).is_some()) {
            return;
        }
        let (t, mut n) = (self.view.track, Note::new(step * grid, grid, pitch));
        n.vel = self.view.velocity;
        self.doc.edit("Record note", |p| p.add_note(t, pid, n));
    }

    fn shortcuts(&mut self, ctx: &Context) {
        if self.learning.is_some() || self.controls.learn.is_some() {
            return;
        }
        let typing = ctx.text_edit_focused();
        for a in Action::ALL {
            let Some(s) = self.shortcut(*a) else { continue };
            // Plain keys belong to the text field while one is being edited.
            let takes_text = s.modifiers.is_none() || s.modifiers == Modifiers::SHIFT;
            let edits_text = matches!(
                a,
                Action::Copy | Action::Cut | Action::Paste | Action::SelectAll | Action::Undo | Action::Redo
            );
            if typing && (takes_text || edits_text) {
                continue;
            }
            if ctx.input_mut(|i| take_exact(i, &s)) {
                self.run(*a);
            }
        }
        // The platform reports these as events rather than key presses.
        if !typing {
            let mut acts = vec![];
            ctx.input(|i| {
                for e in &i.events {
                    match e {
                        Event::Copy => acts.push(Action::Copy),
                        Event::Cut => acts.push(Action::Cut),
                        Event::Paste(_) => acts.push(Action::Paste),
                        _ => {}
                    }
                }
            });
            acts.into_iter().for_each(|a| self.run(a));
        }
    }

    fn show_toasts(&mut self, ctx: &Context) {
        self.toasts.retain(|t| t.2.elapsed() < Duration::from_secs(if t.1 { 10 } else { 3 }));
        if self.toasts.is_empty() {
            return;
        }
        let mut gone = None;
        Area::new(Id::unique("toasts")).order(Order::Foreground).anchor(Align2::RIGHT_BOTTOM, vec2(-14.0, -14.0)).show(
            ctx,
            |ui| {
                for (i, (text, bad, _)) in self.toasts.iter().enumerate() {
                    let edge = if *bad { theme::BAD } else { theme::LINE };
                    Frame::new()
                        .fill(theme::RAISED)
                        .stroke(Stroke::new(1.0, edge))
                        .corner_radius(6.0)
                        .inner_margin(10.0)
                        .show(ui, |ui| {
                            ui.set_max_width(420.0);
                            ui.horizontal(|ui| {
                                ui.label(text);
                                if *bad && ui.small_button("Dismiss").clicked() {
                                    gone = Some(i);
                                }
                            });
                        });
                }
            },
        );
        if let Some(i) = gone {
            self.toasts.remove(i);
        }
        ctx.request_repaint_after(Duration::from_millis(300));
    }

    /// One frame of the whole interface.
    pub fn frame(&mut self, ui: &mut Ui) {
        let ctx = ui.ctx().clone();
        let window = ctx.content_rect().size();
        if !std::mem::replace(&mut self.view.sized, true) {
            self.view.browser = window.x >= 1100.0;
        }
        self.shortcuts(&ctx);
        // A held button switches the repeat back on while the panel is drawn.
        self.live.repeating = self.view.latch || self.controls.repeat.is_some();
        self.view.scope_shown = false;
        self.piano_keys(&ctx);
        Panel::top("transport").show(ui, |ui| self.transport(ui));
        Panel::left("tracks")
            .resizable(true)
            .default_size(226.0)
            .size_range(180.0..=360.0)
            .show(ui, |ui| self.tracks(ui));
        if self.view.browser {
            Panel::right("browser")
                .resizable(true)
                .default_size(250.0)
                .size_range(210.0..=420.0)
                .show(ui, |ui| self.browser(ui));
        }
        if self.view.bottom != Bottom::Hidden {
            Panel::bottom("bottom")
                .resizable(true)
                .default_size(290.0)
                .size_range(150.0..=(window.y * 0.42).clamp(150.0, 460.0))
                .show(ui, |ui| match self.view.bottom {
                    Bottom::Sound => self.sound(ui),
                    Bottom::Mixer => self.mixer(ui),
                    Bottom::Perform => self.perform(ui),
                    Bottom::Generate => self.generator_panel(ui),
                    Bottom::Hidden => {}
                });
        }
        CentralPanel::default().frame(Frame::new().fill(theme::BG).inner_margin(8.0)).show(ui, |ui| self.editor(ui));
        self.dialogs(&ctx);
        self.learn_banner(&ctx);
        self.export_progress(&ctx);
        if !self.view.scope_shown {
            self.audio.stop_scope();
        }
        self.show_toasts(&ctx);

        let held = ctx.input(|i| i.pointer.any_down());
        if ctx.input(|i| i.pointer.any_released()) {
            self.doc.end_gesture();
        }
        self.doc.settle(held);
        self.repair_view();
    }
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut Ui, _: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        if ctx.input(|i| i.viewport().close_requested()) && !self.quitting {
            if self.doc.dirty() {
                ctx.send_viewport_cmd(ViewportCommand::CancelClose);
                self.dialog = Some(Dialog::Unsaved(Next::Quit));
            } else {
                self.quitting = true;
            }
        }
        self.frame(ui);
        self.sync();
        self.autosave();
        if self.quitting {
            ctx.send_viewport_cmd(ViewportCommand::Close);
        }
        // The audio clock never depends on this; it only paces the display.
        ctx.request_repaint_after(Duration::from_millis(if self.audio.playing() { 16 } else { 60 }));
    }
    fn on_exit(&mut self) {
        self.audio.send(Command::Stop);
        // Ends whatever still sounds on external equipment.
        self.audio.midi = None;
        // Leaving deliberately, saved or discarded, means there is nothing to recover.
        pf_project::clear_recovery();
        let _ = self.prefs.save();
    }
}
