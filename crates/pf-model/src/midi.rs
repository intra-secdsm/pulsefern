//! What a project knows about MIDI. Which device is meant is a matter of the
//! computer, not of the project, so tracks name one of four numbered ports.
use crate::{DrumModel, Instrument};
use serde::{Deserialize, Serialize};

/// MIDI outputs a project can address, shown as A to D.
pub const MIDI_PORTS: usize = 4;

/// Sends the notes of a track to external equipment.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct MidiSend {
    pub port: u8,
    /// Zero-based.
    pub channel: u8,
    /// Whether the track's own instrument is heard as well.
    pub sound: bool,
}

impl MidiSend {
    pub fn is_valid(self) -> bool {
        (self.port as usize) < MIDI_PORTS && self.channel < 16
    }
}

/// General MIDI notes for a kind of drum, best first.
fn general(m: DrumModel) -> &'static [u8] {
    match m {
        DrumModel::Kick => &[36, 35],
        DrumModel::Snare => &[38, 40],
        DrumModel::Clap => &[39],
        DrumModel::ClosedHat => &[42, 44],
        DrumModel::OpenHat => &[46],
        DrumModel::Rim => &[37, 75, 76, 77],
        DrumModel::Tom => &[45, 47, 48, 50, 43, 41, 60, 61, 62, 63, 64, 65, 66],
        DrumModel::Cymbal => &[49, 51, 57, 59, 52, 53, 55],
        DrumModel::Cowbell => &[56, 67, 68, 80, 81],
        DrumModel::Shaker => &[70, 69, 82, 54],
        DrumModel::Zap => &[78, 79, 71, 72, 73, 74],
    }
}

/// The MIDI note of every lane of a kit; no two lanes share one.
pub fn drum_notes(i: &Instrument) -> Vec<u8> {
    let mut out: Vec<u8> = vec![];
    for l in &i.lanes {
        let free = general(l.model).iter().copied().chain(83..=127).chain(0..35).find(|n| !out.contains(n));
        out.push(free.unwrap_or(0));
    }
    out
}

/// The lane a MIDI drum note belongs on: the exact one, or one of its kind.
pub fn drum_lane(i: &Instrument, notes: &[u8], key: u8) -> Option<u8> {
    if let Some(l) = notes.iter().position(|n| *n == key) {
        return Some(l as u8);
    }
    let model = DrumModel::ALL.into_iter().find(|m| general(*m).contains(&key))?;
    let mut same = (0..i.lanes.len()).filter(|l| i.lanes[*l].model == model);
    // Of several toms, low notes take the first and high ones the last.
    if key <= 45 { same.next() } else { same.next_back() }.map(|l| l as u8)
}
