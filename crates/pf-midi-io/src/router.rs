//! Decides what a received message means: which track it plays, or which
//! control of the program it moves. Runs on the drivers' threads.
use crate::{InputConfig, Message, MidiConfig};
use pf_engine::{LiveMsg, Received};
use pf_model::*;
use rtrb::Producer;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::sync::mpsc::{SyncSender, TrySendError};
use std::time::Instant;

/// Marks note ids of devices apart from those of the computer keyboard.
const IDS: u32 = 0x8001_0000;
/// Note of the first pad when pads count up.
const FIRST_PAD: u8 = 36;

/// A knob, button or key of a controller.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Source {
    Control { channel: u8, number: u8 },
    Note { channel: u8, note: u8 },
}

/// Whether a note id belongs to a device rather than the computer keyboard.
pub fn is_device_note(id: u32) -> bool {
    id & IDS == IDS
}

/// Something for the window: mapped controls, and everything while learning.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct InEvent {
    pub source: Source,
    pub value: u8,
}

/// What the router has to know about a track.
#[derive(Clone, Debug, PartialEq)]
pub struct TrackRoute {
    pub id: TrackId,
    /// Lane for every note, on drum tracks.
    drums: Option<Arc<[Option<u8>]>>,
    /// Notes are moved into this key.
    key: Option<Key>,
    /// MIDI port the track sends to.
    port: Option<u8>,
}

impl TrackRoute {
    pub fn of(p: &Project, t: &Track, pads_in_order: bool) -> Self {
        let i = &t.instrument;
        let drums = i.is_drum().then(|| {
            let notes = drum_notes(i);
            let lane = |k: u8| {
                if pads_in_order {
                    k.checked_sub(FIRST_PAD).filter(|l| (*l as usize) < i.lanes.len())
                } else {
                    drum_lane(i, &notes, k)
                }
            };
            (0..128).map(lane).collect()
        });
        let key = (t.scale_lock && drums.is_none()).then_some(p.key);
        Self { id: t.id, drums, key, port: t.midi.map(|m| m.port) }
    }
    fn pitch(&self, note: u8) -> Option<u8> {
        match (&self.drums, self.key) {
            (Some(d), _) => d[note as usize & 127],
            (_, Some(k)) => Some(k.snap(note)),
            _ => Some(note),
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Hold {
    Key,
    /// The key is up, but the pedal is down.
    Pedal,
    /// Ended, but the engine's queue was full.
    Ended,
}

pub struct Router {
    live: Option<Producer<Received>>,
    events: SyncSender<InEvent>,
    config: MidiConfig,
    tracks: Vec<TrackRoute>,
    selected: Option<usize>,
    /// Sources that move a control instead of playing.
    mapped: HashSet<Source>,
    pub learning: bool,
    held: HashMap<u32, Hold>,
    /// Inputs and channels whose sustain pedal is down.
    pedals: HashSet<(u8, u8)>,
    /// Pitch wheels that are not in the middle, and what they bend.
    bends: HashMap<(u8, u8), usize>,
    /// Mapped keys and buttons that are down, by input.
    pressed: HashSet<(u8, Source)>,
    /// Clock pulses received so far.
    clocks: u64,
}

impl Router {
    pub fn new(events: SyncSender<InEvent>) -> Self {
        Self {
            live: None,
            events,
            config: MidiConfig::default(),
            tracks: vec![],
            selected: None,
            mapped: HashSet::new(),
            learning: false,
            held: HashMap::new(),
            pedals: HashSet::new(),
            bends: HashMap::new(),
            pressed: HashSet::new(),
            clocks: 0,
        }
    }

    /// A new engine has nothing sounding and no wheels turned. Returns how
    /// many clock pulses came before it.
    pub fn connect(&mut self, live: Producer<Received>) -> u64 {
        self.live = Some(live);
        self.held.clear();
        self.bends.clear();
        self.clocks
    }
    pub fn configure(&mut self, c: &MidiConfig) {
        self.config = c.clone();
    }
    pub fn set_mapped(&mut self, m: impl Iterator<Item = Source>) {
        self.mapped = m.collect();
        // A pedal that got another task no longer holds notes.
        let sustain = |ch| Source::Control { channel: ch, number: 64 };
        let lost: Vec<_> = self.pedals.iter().copied().filter(|p| self.mapped.contains(&sustain(p.1))).collect();
        for (input, ch) in lost {
            self.pedal_up(input, ch, Instant::now());
        }
    }
    /// Whether a mapped key or button is being held down.
    pub fn is_down(&self, s: Source) -> bool {
        self.pressed.iter().any(|p| p.1 == s)
    }
    fn pedal_up(&mut self, input: u8, ch: u8, at: Instant) {
        self.pedals.remove(&(input, ch));
        self.release(|id, h| h == Hold::Pedal && input_of(id) == input && channel_of(id) == ch, at);
    }
    pub fn set_tracks(&mut self, tracks: Vec<TrackRoute>, selected: Option<usize>) {
        let id = |t: &[TrackRoute], i: usize| t.get(i).map(|t| t.id);
        let moved: Vec<usize> =
            self.bends.values().copied().filter(|t| id(&self.tracks, *t) != id(&tracks, *t)).collect();
        if self.selected != selected && !self.config.by_channel || !moved.is_empty() {
            // The wheel now belongs to another track. The engine may or may
            // not have the new order already.
            for t in moved {
                if let Some(new) = tracks.iter().position(|n| Some(n.id) == id(&self.tracks, t)) {
                    self.center(new);
                }
            }
            self.straighten(|_| true);
        }
        self.tracks = tracks;
        self.selected = selected;
    }

    fn push(&mut self, msg: LiveMsg, at: Instant) -> bool {
        self.live.as_mut().is_some_and(|l| l.push(Received { at, msg }).is_ok())
    }
    fn target(&self, channel: u8) -> Option<usize> {
        let i = if self.config.by_channel { channel as usize } else { self.selected? };
        (i < self.tracks.len()).then_some(i)
    }
    /// The port a message must not go back to.
    fn origin(&self, track: usize, input: &str) -> Option<u8> {
        let port = self.tracks[track].port?;
        let out = self.config.outputs.get(port as usize)?.as_deref()?;
        (device(out) == device(input)).then_some(port)
    }

    fn release(&mut self, which: impl Fn(u32, Hold) -> bool, at: Instant) {
        let ids: Vec<u32> = self.held.iter().filter(|(id, h)| which(**id, **h)).map(|(id, _)| *id).collect();
        for id in ids {
            if self.push(LiveMsg::NoteOff { id }, at) {
                self.held.remove(&id);
            } else {
                self.held.insert(id, Hold::Ended);
            }
        }
    }
    /// End notes whose end did not fit into the engine's queue.
    pub fn retry(&mut self) {
        if self.held.values().any(|h| *h == Hold::Ended) {
            self.release(|_, h| h == Hold::Ended, Instant::now());
        }
    }
    fn straighten(&mut self, which: impl Fn(u8) -> bool) {
        for (k, track) in self.bends.clone().into_iter().filter(|(k, _)| which(k.0)) {
            self.center(track);
            self.bends.remove(&k);
        }
    }
    fn center(&mut self, track: usize) {
        self.push(LiveMsg::Bend { track: track as u16, semitones: 0.0, raw: 0x2000, not_to: None }, Instant::now());
    }
    /// An input has gone: end what it held.
    pub fn forget(&mut self, input: u8) {
        self.release(|id, _| input_of(id) == input, Instant::now());
        self.pedals.retain(|p| p.0 != input);
        self.pressed.retain(|p| p.0 != input);
        self.straighten(|i| i == input);
    }

    /// Act on one message of input number `input`.
    pub fn receive(&mut self, input: u8, c: &InputConfig, m: Message, at: Instant) {
        self.retry();
        let clock = self.config.clock_in.as_deref() == Some(&c.name);
        let sync = match m {
            Message::Clock => LiveMsg::Clock,
            Message::Start => LiveMsg::Start,
            Message::Continue => LiveMsg::Continue,
            Message::Stop => LiveMsg::Stop,
            Message::Position(p) => LiveMsg::Position(p),
            Message::Channel(status, data) => return self.channel(input, c, status, data, at),
        };
        if clock {
            self.clocks += (sync == LiveMsg::Clock) as u64;
            self.push(sync, at);
        }
    }

    fn channel(&mut self, input: u8, c: &InputConfig, status: u8, [a, b]: [u8; 2], at: Instant) {
        let ch = status & 15;
        if !c.on || c.channel.is_some_and(|x| x != ch) {
            return;
        }
        let id = IDS | (input as u32 & 31) << 11 | (ch as u32) << 7 | a as u32;
        match status & 0xF0 {
            0x90 if b > 0 => {
                if self.control(input, Source::Note { channel: ch, note: a }, b) {
                    return;
                }
                let Some(t) = self.target(ch) else { return };
                let Some(pitch) = self.tracks[t].pitch(a) else { return };
                let not_to = self.origin(t, &c.name);
                if self.push(LiveMsg::NoteOn { id, track: t as u16, pitch, vel: b, not_to }, at) {
                    self.held.insert(id, Hold::Key);
                }
            }
            0x80 | 0x90 => {
                let pedal = self.pedals.contains(&(input, ch));
                match self.held.get_mut(&id) {
                    Some(h) if pedal => *h = Hold::Pedal,
                    Some(_) => self.release(|x, _| x == id, at),
                    None => _ = self.control(input, Source::Note { channel: ch, note: a }, 0),
                }
            }
            0xB0 => {
                // What ends notes is obeyed even if it has another task.
                if a == 64 && b < 64 {
                    self.pedal_up(input, ch, at);
                }
                // From 120 on these are commands and not knobs: all sound off,
                // all notes off and changes of mode.
                if a >= 120 {
                    if !matches!(a, 121 | 122) {
                        self.release(|id, _| input_of(id) == input && channel_of(id) == ch, at);
                    }
                    return;
                }
                if self.control(input, Source::Control { channel: ch, number: a }, b) {
                    return;
                }
                match a {
                    64 if b >= 64 => _ = self.pedals.insert((input, ch)),
                    64 => {}
                    _ => self.pass(c, status, [a, b], at),
                }
            }
            0xD0 => self.pass(c, status, [a, 0], at),
            0xE0 => {
                let Some(t) = self.target(ch) else { return };
                let raw = a as u16 | (b as u16) << 7;
                let part = (raw as f32 - 8192.0) / if raw >= 8192 { 8191.0 } else { 8192.0 };
                let not_to = self.origin(t, &c.name);
                let semitones = part * self.config.bend_range as f32;
                self.push(LiveMsg::Bend { track: t as u16, semitones, raw, not_to }, at);
                if raw == 0x2000 {
                    self.bends.remove(&(input, ch));
                } else {
                    self.bends.insert((input, ch), t);
                }
            }
            _ => {}
        }
    }

    fn pass(&mut self, c: &InputConfig, status: u8, data: [u8; 2], at: Instant) {
        if let Some(t) = self.target(status & 15).filter(|t| self.tracks[*t].port.is_some()) {
            let not_to = self.origin(t, &c.name);
            self.push(LiveMsg::Pass { track: t as u16, status, data, not_to }, at);
        }
    }

    /// Tell the window. Returns whether the source is taken by a control.
    fn control(&mut self, input: u8, source: Source, value: u8) -> bool {
        let taken = self.learning || self.mapped.contains(&source);
        let on = if matches!(source, Source::Note { .. }) { 1 } else { 64 };
        if taken && value >= on {
            self.pressed.insert((input, source));
        } else {
            self.pressed.remove(&(input, source));
        }
        if taken {
            // A window that does not keep up only needs the latest values.
            if let Err(TrySendError::Disconnected(_)) = self.events.try_send(InEvent { source, value }) {
                return false;
            }
        }
        taken
    }

    #[cfg(test)]
    pub fn holding(&self) -> usize {
        self.held.len()
    }
}

fn input_of(id: u32) -> u8 {
    (id >> 11 & 31) as u8
}
fn channel_of(id: u32) -> u8 {
    (id >> 7 & 15) as u8
}

/// Windows names the two directions of a device differently from the second
/// port on: "MIDIIN2 (Name)" and "MIDIOUT2 (Name)".
fn device(name: &str) -> &str {
    let inner = |p: &str| {
        let rest = name.strip_prefix(p)?.trim_start_matches(|c: char| c.is_ascii_digit());
        rest.strip_prefix(" (")?.strip_suffix(')')
    };
    inner("MIDIIN").or_else(|| inner("MIDIOUT")).unwrap_or(name)
}

#[cfg(test)]
mod tests {
    use super::*;
    use rtrb::{Consumer, RingBuffer};
    use std::sync::mpsc::{Receiver, sync_channel};

    struct Rig {
        r: Router,
        live: Consumer<Received>,
        ui: Receiver<InEvent>,
        input: InputConfig,
    }

    fn rig(config: MidiConfig) -> Rig {
        let mut p = Project::empty();
        p.add_track("Drums", Instrument::new(InstrumentKind::Drum));
        p.add_track("Bass", Instrument::new(InstrumentKind::Bass));
        p.tracks[1].midi = Some(MidiSend { port: 0, channel: 3, sound: true });
        let (tx, ui) = sync_channel(64);
        let (ltx, live) = RingBuffer::new(64);
        let mut r = Router::new(tx);
        r.connect(ltx);
        r.set_tracks(p.tracks.iter().map(|t| TrackRoute::of(&p, t, config.pads_in_order)).collect(), Some(1));
        r.configure(&config);
        Rig { r, live, ui, input: InputConfig { name: "Keys".into(), ..Default::default() } }
    }

    impl Rig {
        fn send(&mut self, bytes: &[u8]) -> Vec<LiveMsg> {
            let mut m = vec![];
            crate::Parser::default().feed(bytes, |x| m.push(x));
            for x in m {
                self.r.receive(2, &self.input, x, Instant::now());
            }
            std::iter::from_fn(|| self.live.pop().ok().map(|r| r.msg)).collect()
        }
    }

    #[test]
    fn keys_play_the_selected_track_until_released() {
        let mut x = rig(MidiConfig::default());
        let on = x.send(&[0x90, 60, 90]);
        let [LiveMsg::NoteOn { id, track: 1, pitch: 60, vel: 90, not_to: None }] = on[..] else { panic!("{on:?}") };
        // Another track is selected while the key is down.
        let tracks = x.r.tracks.clone();
        x.r.set_tracks(tracks, Some(0));
        assert_eq!(x.send(&[0x90, 60, 0]), [LiveMsg::NoteOff { id }]);
        assert_eq!(x.send(&[0x80, 60, 0]), []);
        // General MIDI drums: 38 is the snare on the second lane; 44 is the
        // pedal, which counts as a closed hat; 20 is nothing.
        assert!(matches!(
            x.send(&[0x90, 38, 1, 44, 1, 20, 1])[..],
            [LiveMsg::NoteOn { track: 0, pitch: 1, .. }, LiveMsg::NoteOn { track: 0, pitch: 3, .. }]
        ));
        let mut x = rig(MidiConfig { pads_in_order: true, by_channel: true, ..Default::default() });
        assert!(matches!(
            x.send(&[0x90, 38, 1, 0x91, 38, 1, 0x92, 38, 1])[..],
            [LiveMsg::NoteOn { track: 0, pitch: 2, .. }, LiveMsg::NoteOn { track: 1, pitch: 38, .. }]
        ));
    }

    #[test]
    fn the_pedal_holds_and_lost_devices_let_go() {
        let mut x = rig(MidiConfig::default());
        assert_eq!(x.send(&[0xB0, 64, 127]), []);
        assert_eq!(x.send(&[0x90, 60, 90, 64, 90, 60, 0]).len(), 2);
        assert_eq!(x.send(&[0xB0, 64, 0]).len(), 1);
        assert_eq!(x.r.holding(), 1);
        assert_eq!(x.send(&[0xB0, 123, 0]).len(), 1);
        x.send(&[0xB0, 64, 127, 0x90, 1, 1, 2, 1, 1, 0, 0xE0, 0, 0]);
        x.r.forget(1);
        assert_eq!(x.r.holding(), 2);
        x.r.forget(2);
        assert_eq!((x.r.holding(), x.r.pedals.len(), x.r.bends.len()), (0, 0, 0));
        let end = x.send(&[]);
        assert!(end.iter().any(|m| matches!(m, LiveMsg::Bend { semitones: 0.0, .. })) && end.len() == 3, "{end:?}");
    }

    #[test]
    fn pedals_and_mapped_controls_do_not_get_in_each_others_way() {
        let (pedal, pad) = (Source::Control { channel: 0, number: 64 }, Source::Note { channel: 0, note: 40 });
        let ends = |m: Vec<LiveMsg>| m.iter().filter(|m| matches!(m, LiveMsg::NoteOff { .. })).count();
        // The pedal comes up while the window waits for a control.
        let mut x = rig(MidiConfig::default());
        x.send(&[0xB0, 64, 127, 0x90, 60, 90, 60, 0]);
        x.r.learning = true;
        assert_eq!(ends(x.send(&[0xB0, 64, 0])), 1);
        x.r.learning = false;
        assert_eq!(ends(x.send(&[0x90, 61, 90, 61, 0])), 1);
        // It gets another task while it is down.
        x.send(&[0xB0, 64, 127, 0x90, 60, 90, 60, 0]);
        x.r.set_mapped([pedal, pad].into_iter());
        assert_eq!(ends(x.send(&[])), 1);
        assert_eq!(ends(x.send(&[0xB0, 64, 127, 0x90, 61, 90, 61, 0])), 1);
        // A mapped pad is let go although the pedal is down, or unplugged.
        x.r.set_mapped([pad].into_iter());
        x.ui.try_iter().count();
        x.send(&[0xB0, 64, 127, 0x90, 40, 90]);
        assert!(x.r.is_down(pad));
        x.send(&[0x90, 40, 0]);
        assert!(!x.r.is_down(pad));
        assert_eq!(x.ui.try_iter().map(|e| e.value).collect::<Vec<_>>(), [90, 0]);
        x.send(&[0x90, 40, 90]);
        x.r.forget(2);
        assert!(!x.r.is_down(pad));
        // All notes off is never a knob.
        x.r.learning = true;
        assert_eq!(x.send(&[0xB0, 123, 0]), []);
        assert_eq!(x.ui.try_iter().count(), 1);
    }

    #[test]
    fn a_full_queue_loses_no_note_end() {
        let mut x = rig(MidiConfig::default());
        for n in 0..128 {
            x.r.receive(2, &x.input, Message::Channel(0x90, [n, 9]), Instant::now());
        }
        let mut ends = 0;
        assert_eq!(x.r.holding(), 64);
        for n in 0..128 {
            x.r.receive(2, &x.input, Message::Channel(0x80, [n, 0]), Instant::now());
        }
        assert_eq!(x.r.holding(), 64);
        for _ in 0..3 {
            while let Ok(m) = x.live.pop() {
                ends += usize::from(matches!(m.msg, LiveMsg::NoteOff { .. }));
            }
            x.r.retry();
        }
        assert_eq!((ends, x.r.holding()), (64, 0));
    }

    #[test]
    fn channels_wheels_and_echoes() {
        let config = MidiConfig { outputs: [Some("Keys".into()), None, None, None], ..Default::default() };
        let mut x = rig(config);
        assert!(matches!(x.send(&[0x90, 50, 1])[..], [LiveMsg::NoteOn { not_to: Some(0), .. }]));
        let bend = |m: &[LiveMsg]| match m {
            [LiveMsg::Bend { semitones, .. }] => *semitones,
            _ => panic!("{m:?}"),
        };
        assert_eq!(bend(&x.send(&[0xE0, 0x7F, 0x7F])), 2.0);
        assert_eq!(bend(&x.send(&[0xE0, 0, 0])), -2.0);
        assert_eq!(bend(&x.send(&[0xE0, 0, 0x40])), 0.0);
        assert!(matches!(x.send(&[0xB0, 1, 7])[..], [LiveMsg::Pass { track: 1, data: [1, 7], .. }]));
        x.input.channel = Some(4);
        assert_eq!(x.send(&[0x90, 50, 1]), []);
        assert_eq!(x.send(&[0x94, 50, 1]).len(), 1);
        x.input.on = false;
        assert_eq!(x.send(&[0x94, 50, 1]), []);
        assert_eq!(device("MIDIIN2 (Launchkey)"), device("MIDIOUT2 (Launchkey)"));
    }

    #[test]
    fn clock_comes_from_one_input_and_controls_go_to_the_window() {
        let mut x = rig(MidiConfig { clock_in: Some("Keys".into()), ..Default::default() });
        x.input.on = false;
        assert_eq!(x.send(&[0xFA, 0xF8, 0xF2, 4, 0]), [LiveMsg::Start, LiveMsg::Clock, LiveMsg::Position(4)]);
        x.input = InputConfig { name: "Other".into(), ..Default::default() };
        assert_eq!(x.send(&[0xFA, 0xF8]), []);
        let (cc, key) = (Source::Control { channel: 0, number: 21 }, Source::Note { channel: 0, note: 40 });
        x.r.set_mapped([cc, key].into_iter());
        assert_eq!(x.send(&[0xB0, 21, 99, 0x90, 40, 100, 40, 0]), []);
        let got: Vec<_> = x.ui.try_iter().map(|e| (e.source, e.value)).collect();
        assert_eq!(got, [(cc, 99), (key, 100), (key, 0)]);
        x.r.learning = true;
        assert_eq!(x.send(&[0xB0, 30, 5, 0x90, 41, 100]), []);
        assert_eq!(x.ui.try_iter().count(), 2);
    }
}
