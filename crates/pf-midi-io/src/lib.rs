//! MIDI devices: finding, opening and reopening them, passing what they send
//! to the engine, and sending what the engine plays at the right moment.
//!
//! Received notes go from the driver's thread straight into the engine's
//! queue; the window is only told about them. See `docs/midi.md`.
mod device;
mod message;
mod port;
mod router;
mod sender;

pub use device::{Midi, MidiInfo, PortInfo};
pub use message::{Message, Parser};
pub use port::{Backend, InputHandler, Port, Ports, Sink, System, VIRTUAL, tidy};
pub use router::{InEvent, Router, Source, TrackRoute, is_device_note};
pub use sender::FrameClock;

use pf_model::MIDI_PORTS;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct InputConfig {
    pub name: String,
    pub on: bool,
    /// Zero-based; `None` listens to all.
    pub channel: Option<u8>,
}

impl Default for InputConfig {
    fn default() -> Self {
        Self { name: String::new(), on: true, channel: None }
    }
}

/// How MIDI devices are used on this computer.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct MidiConfig {
    /// Inputs that differ from the default, by name.
    pub inputs: Vec<InputConfig>,
    /// Devices behind the ports A to D that projects refer to.
    pub outputs: [Option<String>; MIDI_PORTS],
    /// Ports that receive clock, start and stop.
    pub clock_out: [bool; MIDI_PORTS],
    /// Input whose clock is followed.
    pub clock_in: Option<String>,
    /// Channel 1 plays the first track, 2 the second, and so on; otherwise
    /// every channel plays the selected track.
    pub by_channel: bool,
    /// Pads play drum lanes in order from note 36 instead of by General MIDI.
    pub pads_in_order: bool,
    /// Semitones at the end of the pitch wheel.
    pub bend_range: u8,
    /// Added to the time at which MIDI is sent.
    pub delay_ms: f32,
    /// How far to play ahead of a received clock.
    pub ahead_ms: f32,
    /// How late played notes arrive; taken off when recording.
    pub late_ms: f32,
    /// Move recorded notes to the grid.
    pub to_grid: bool,
}

impl Default for MidiConfig {
    fn default() -> Self {
        Self {
            inputs: vec![],
            outputs: Default::default(),
            clock_out: [false; MIDI_PORTS],
            clock_in: None,
            by_channel: false,
            pads_in_order: false,
            bend_range: 2,
            delay_ms: 0.0,
            ahead_ms: 0.0,
            late_ms: 0.0,
            to_grid: true,
        }
    }
}

/// Ports that only lead from one program to another: ALSA's, macOS's and those
/// of two common Windows programs.
fn is_loop(name: &str) -> bool {
    let n = name.to_lowercase();
    ["midi through", "iac", "loopmidi", "loopbe"].iter().any(|l| n.starts_with(l))
}

impl MidiConfig {
    /// Settings files may be edited by hand.
    pub fn sanitize(&mut self) {
        let fix = |v: &mut f32, lo: f32, hi: f32| *v = if v.is_finite() { v.clamp(lo, hi) } else { 0.0 };
        fix(&mut self.delay_ms, -50.0, 200.0);
        fix(&mut self.ahead_ms, -100.0, 200.0);
        fix(&mut self.late_ms, 0.0, 200.0);
        self.bend_range = self.bend_range.clamp(1, 24);
        self.inputs.truncate(64);
        for i in &mut self.inputs {
            i.channel = i.channel.filter(|c| *c < 16);
        }
    }
    /// Everything that is plugged in can be played at once, except loops
    /// inside the computer, which could feed our own notes back to us.
    pub fn input(&self, name: &str) -> InputConfig {
        self.inputs.iter().find(|i| i.name == name).cloned().unwrap_or_else(|| InputConfig {
            name: name.into(),
            on: name != VIRTUAL && !is_loop(name),
            channel: None,
        })
    }
    pub fn set_input(&mut self, c: InputConfig) {
        self.inputs.retain(|i| i.name != c.name);
        self.inputs.push(c);
    }
    pub fn sends_notes(&self) -> bool {
        self.outputs.iter().any(Option::is_some)
    }
    pub fn sends_clock(&self) -> bool {
        self.outputs.iter().zip(self.clock_out).any(|(o, c)| o.is_some() && c)
    }
}
