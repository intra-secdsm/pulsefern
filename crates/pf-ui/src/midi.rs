//! MIDI devices in the interface: settings, what a track sends, recording
//! played notes and the state of the external clock.
use crate::app::*;
use crate::theme::*;
use crate::tracker::Entry;
use crate::widgets::*;
use egui::*;
use pf_engine::{Played, SyncState};
use pf_model::*;
use std::sync::atomic::Ordering::Relaxed;
use std::time::{Duration, Instant};

const PORT_NAMES: [&str; MIDI_PORTS] = ["A", "B", "C", "D"];

/// A key that is being held while recording.
struct Take {
    id: u32,
    track: TrackId,
    pattern: PatternId,
    /// Tick in the pattern at which it was heard to begin.
    start: f64,
    pitch: u8,
    vel: u8,
    tick: u64,
}

/// A recorded note that must wait: written at once it would sound again,
/// because the playhead has not reached it yet.
struct Due {
    at: Instant,
    track: TrackId,
    pattern: PatternId,
    note: Note,
}

#[derive(Default)]
pub struct Recorder {
    takes: Vec<Take>,
    due: Vec<Due>,
    /// Keys held during step entry, and the step they share.
    chord: (Vec<u32>, u32),
}

impl Recorder {
    pub fn clear(&mut self) {
        *self = Self::default();
    }
}

/// How a played note is written down. Returns its start and length, and by
/// how many ticks the start was moved later.
pub fn written(p: &Pattern, start: f64, len: f64, to_grid: bool, swing: Swing, bar: u32) -> Option<(u32, u32, f64)> {
    let (grid, whole) = (p.step_ticks as f64, p.len_ticks() as f64);
    if start < 0.0 {
        // Played during the count-in: a little early means on the first beat.
        return (start > -(PPQ as f64) / 2.0).then(|| {
            let len = if to_grid { (len / grid).round().max(1.0) * grid } else { len };
            (0, len.clamp(30.0, whole) as u32, -start)
        });
    }
    let start = start % whole;
    // The grid of the pattern is straight; swing is applied when it plays.
    let straight = swing.unwarp(start as u64, bar) as f64;
    let (at, len) = if to_grid {
        ((straight / grid).round() * grid, (len / grid).round().max(1.0) * grid)
    } else {
        (straight, len)
    };
    let sounds = swing.warp(at as u64, bar) as f64;
    Some(((at % whole) as u32, len.clamp(30.0, whole) as u32, (sounds - start).max(0.0)))
}

impl App {
    /// Take in everything that MIDI devices did since the last frame.
    pub fn midi_input(&mut self, entry: Entry) {
        let events = self.audio.midi.as_ref().map(|m| m.events().collect()).unwrap_or_default();
        self.control_events(events);
        while let Some(p) = self.audio.played() {
            self.note_played(p, entry);
        }
        let now = Instant::now();
        while let Some(i) = self.recorder.due.iter().position(|d| d.at <= now) {
            let d = self.recorder.due.remove(i);
            self.write_note(d.track, d.pattern, d.note);
        }
    }

    pub fn note_played(&mut self, m: Played, entry: Entry) {
        if !pf_midi_io::is_device_note(m.id) {
            return; // from the computer keyboard, which is handled where it is read
        }
        if m.vel == 0 {
            self.recorder.chord.0.retain(|i| *i != m.id);
            if let Some(i) = self.recorder.takes.iter().position(|t| t.id == m.id) {
                let t = self.recorder.takes.remove(i);
                self.finish_take(t, m.tick);
            }
            return;
        }
        let Some((track, drum)) = self.project().tracks.get(m.track as usize).map(|t| (t.id, t.instrument.is_drum()))
        else {
            return;
        };
        let selected = track == self.view.track;
        if drum && selected {
            self.view.lane = m.pitch;
        }
        if entry == Entry::TrackerNote && selected {
            let vel = std::mem::replace(&mut self.view.velocity, m.vel);
            self.tracker_enter(m.pitch);
            self.view.velocity = vel;
            return;
        }
        if !self.view.record {
            return;
        }
        let Some((pattern, tick)) = m.at else {
            if self.audio.playing() {
                self.toast("This track has no pattern in the scene being played, so nothing was recorded.");
            } else if selected {
                self.step_entry(m);
            }
            return;
        };
        // What was played goes with what was heard, and that had left the
        // engine a buffer earlier.
        let late = m.waited as f64 + self.audio.block_seconds() + self.prefs.midi.late_ms as f64 / 1e3;
        let start = tick as f64 - late * self.audio.ticks_per_second(self.project().tempo);
        let start = if tick >= 0 && start < 0.0 {
            let len = self.project().tracks[m.track as usize].pattern(pattern).map_or(0, Pattern::len_ticks);
            start + len as f64
        } else {
            start
        };
        self.recorder.takes.retain(|t| t.id != m.id);
        self.recorder.takes.push(Take { id: m.id, track, pattern, start, pitch: m.pitch, vel: m.vel, tick: m.tick });
    }

    fn finish_take(&mut self, t: Take, end: u64) {
        let p = self.project();
        let Some(track) = p.track(t.track) else { return };
        let Some(pat) = track.pattern(t.pattern) else { return };
        let held = end.wrapping_sub(t.tick) as f64;
        let len = if track.instrument.is_drum() { pat.step_ticks as f64 } else { held };
        let w = written(pat, t.start, len, self.prefs.midi.to_grid, p.swing, p.sig.bar_ticks());
        let Some((start, len, later)) = w else { return };
        let mut note = Note::new(start, len, t.pitch);
        note.vel = t.vel;
        if later > held {
            let s = (later - held) / self.audio.ticks_per_second(p.tempo) + 0.05;
            let at = Instant::now() + Duration::from_secs_f64(s.clamp(0.0, 10.0));
            self.recorder.due.push(Due { at, track: t.track, pattern: t.pattern, note });
        } else {
            self.write_note(t.track, t.pattern, note);
        }
    }

    fn write_note(&mut self, track: TrackId, pattern: PatternId, note: Note) {
        let Some(p) = self.project().track(track).and_then(|t| t.pattern(pattern)) else { return };
        if p.notes.iter().any(|n| n.pitch == note.pitch && n.start == note.start) {
            return;
        }
        if p.notes.len() >= MAX_NOTES {
            return self.fail("The pattern is full, so the note was not recorded.");
        }
        self.doc.drag(90, "Record notes", |p| {
            p.add_note(track, pattern, note);
        });
    }

    /// With playback stopped, notes go to the cursor. Keys pressed together
    /// share a step.
    fn step_entry(&mut self, m: Played) {
        let Some((grid, steps, pid)) = self.pattern().map(|p| (p.step_ticks, p.steps, p.id)) else { return };
        if self.recorder.chord.0.is_empty() {
            self.recorder.chord.1 = self.view.cursor.1.min(steps - 1);
            self.view.cursor.1 = (self.recorder.chord.1 + 1) % steps;
        }
        self.recorder.chord.0.push(m.id);
        let mut n = Note::new(self.recorder.chord.1.min(steps - 1) * grid, grid, m.pitch);
        n.vel = m.vel;
        self.write_note(self.view.track, pid, n);
    }

    // ----- Track -----

    /// Where a track sends its notes besides its own sound.
    pub fn midi_out_panel(&mut self, ui: &mut Ui, track: &Track) {
        let i = self.track_index().unwrap_or(0);
        crate::generate::section(ui, "MIDI output", |ui| {
            ui.horizontal_wrapped(|ui| {
                let mut m = track.midi;
                let tip = "Send this track's notes to external equipment or another program";
                if lamp(ui, "Send", m.is_some(), GOOD, tip).clicked() {
                    // Drums are on channel 10 almost everywhere.
                    let channel = if track.instrument.is_drum() { 9 } else { 0 };
                    m = if m.is_some() { None } else { Some(MidiSend { port: 0, channel, sound: true }) };
                }
                if let Some(s) = &mut m {
                    let device = |p: usize| match &self.prefs.midi.outputs[p] {
                        Some(d) => format!("{}: {d}", PORT_NAMES[p]),
                        None => format!("{}: not assigned", PORT_NAMES[p]),
                    };
                    combo(ui, "MIDI port", 210.0, device(s.port as usize), |ui| {
                        for p in 0..MIDI_PORTS {
                            ui.selectable_value(&mut s.port, p as u8, device(p));
                        }
                    });
                    combo(ui, "MIDI channel", 92.0, format!("Channel {}", s.channel + 1), |ui| {
                        for c in 0..16 {
                            ui.selectable_value(&mut s.channel, c, format!("Channel {}", c + 1));
                        }
                    });
                    let tip = "Also play the track's own instrument. Exports leave out tracks without it.";
                    if lamp(ui, "Own sound", s.sound, GOOD, tip).clicked() {
                        s.sound ^= true;
                    }
                    let wanted = &self.prefs.midi.outputs[s.port as usize % MIDI_PORTS];
                    let problem = match (wanted, &self.audio.midi) {
                        (None, _) => Some(format!("Port {} has no device.", PORT_NAMES[s.port as usize % MIDI_PORTS])),
                        (Some(d), Some(midi)) if !midi.info().outputs.iter().any(|o| o.open && o.name == *d) => {
                            Some(format!("{d} is not connected."))
                        }
                        _ => None,
                    };
                    if let Some(text) = problem {
                        ui.label(RichText::new(text).color(WARN));
                    }
                    if ui.button("Devices...").clicked() {
                        self.dialog = Some(Dialog::Settings);
                    }
                }
                if m != track.midi {
                    self.doc.edit("MIDI output", |p| p.tracks[i].midi = m);
                }
            });
        });
    }

    // ----- Transport -----

    /// Tempo of the clock being followed, in place of the project's own.
    /// Returns whether it was shown.
    pub fn external_tempo(&mut self, ui: &mut Ui) -> bool {
        let Some(name) = self.prefs.midi.clock_in.clone() else { return false };
        let Some(t) = self.audio.telemetry() else { return false };
        let s = &t.midi;
        let state = s.state();
        if state == SyncState::Off {
            return false;
        }
        let bpm = s.bpm.get();
        let (text, color, what) = match state {
            SyncState::Running => (format!("{bpm:.1}"), GOOD, "Following"),
            SyncState::Ready => (format!("{bpm:.1}"), ACCENT, "Receiving clock and ready to start with"),
            _ => ("no clock".into(), WARN, "Waiting for clock from"),
        };
        let tip = format!(
            "{what} {name}.\nPlay waits for the next clock pulse.\nThe project's own tempo of {:.2} BPM is used again when Follow clock is set to nothing in Settings.\n\nClick for settings.",
            self.project().tempo.bpm()
        );
        ui.label(RichText::new("EXT").strong().color(color));
        let b = Button::new(RichText::new(text).color(color)).min_size(vec2(52.0, 0.0));
        if ui.add(b).on_hover_text(tip).clicked() {
            self.dialog = Some(Dialog::Settings);
        }
        true
    }

    // ----- Settings -----

    pub fn midi_settings(&mut self, ui: &mut Ui) {
        ui.add_space(8.0);
        ui.label(RichText::new("MIDI devices").strong().color(ACCENT));
        let Some(midi) = &self.audio.midi else {
            ui.label(RichText::new("MIDI is not running.").color(DIM));
            return;
        };
        let info = midi.info();
        let active: Vec<bool> =
            info.inputs.iter().map(|p| midi.quiet_for(p).is_some_and(|q| q < Duration::from_millis(200))).collect();
        if let Some(e) = &info.error {
            ui.label(RichText::new(format!("MIDI is not available: {e}")).color(BAD));
        }
        let mut c = self.prefs.midi.clone();
        ui.label(RichText::new("Inputs play and record; devices are found while the program runs.").color(DIM));
        if info.inputs.is_empty() {
            ui.label("No MIDI input is connected.");
        }
        Grid::new("midi inputs").num_columns(3).spacing([16.0, 4.0]).show(ui, |ui| {
            for (p, active) in info.inputs.iter().zip(active) {
                let mut one = c.input(&p.name);
                let before = one.clone();
                ui.horizontal(|ui| {
                    let (rect, r) = ui.allocate_exact_size(vec2(10.0, 10.0), Sense::hover());
                    ui.painter().circle_filled(rect.center(), 4.0, if active { GOOD } else { WELL });
                    r.on_hover_text("Lights up when something arrives");
                    ui.checkbox(&mut one.on, &p.name);
                });
                let name = |c: Option<u8>| c.map_or("All channels".into(), |c| format!("Channel {}", c + 1));
                combo(ui, &format!("Channel of {}", p.name), 110.0, name(one.channel), |ui| {
                    for x in std::iter::once(None).chain((0..16).map(Some)) {
                        ui.selectable_value(&mut one.channel, x, name(x));
                    }
                });
                match &p.error {
                    Some(e) => ui.add(Label::new(RichText::new(format!("Error: {e}")).color(BAD)).truncate()),
                    None => ui.label(""),
                };
                ui.end_row();
                if one != before {
                    c.set_input(one);
                }
            }
        });
        Grid::new("midi options").num_columns(2).spacing([16.0, 6.0]).show(ui, |ui| {
            ui.label("Keys play");
            let names = ["The selected track", "Channel 1 the first track, 2 the second..."];
            combo(ui, "Keys play", 290.0, names[usize::from(c.by_channel)], |ui| {
                ui.selectable_value(&mut c.by_channel, false, names[0]);
                ui.selectable_value(&mut c.by_channel, true, names[1]);
            });
            ui.end_row();
            ui.label("Drum pads");
            let names = ["General MIDI (kick on C2, snare on D2...)", "Lanes in order, upwards from C2"];
            combo(ui, "Drum pads", 290.0, names[usize::from(c.pads_in_order)], |ui| {
                ui.selectable_value(&mut c.pads_in_order, false, names[0]);
                ui.selectable_value(&mut c.pads_in_order, true, names[1]);
            });
            ui.end_row();
            ui.label("Pitch wheel");
            ui.add(DragValue::new(&mut c.bend_range).range(1..=24).speed(0.05).prefix("+/- ").suffix(" semitones"));
            ui.end_row();
            ui.label("Recording");
            ui.horizontal(|ui| {
                ui.checkbox(&mut c.to_grid, "Move notes to the grid");
                ui.add(DragValue::new(&mut c.late_ms).range(0.0..=200.0).speed(0.2).max_decimals(1).suffix(" ms"))
                    .on_hover_text("Recorded notes are moved earlier by this, on top of the audio buffer. Raise it if recordings end up late.");
                ui.label("earlier");
            });
            ui.end_row();
        });

        ui.add_space(6.0);
        ui.label(
            RichText::new("Outputs. Tracks send to a port; choose here which device it is on this computer.")
                .color(DIM),
        );
        Grid::new("midi outputs").num_columns(4).spacing([16.0, 4.0]).show(ui, |ui| {
            for (i, port) in PORT_NAMES.iter().enumerate() {
                ui.label(format!("Port {port}"));
                let now = c.outputs[i].clone();
                combo(ui, &format!("Device of port {port}"), 250.0, now.as_deref().unwrap_or("None"), |ui| {
                    ui.selectable_value(&mut c.outputs[i], None, "None");
                    for o in &info.outputs {
                        ui.selectable_value(&mut c.outputs[i], Some(o.name.clone()), &o.name);
                    }
                });
                ui.add_enabled(now.is_some(), Checkbox::new(&mut c.clock_out[i], "Send clock"))
                    .on_hover_text("Clock, start, stop and position, so that the device plays in time");
                let found = info.outputs.iter().find(|o| Some(&o.name) == now.as_ref());
                match (now.is_some(), found) {
                    (true, None) => ui.label(RichText::new("Not connected").color(WARN)),
                    (_, Some(o)) if o.error.is_some() => {
                        ui.label(RichText::new(o.error.clone().unwrap_or_default()).color(BAD))
                    }
                    _ => ui.label(""),
                };
                ui.end_row();
            }
        });

        ui.add_space(6.0);
        Grid::new("midi sync").num_columns(2).spacing([16.0, 6.0]).show(ui, |ui| {
            ui.label("Follow clock");
            let now = c.clock_in.clone();
            combo(ui, "Follow clock", 290.0, now.as_deref().unwrap_or("None: keep our own time"), |ui| {
                ui.selectable_value(&mut c.clock_in, None, "None: keep our own time");
                for p in &info.inputs {
                    ui.selectable_value(&mut c.clock_in, Some(p.name.clone()), &p.name);
                }
            });
            ui.end_row();
            ui.label("Play ahead of it");
            ui.add(DragValue::new(&mut c.ahead_ms).range(-100.0..=200.0).speed(0.2).max_decimals(1).suffix(" ms"))
                .on_hover_text("Raise this until both sound together. The audio buffer is already taken into account.");
            ui.end_row();
            ui.label("Delay what is sent");
            ui.add(DragValue::new(&mut c.delay_ms).range(-50.0..=200.0).speed(0.2).max_decimals(1).suffix(" ms"))
                .on_hover_text("Raise this if external equipment sounds too early, lower it if it sounds too late.");
            ui.end_row();
        });
        if let Some(t) = self.audio.telemetry() {
            let s = &t.midi;
            let mut text = match s.state() {
                SyncState::Off => String::new(),
                SyncState::NoClock => "No clock is arriving. ".into(),
                SyncState::Ready => format!(
                    "Receiving {:.1} BPM, single pulses uneven by {:.2} ms. Waiting for a start. ",
                    s.bpm.get(),
                    s.jitter_ms.get()
                ),
                SyncState::Running => format!(
                    "Following {:.1} BPM. Pulses uneven by {:.2} ms, playback off by {:.2} ms. ",
                    s.bpm.get(),
                    s.jitter_ms.get(),
                    s.error_ms.get()
                ),
            };
            let lost = s.dropped.load(Relaxed);
            if lost > 0 {
                text.push_str(&format!("{lost} messages could not be sent."));
            }
            ui.label(RichText::new(text).color(DIM));
        }
        if c != self.prefs.midi {
            self.set_midi_config(c);
        }

        ui.add_space(8.0);
        ui.label(RichText::new("MIDI controls").strong().color(ACCENT));
        self.control_list(ui);
    }

    pub fn set_midi_config(&mut self, c: pf_midi_io::MidiConfig) {
        if let Some(m) = &self.audio.midi {
            m.configure(&c);
        }
        self.prefs.midi = c;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn played_notes_are_written_where_they_were_heard() {
        let p = Project::empty();
        let mut p = p;
        p.add_track("t", Instrument::new(InstrumentKind::Bass));
        let pat = &p.tracks[0].patterns[0];
        let (bar, whole) = (3_840, pat.len_ticks());
        let straight = Swing::default();
        let w = |s: f64, l: f64, g: bool, sw: Swing| written(pat, s, l, g, sw, bar);
        assert_eq!(w(250.0, 200.0, true, straight), Some((240, 240, 0.0)));
        // Early by 20 ticks: moved later, so writing it has to wait.
        assert_eq!(w(220.0, 500.0, true, straight), Some((240, 480, 20.0)));
        assert_eq!(w(250.0, 200.0, false, straight), Some((250, 200, 0.0)));
        // Just before the loop point belongs to the first step.
        assert_eq!(w(whole as f64 - 15.0, 100.0, true, straight), Some((0, 240, 15.0)));
        // Around a count-in.
        assert_eq!(w(-30.0, 100.0, true, straight), Some((0, 240, 30.0)));
        assert_eq!(w(-900.0, 100.0, true, straight), None);
        // Lengths are counted from the first beat on.
        assert_eq!(w(-384.0, 963.0, false, straight), Some((0, 963, 384.0)));
        // With strong swing the second sixteenth is heard at tick 360.
        let swing = Swing { permille: 750, unit: SwingUnit::Sixteenth };
        assert_eq!(w(365.0, 100.0, true, swing).map(|x| x.0), Some(240));
        assert_eq!(w(360.0, 100.0, false, swing).map(|x| x.0), Some(240));
    }
}
