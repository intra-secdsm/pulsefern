//! Every command that has a keyboard shortcut.
use egui::{Key, KeyboardShortcut, Modifiers};
use serde::{Deserialize, Serialize};

macro_rules! actions {
    ($($id:ident, $name:literal, $keys:literal;)*) => {
        #[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
        pub enum Action { $($id),* }
        impl Action {
            pub const ALL: &'static [Action] = &[$(Action::$id),*];
            pub fn name(self) -> &'static str { match self { $(Action::$id => $name),* } }
            pub fn default_keys(self) -> &'static str { match self { $(Action::$id => $keys),* } }
        }
    };
}
// "Cmd" is Ctrl on Linux and Windows and the Command key on macOS.
actions! {
    PlayPause, "Play / pause", "Space";
    Stop, "Stop and return to start", "Escape";
    Restart, "Play from the beginning", "Shift+Space";
    Metronome, "Metronome on / off", "Cmd+M";
    TapTempo, "Tap tempo", "Cmd+T";
    Panic, "Silence everything", "Cmd+Shift+Period";
    New, "New project", "Cmd+N";
    Open, "Open project", "Cmd+O";
    Save, "Save", "Cmd+S";
    SaveAs, "Save as", "Cmd+Shift+S";
    Undo, "Undo", "Cmd+Z";
    Redo, "Redo", "Cmd+Shift+Z";
    Copy, "Copy notes", "Cmd+C";
    Cut, "Cut notes", "Cmd+X";
    Paste, "Paste notes", "Cmd+V";
    Duplicate, "Duplicate pattern", "Cmd+D";
    SelectAll, "Select all notes", "Cmd+A";
    Delete, "Delete selected notes", "Delete";
    TransposeUp, "Transpose up", "Cmd+Up";
    TransposeDown, "Transpose down", "Cmd+Down";
    RotateLeft, "Rotate one step earlier", "Cmd+Left";
    RotateRight, "Rotate one step later", "Cmd+Right";
    PrevTrack, "Previous track", "PageUp";
    NextTrack, "Next track", "PageDown";
    Mute, "Mute track", "Cmd+Shift+M";
    Solo, "Solo track", "Cmd+Shift+O";
    OctaveDown, "Lower keyboard octave", "Minus";
    OctaveUp, "Raise keyboard octave", "Equals";
    EditorSteps, "Show step editor", "F1";
    EditorPiano, "Show piano roll", "F2";
    EditorTracker, "Show tracker", "F3";
    EditorSong, "Show song", "F4";
    ToggleBrowser, "Show or hide the browser", "Cmd+B";
    Record, "Record played notes on / off", "Cmd+R";
    Export, "Export audio or MIDI", "Cmd+E";
    ImportMidi, "Import MIDI file", "Cmd+I";
    Resample, "Record to sample", "Cmd+Shift+R";
    Perform, "Show performance controls", "F5";
    Repeat, "Beat repeat on / off", "F6";
    LockMode, "Lock mode on / off", "Cmd+L";
    Help, "Shortcuts and help", "Cmd+Slash";
}

pub fn parse(s: &str) -> Option<KeyboardShortcut> {
    let mut m = Modifiers::NONE;
    let mut key = None;
    for part in s.split('+') {
        match part {
            "Cmd" => m |= Modifiers::COMMAND,
            "Shift" => m |= Modifiers::SHIFT,
            "Alt" => m |= Modifiers::ALT,
            k => key = Some(Key::from_name(k)?),
        }
    }
    key.map(|k| KeyboardShortcut::new(m, k))
}

pub fn describe(m: Modifiers, k: Key) -> String {
    let mut s = String::new();
    for (on, n) in [(m.command, "Cmd+"), (m.alt, "Alt+"), (m.shift, "Shift+")] {
        if on {
            s.push_str(n);
        }
    }
    s + k.name()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_shortcuts_parse_and_are_unique() {
        let mut seen = std::collections::HashSet::new();
        for a in Action::ALL {
            let s = parse(a.default_keys()).unwrap_or_else(|| panic!("{a:?}"));
            assert!(seen.insert(format!("{s:?}")), "{a:?} clashes");
            let text = describe(s.modifiers, s.logical_key);
            assert_eq!(parse(&text), Some(s), "{text}");
        }
    }
}
