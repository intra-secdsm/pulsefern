use crate::midi::{LIVE_PER_CALL, MidiState, SIXTEENTH, Step};
use crate::*;
use pf_dsp::*;
use pf_instruments::Trigger;
use pf_model::*;
use pf_sequencer::*;
use rtrb::{Consumer, Producer, RingBuffer};
use std::sync::Arc;
use std::sync::atomic::Ordering::Relaxed;
use std::time::Instant;

pub const COMMAND_CAPACITY: usize = 4096;
/// Commands handled per callback, which bounds the time spent on them.
const COMMANDS_PER_CALL: usize = 512;
/// Track number of the hidden audition channel.
pub const PREVIEW: u16 = u16::MAX;
/// Marks note ids that come from the interface rather than the sequencer.
const LIVE: u32 = 0x8000_0000;

pub enum Slot {
    /// Keep the voices of the track currently at this index.
    Keep(usize),
    New(Box<TrackRt>),
    Empty,
}

/// A new set of tracks together with the music that refers to them.
pub struct Layout {
    pub slots: Vec<Slot>,
    /// Scratch for the exchange, sized in advance by the sender.
    pub tracks: Vec<Option<Box<TrackRt>>>,
    pub map: Vec<Option<u16>>,
    pub song: Box<PlaySong>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ChannelId {
    Track(u16),
    Return(u8),
    Master,
}

/// When a part of the output is due.
#[derive(Clone, Copy, Debug)]
pub struct Due {
    pub at: Instant,
    /// Frames in the whole callback; what is computed now is heard this much later.
    pub block: u32,
}

pub enum Command {
    Play {
        tick: u64,
        count_in: u32,
    },
    /// Go on following a received clock after a change of engine. `tick`
    /// belongs to the last pulse that the new engine did not receive.
    Rejoin {
        tick: u64,
    },
    Pause,
    Stop,
    Seek(u64),
    SetMode(Mode),
    Launch(usize, Quant),
    Loop(Option<(u64, u64)>),
    Metronome(bool),
    Song(Box<PlaySong>),
    Layout(Box<Layout>),
    Bus(ChannelId, Box<Channel>),
    Param(ChannelId, Target, f32),
    Bypass(ChannelId, u8, bool),
    /// Choose the track the sidechain in a slot listens to.
    Key(ChannelId, u8, Option<u16>),
    /// Open or close a track after mute and solo have been resolved: its
    /// sound, and the notes for its MIDI output.
    Gate {
        track: u16,
        sound: bool,
        notes: bool,
    },
    NoteOn {
        track: u16,
        pitch: u8,
        vel: u8,
    },
    NoteOff {
        track: u16,
        pitch: u8,
    },
    Preview(Option<Box<TrackRt>>),
    /// The performance filter and beat repeat over the whole mix.
    Perform(Perform),
    Midi(MidiSetup),
    Panic,
}

/// Settings of the controls that act on the whole mix.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Perform {
    pub filter: f32,
    pub resonance: f32,
    pub repeat: Repeat,
}

impl Perform {
    pub fn of(p: &Performance) -> Self {
        let v = &p.position;
        let ticks = DIVISIONS[(v.division as usize).min(DIVISIONS.len() - 1)].1;
        Self {
            filter: v.filter,
            resonance: v.resonance,
            repeat: Repeat { on: p.repeating, ticks, gate: v.gate, fade: v.fade },
        }
    }
}

/// Copies of the signals that are added up before the master channel, for
/// stems. Tracks and returns are taken after their faders.
pub struct Tap {
    pub tracks: Vec<[Block; 2]>,
    pub returns: [[Block; 2]; NUM_RETURNS],
}

/// Retired objects on their way back to a thread that may free memory.
pub enum Garbage {
    Song(#[allow(dead_code)] Box<PlaySong>),
    Layout(#[allow(dead_code)] Box<Layout>),
    Bus(#[allow(dead_code)] Box<Channel>),
    Track(#[allow(dead_code)] Box<TrackRt>),
}

pub struct Engine {
    rate: u32,
    pub seq: Sequencer,
    song: Box<PlaySong>,
    tracks: Vec<Option<Box<TrackRt>>>,
    returns: [Box<Channel>; NUM_RETURNS],
    master: Box<Channel>,
    preview: Option<Box<TrackRt>>,
    events: Vec<Event>,
    /// Track signals of the previous block, and those being collected.
    keys: Box<[Keys; 2]>,
    commands: Consumer<Command>,
    garbage: Producer<Garbage>,
    pub telemetry: Arc<Telemetry>,
    perform: Perform,
    repeater: Repeater,
    sweep: SweepFilter,
    /// Only the offline renderer asks for this.
    pub(crate) tap: Option<Box<Tap>>,
    /// Rendered frames not yet handed out.
    block: [Block; 2],
    used: usize,
    /// Last output frame, and its decaying remainder after a panic.
    last: [f32; 2],
    fade: [f32; 2],
    click: Decay,
    click_osc: Osc,
    click_hz: f32,
    midi: Box<MidiState>,
}

/// The interface's end of the engine queues.
pub struct Remote {
    pub commands: Producer<Command>,
    pub garbage: Consumer<Garbage>,
    pub telemetry: Arc<Telemetry>,
    /// Taken by whoever connects MIDI devices.
    pub midi: Option<MidiLink>,
}

impl Engine {
    /// Build an engine for a project. Allocates everything it will ever need.
    pub fn new(p: &Project, rate: u32) -> (Self, Remote) {
        let p = &*p.performed();
        let (ctx, crx) = RingBuffer::new(COMMAND_CAPACITY);
        let (gtx, grx) = RingBuffer::new(COMMAND_CAPACITY);
        let telemetry = Arc::new(Telemetry::default());
        let fr = rate as f32;
        let assets = |id| p.asset(id).and_then(|a| a.data.clone());
        let bus = |b: &Bus, m| {
            let mut c = Box::new(Channel::new(&b.strip, &b.effects, fr, m));
            c.set_keys(p, &b.effects);
            c
        };
        let mut tracks: Vec<_> = p.tracks.iter().map(|t| Some(Box::new(TrackRt::new(t, &assets, fr)))).collect();
        for (i, t) in tracks.iter_mut().enumerate() {
            if let Some(t) = t {
                t.sends = audible(p, i);
                t.ch.snap_gate(heard(p, i));
                t.ch.set_keys(p, &p.tracks[i].effects);
            }
        }
        let perform = Perform::of(&p.performance);
        let mut sweep = SweepFilter::default();
        sweep.amount.snap(perform.filter);
        sweep.resonance.snap(perform.resonance);
        let (midi, link) = MidiState::new(rate);
        let e = Self {
            rate,
            seq: Sequencer::new(rate),
            song: Box::new(PlaySong::compile(p)),
            tracks,
            returns: [bus(&p.returns[0], false), bus(&p.returns[1], false)],
            master: bus(&p.master, true),
            preview: None,
            events: Vec::with_capacity(MAX_EVENTS),
            keys: Box::new([[[0.0; QUANTUM]; MAX_TRACKS]; 2]),
            commands: crx,
            garbage: gtx,
            telemetry: telemetry.clone(),
            perform,
            repeater: Repeater::new(fr),
            sweep,
            tap: None,
            block: [[0.0; QUANTUM]; 2],
            used: QUANTUM,
            last: [0.0; 2],
            fade: [0.0; 2],
            click: Decay::default(),
            click_osc: Osc::default(),
            click_hz: 1_000.0,
            midi: Box::new(midi),
        };
        (e, Remote { commands: ctx, garbage: grx, telemetry, midi: Some(link) })
    }

    pub fn rate(&self) -> u32 {
        self.rate
    }
    pub fn song(&self) -> &PlaySong {
        &self.song
    }
    /// Events of the most recently rendered block, for traces.
    pub fn events(&self) -> &[Event] {
        &self.events
    }

    fn discard(&mut self, g: Garbage) {
        // Leaking is the only real-time-safe answer to a full queue; it needs
        // thousands of edits without the interface running once.
        if let Err(rtrb::PushError::Full(g)) = self.garbage.push(g) {
            std::mem::forget(g);
        }
    }

    fn track(&mut self, i: u16) -> Option<&mut TrackRt> {
        if i == PREVIEW { self.preview.as_deref_mut() } else { self.tracks.get_mut(i as usize)?.as_deref_mut() }
    }
    fn channel(&mut self, c: ChannelId) -> Option<&mut Channel> {
        match c {
            ChannelId::Track(i) => self.track(i).map(|t| &mut t.ch),
            ChannelId::Return(i) => self.returns.get_mut(i as usize).map(|b| &mut **b),
            ChannelId::Master => Some(&mut self.master),
        }
    }
    fn release_all(&mut self) {
        // The sequencer's own list is emptied through a scratch pass; voices
        // are told directly, which also covers notes played from the interface.
        self.events.clear();
        self.seq.release_all(0, &mut self.events);
        self.events.clear();
        for t in self.tracks.iter_mut().flatten() {
            t.release_all();
        }
        self.midi.sender.end_all(self.seq.now());
    }

    // ----- Transport, with or without an external clock -----

    fn start(&mut self, tick: u64, count_in: u32) {
        self.release_all();
        if self.midi.setup.follow {
            // The next pulse starts playback.
            self.midi.follow.halt();
            self.midi.follow.armed = Some(tick);
            self.seq.pause();
            self.seq.seek(&self.song, tick);
            return;
        }
        self.halt_receivers();
        self.seq.play(&self.song, tick, count_in);
        self.cue(tick);
    }
    fn pause(&mut self) {
        self.midi.follow.halt();
        self.seq.pause();
        self.release_all();
    }
    fn stop(&mut self) {
        self.midi.follow.halt();
        self.seq.stop();
        self.release_all();
    }
    fn seek(&mut self, tick: u64) {
        self.release_all();
        if self.seq.is_playing() {
            self.halt_receivers();
        }
        self.seq.seek(&self.song, tick);
        self.cue(tick);
    }
    /// Tell receivers of our clock to stop, ahead of a jump.
    fn halt_receivers(&mut self) {
        if self.midi.setup.clock && self.midi.was_playing {
            self.midi.sender.send(self.seq.now(), OutPort::Clock, &[0xFC]);
        }
        self.midi.was_playing = false;
    }
    /// Receivers can only start on a sixteenth note.
    fn cue(&mut self, tick: u64) {
        if self.midi.setup.clock && self.seq.is_playing() {
            self.midi.announce(self.seq.now(), tick.div_ceil(SIXTEENTH) * SIXTEENTH);
            self.midi.joining = true;
        }
    }

    // ----- Playing by hand -----

    fn live_on(&mut self, id: u32, track: u16, pitch: u8, vel: u8, not_to: Option<u8>, waited: f32) {
        let len = self.rate as f32 * 0.25;
        let Some(t) = self.track(track) else { return };
        t.release(id);
        t.trigger(&Trigger { id, pitch, vel, accent: false, glide: false, slide: 0, len_samples: len, locks: &[] });
        if track == PREVIEW {
            return;
        }
        let sends = t.sends;
        if let Some(m) = self.song.tracks.get(track as usize).and_then(|t| t.midi)
            && sends
            && self.midi.setup.notes
            && not_to != Some(m.port)
        {
            let to = (m.port, m.channel, m.note(pitch));
            self.midi.sender.note_on(self.seq.now(), id, track, to, vel);
        }
        self.report(id, track, pitch, vel, waited);
    }
    fn live_off(&mut self, id: u32, waited: f32) {
        for t in self.tracks.iter_mut().flatten() {
            t.release(id);
        }
        self.midi.sender.note_off(self.seq.now(), id);
        self.report(id, 0, 0, 0, waited);
    }
    fn report(&mut self, id: u32, track: u16, pitch: u8, vel: u8, waited: f32) {
        let left = self.seq.count_in_left().unwrap_or(0) as i32;
        let at = self.seq.track_position(&self.song, track as usize).filter(|_| self.seq.is_playing());
        let at = at.and_then(|(p, tick)| {
            Some((self.song.tracks.get(track as usize)?.patterns.get(p)?.id, tick as i32 - left))
        });
        let _ = self.midi.played.push(Played { id, track, pitch, vel, at, tick: self.seq.monotonic(), waited });
    }

    /// The first frame of the next block that has not left the engine.
    fn head(&self) -> u64 {
        self.seq.now() - (QUANTUM - self.used) as u64
    }

    /// Act on something a device has sent. `at` is the time in frames.
    fn receive(&mut self, m: LiveMsg, at: f64) {
        let follow = self.midi.setup.follow;
        self.midi.pulses = self.midi.pulses.wrapping_add((m == LiveMsg::Clock) as u32);
        let waited = ((self.head() as f64 - at) / self.rate as f64) as f32;
        let to = |s: &Self, track: u16, not_to: Option<u8>| {
            let m = s.song.tracks.get(track as usize)?.midi?;
            (s.midi.setup.notes && not_to != Some(m.port)).then_some(m)
        };
        match m {
            LiveMsg::NoteOn { id, track, pitch, vel, not_to } => self.live_on(id, track, pitch, vel, not_to, waited),
            LiveMsg::NoteOff { id } => self.live_off(id, waited),
            LiveMsg::Bend { track, semitones, raw, not_to } => {
                if let Some(t) = self.track(track) {
                    t.bend(semitones);
                }
                if let Some(m) = to(self, track, not_to) {
                    let b = [0xE0 | m.channel, (raw & 0x7F) as u8, (raw >> 7) as u8 & 0x7F];
                    self.midi.sender.send(self.seq.now(), OutPort::Notes(m.port), &b);
                }
            }
            LiveMsg::Pass { track, status, data, not_to } => {
                if let Some(m) = to(self, track, not_to) {
                    let b = [status & 0xF0 | m.channel, data[0], data[1]];
                    // Channel pressure and program change have one data byte.
                    let n = if matches!(status & 0xF0, 0xC0 | 0xD0) { 2 } else { 3 };
                    self.midi.sender.send(self.seq.now(), OutPort::Notes(m.port), &b[..n]);
                }
            }
            _ if !follow => {}
            LiveMsg::Clock => self.pulse(at),
            LiveMsg::Start => {
                self.release_all();
                self.midi.follow.halt();
                self.seq.pause();
                self.seq.seek(&self.song, 0);
                self.midi.follow.armed = Some(0);
            }
            LiveMsg::Continue => {
                if !self.midi.follow.running() {
                    self.midi.follow.armed = Some(self.seq.position());
                }
            }
            LiveMsg::Stop => {
                // The other side goes on with the pulse after its latest one.
                // Stay exactly there, or each stop would add an error.
                let done = self.midi.follow.base().and_then(|b| self.seq.elapsed_since(b));
                let to = done.and_then(|d| Some(self.midi.follow.distance(d)? + self.seq.exact_position()?));
                self.pause();
                if let Some(to) = to {
                    let by = to.round() as i64 + PULSE as i64 - self.seq.position() as i64;
                    self.seq.shift(&self.song, by);
                }
            }
            LiveMsg::Position(u) => {
                let tick = u as u64 * SIXTEENTH;
                self.release_all();
                self.seq.seek(&self.song, tick);
                if let Some(t) = &mut self.midi.follow.armed {
                    *t = tick;
                }
            }
        }
    }

    fn pulse(&mut self, at: f64) {
        let f = &mut self.midi.follow;
        if let Step::Start(tick) = f.pulse(at, self.song.tempo) {
            let t = f.tempo(1.0);
            self.release_all();
            self.seq.set_external(&self.song, Some(t));
            self.seq.play(&self.song, tick, 0);
            self.midi.follow.started(self.seq.monotonic());
            self.cue(tick);
        }
        let ahead = self.midi.setup.ahead as f64 * self.rate as f64;
        let now = self.seq.now() as f64 + ahead;
        let tm = &self.telemetry.midi;
        let f = &self.midi.follow;
        tm.bpm.set(f.filter.bpm() as f32);
        tm.jitter_ms.set(f.filter.jitter_ms() as f32);
        if !self.seq.is_playing() {
            return;
        }
        let Some(done) = f.base().and_then(|b| self.seq.elapsed_since(b)) else { return };
        let (err, step) = f.correct(now, done);
        let here = self.seq.exact_position().unwrap_or(0.0) + f.distance(done).unwrap_or(0.0);
        tm.set_place(self.midi.pulses, here.round().max(0.0) as u64);
        tm.error_ms.set((err * f.filter.period / PULSE as f64 * 1e3 / self.rate as f64) as f32);
        match step {
            Step::Tempo(t) => self.seq.set_external(&self.song, Some(t)),
            Step::Jump(by) => {
                let t = f.tempo(1.0);
                self.release_all();
                self.seq.set_external(&self.song, Some(t));
                self.seq.shift(&self.song, by);
                // The jump itself is not on the monotonic line.
                if let Some(b) = self.midi.follow.base() {
                    self.midi.follow.shift(b.wrapping_sub(by as u64));
                }
            }
            _ => {}
        }
    }

    /// Clock, start and stop for others, and notes of tracks with an output.
    fn transmit(&mut self, from: u64) {
        let m = &mut *self.midi;
        let playing = self.seq.is_playing() && !self.seq.counting_in();
        if m.setup.clock {
            if m.was_playing && !self.seq.is_playing() {
                m.sender.send(from, OutPort::Clock, &[0xFC]);
                (m.joining, m.announced) = (false, None);
            }
            if !playing && !self.events.iter().any(|e| matches!(e.kind, EventKind::Pulse(_))) {
                // Receivers like to know the tempo before the start.
                let heard = m.setup.follow && m.follow.filter.period > 0.0;
                let tempo = if heard { m.follow.steady } else { self.song.tempo };
                let gap = self.rate as f64 * 60.0 / (24.0 * tempo.bpm());
                while m.idle < QUANTUM as f64 {
                    m.sender.send(from + m.idle as u64, OutPort::Clock, &[0xF8]);
                    m.idle += gap.max(QUANTUM as f64);
                }
                m.idle -= QUANTUM as f64;
            } else {
                m.idle = 0.0;
            }
        }
        m.was_playing = self.seq.is_playing();
        for e in &self.events {
            let frame = from + e.offset as u64;
            match &e.kind {
                EventKind::Pulse(t) if m.setup.clock => {
                    if m.joining && t.is_multiple_of(SIXTEENTH) {
                        m.announce(frame, *t);
                        m.sender.send(frame, OutPort::Clock, &[if *t == 0 { 0xFA } else { 0xFB }]);
                        (m.joining, m.announced) = (false, None);
                    } else if m.joining && (*t + PULSE).is_multiple_of(SIXTEENTH) {
                        // A loop may have led elsewhere than announced.
                        m.announce(frame, *t + PULSE);
                    }
                    m.sender.send(frame, OutPort::Clock, &[0xF8]);
                }
                EventKind::Off => m.sender.note_off(frame, e.id),
                EventKind::On(h) if m.setup.notes => {
                    let i = e.track as usize;
                    if let Some(to) = self.song.tracks.get(i).and_then(|t| t.midi)
                        && self.tracks.get(i).and_then(|t| t.as_ref()).is_some_and(|t| t.sends)
                    {
                        m.sender.note_on(frame, e.id, e.track, (to.port, to.channel, to.note(h.pitch)), h.vel);
                    }
                }
                _ => {}
            }
        }
        m.sender.flush();
    }

    fn sync_state(&mut self) {
        let f = &mut self.midi.follow;
        let state = if !self.midi.setup.follow {
            SyncState::Off
        } else if !f.filter.alive(self.seq.now() as f64) {
            SyncState::NoClock
        } else if f.running() {
            SyncState::Running
        } else {
            SyncState::Ready
        };
        if state == SyncState::NoClock && self.midi.follow.running() {
            // Without a clock there is nothing to follow, and notes must end.
            self.pause();
        } else if state == SyncState::Running && !self.seq.is_playing() {
            self.midi.follow.halt(); // the song has ended
        }
        self.telemetry.midi.set_state(state);
    }

    pub fn handle(&mut self, c: Command) {
        match c {
            Command::Play { tick, count_in } => self.start(tick, count_in),
            Command::Rejoin { tick } => {
                let next = tick + (self.midi.pulses as u64 + 1) * PULSE;
                let next = self.seq.looped(&self.song, next);
                self.start(next, 0);
            }
            Command::Pause => self.pause(),
            Command::Stop => self.stop(),
            Command::Seek(t) => self.seek(t),
            Command::SetMode(m) => {
                if m != self.seq.mode {
                    self.stop();
                    self.seq.mode = m;
                    self.seq.seek(&self.song, 0);
                }
            }
            Command::Launch(s, q) => self.seq.launch(&self.song, s, q),
            Command::Loop(l) => self.seq.loop_range = l,
            Command::Metronome(on) => self.seq.metronome = on,
            Command::Song(mut s) => {
                std::mem::swap(&mut self.song, &mut s);
                self.seq.song_changed(&self.song);
                self.discard(Garbage::Song(s));
            }
            Command::Layout(mut l) => {
                l.map.iter_mut().for_each(|m| *m = None);
                for (i, s) in l.slots.iter_mut().enumerate() {
                    l.tracks[i] = match std::mem::replace(s, Slot::Empty) {
                        Slot::Keep(old) => {
                            if let Some(m) = l.map.get_mut(old) {
                                *m = Some(i as u16);
                            }
                            self.tracks.get_mut(old).and_then(Option::take)
                        }
                        Slot::New(t) => Some(t),
                        Slot::Empty => None,
                    };
                }
                std::mem::swap(&mut self.tracks, &mut l.tracks);
                self.keys[0] = [[0.0; QUANTUM]; MAX_TRACKS];
                std::mem::swap(&mut self.song, &mut l.song);
                self.midi.sender.remap(self.seq.now(), &l.map);
                self.seq.remap_tracks(&l.map);
                self.seq.song_changed(&self.song);
                self.discard(Garbage::Layout(l));
            }
            Command::Bus(id, mut b) => {
                match id {
                    ChannelId::Return(i) if (i as usize) < NUM_RETURNS => {
                        std::mem::swap(&mut self.returns[i as usize], &mut b);
                    }
                    ChannelId::Master => std::mem::swap(&mut self.master, &mut b),
                    _ => {}
                }
                self.discard(Garbage::Bus(b));
            }
            Command::Param(ChannelId::Track(i), t, v) => {
                if let Some(x) = self.track(i) {
                    x.set_base(t, v);
                }
            }
            Command::Param(c, t, v) => {
                if let Some(x) = self.channel(c) {
                    x.set(t, v);
                }
            }
            Command::Bypass(c, slot, b) => {
                if let Some(f) = self.channel(c).and_then(|c| c.fx.get_mut(slot as usize)) {
                    f.set_bypass(b);
                }
            }
            Command::Key(c, slot, k) => {
                if let Some(f) = self.channel(c).and_then(|c| c.fx.get_mut(slot as usize)) {
                    f.key = k;
                }
            }
            Command::Gate { track, sound, notes } => {
                if let Some(t) = self.track(track) {
                    t.sends = notes;
                    t.ch.set_gate(sound);
                }
            }
            Command::NoteOn { track, pitch, vel } => self.live_on(LIVE | pitch as u32, track, pitch, vel, None, 0.0),
            Command::NoteOff { track, pitch } => {
                let id = LIVE | pitch as u32;
                if track != PREVIEW {
                    self.live_off(id, 0.0);
                } else if let Some(t) = self.track(track) {
                    t.release(id);
                }
            }
            Command::Preview(p) => {
                if let Some(old) = std::mem::replace(&mut self.preview, p) {
                    self.discard(Garbage::Track(old));
                }
            }
            Command::Perform(p) => self.perform = p,
            Command::Midi(m) => self.set_midi(m),
            Command::Panic => {
                self.release_all();
                self.midi.sender.panic();
                self.repeater.clear();
                self.sweep.clear();
                self.tracks.iter_mut().flatten().chain(&mut self.preview).for_each(|t| t.silence());
                self.returns.iter_mut().chain([&mut self.master]).for_each(|b| b.silence());
                self.fade = self.last;
            }
        }
    }

    fn set_midi(&mut self, new: MidiSetup) {
        let old = std::mem::replace(&mut self.midi.setup, new);
        let now = self.seq.now();
        if old.notes && !new.notes {
            self.midi.sender.end_all(now);
        }
        if old.clock && !new.clock && self.midi.was_playing {
            self.midi.sender.send(now, OutPort::Clock, &[0xFC]);
        }
        self.seq.pulses = new.clock;
        if new.clock && !old.clock && self.seq.is_playing() {
            // Those who join late start with the next sixteenth.
            self.cue(self.seq.position());
        }
        if old.follow != new.follow {
            self.pause();
            self.midi.follow = crate::midi::Follower::new(self.rate);
            self.seq.set_external(&self.song, None);
        }
    }

    /// Fill an interleaved stereo buffer of any length.
    pub fn process(&mut self, out: &mut [f32]) {
        self.process_at(out, None);
    }

    /// The same, given the time at which the first frame is due. Received
    /// MIDI is placed by it, and messages to be sent refer to it.
    pub fn process_at(&mut self, out: &mut [f32], due: Option<Due>) {
        let head = self.head();
        // Always, so that the times are right as soon as something is sent.
        if let Some(d) = due {
            self.midi.sender.mark(head, d.at, d.block);
        }
        let now = due.map(|d| d.at);
        for _ in 0..LIVE_PER_CALL {
            let Ok(m) = self.midi.live.pop() else { break };
            let ago = now.map_or(0.0, |n| n.saturating_duration_since(m.at).as_secs_f64());
            self.receive(m.msg, head as f64 - ago * self.rate as f64);
        }
        for _ in 0..COMMANDS_PER_CALL {
            let Ok(c) = self.commands.pop() else { break };
            self.handle(c);
        }
        for f in out.as_chunks_mut::<2>().0 {
            if self.used == QUANTUM {
                self.quantum();
                self.used = 0;
            }
            for (c, y) in f.iter_mut().enumerate() {
                *y = self.block[c][self.used] + self.fade[c];
                self.last[c] = *y;
                self.fade[c] = flush(self.fade[c] * 0.98);
            }
            self.used += 1;
        }
    }

    fn quantum(&mut self) {
        let playing = self.seq.is_playing();
        for (i, t) in self.tracks.iter_mut().enumerate() {
            let Some(t) = t else { continue };
            let at = if playing && !self.seq.counting_in() { self.seq.track_position(&self.song, i) } else { None };
            t.automate(at.and_then(|(p, tick)| Some((self.song.tracks.get(i)?.patterns.get(p)?, tick))));
        }
        self.events.clear();
        let tick = self.seq.exact_position();
        let from = self.seq.now();
        self.seq.advance(&self.song, QUANTUM as u32, &mut self.events);
        self.transmit(from);
        self.sync_state();
        let bpm = if self.midi.setup.follow && self.midi.follow.filter.period > 0.0 {
            self.midi.follow.steady
        } else if playing {
            self.seq.tempo()
        } else {
            self.song.tempo
        };
        let c = Ctx { tick, ..Ctx::new(self.rate, bpm.bpm()) };

        let (mut ml, mut mr) = ([0.0; QUANTUM], [0.0; QUANTUM]);
        let mut sends = [[[0.0; QUANTUM]; 2]; NUM_RETURNS];
        let (mut l, mut r) = ([0.0; QUANTUM], [0.0; QUANTUM]);
        let mut voices = 0;
        let mut faults = 0;
        let tm = &self.telemetry;
        let [heard, next] = &mut *self.keys;
        let main = self.tracks.iter_mut().enumerate().map(|(i, t)| (i as u16, t));
        for (i, t) in main.chain([(PREVIEW, &mut self.preview)]) {
            let Some(t) = t else { continue };
            faults += u64::from(!t.render(&mut l, &mut r, i, &self.events, heard, next.get_mut(i as usize), &c));
            voices += t.voice.active();
            for (bus, (mut g, inc)) in sends.iter_mut().zip(t.ch.sends()) {
                if g != 0.0 || inc != 0.0 {
                    for k in 0..QUANTUM {
                        g += inc;
                        bus[0][k] += l[k] * g;
                        bus[1][k] += r[k] * g;
                    }
                }
            }
            for k in 0..QUANTUM {
                ml[k] += l[k];
                mr[k] += r[k];
            }
            if let Some(t) = self.tap.as_mut().and_then(|t| t.tracks.get_mut(i as usize)) {
                *t = [l, r];
            }
            if let Some(m) = tm.tracks.get(i as usize) {
                m.l.set(t.ch.peak.l);
                m.r.set(t.ch.peak.r);
            }
        }
        // Returns feed only the master, so no feedback loop can be patched.
        for (i, (bus, [bl, br])) in self.returns.iter_mut().zip(&mut sends).enumerate() {
            faults += u64::from(!bus.process(bl, br, heard, None, &c));
            for k in 0..QUANTUM {
                ml[k] += bl[k];
                mr[k] += br[k];
            }
            if let Some(t) = &mut self.tap {
                t.returns[i] = [*bl, *br];
            }
            tm.returns[i].l.set(bus.peak.l);
            tm.returns[i].r.set(bus.peak.r);
        }
        self.repeater.process(&mut ml, &mut mr, &self.perform.repeat, &c);
        self.sweep.amount.target = self.perform.filter;
        self.sweep.resonance.target = self.perform.resonance;
        self.sweep.process(&mut ml, &mut mr, c.rate);
        self.metronome(&mut ml, &mut mr);
        faults += u64::from(!self.master.process(&mut ml, &mut mr, &self.keys[0], None, &c));
        self.keys.swap(0, 1);
        self.keys[1] = [[0.0; QUANTUM]; MAX_TRACKS];
        self.block = [ml, mr];

        let tm = &self.telemetry;
        if tm.scope.wanted.load(Relaxed) {
            tm.scope.feed(&ml, &mr, self.rate);
        }
        tm.master.l.set(self.master.peak.l);
        tm.master.r.set(self.master.peak.r);
        if ml.iter().chain(&mr).any(|x| x.abs() > 1.0) {
            tm.clipped.store(true, Relaxed);
        }
        tm.reduction.set(self.master.fx.iter().map(FxUnit::reduction_db).fold(0.0, f32::max));
        tm.voices.store(voices as u32, Relaxed);
        tm.dropped.store(self.seq.dropped, Relaxed);
        tm.midi.dropped.store(self.midi.sender.dropped, Relaxed);
        if faults > 0 {
            tm.faults.fetch_add(faults, Relaxed);
        }
        tm.playing.store(self.seq.is_playing(), Relaxed);
        tm.counting_in.store(self.seq.counting_in(), Relaxed);
        tm.song_mode.store(self.seq.mode == Mode::Song, Relaxed);
        tm.tick.store(self.seq.position(), Relaxed);
        tm.scene.store(self.seq.scene() as u32, Relaxed);
        tm.pending.store(self.seq.pending_scene().map_or(0, |s| s as u32 + 1), Relaxed);
        for i in 0..self.song.tracks.len().min(MAX_TRACKS) {
            let t = self.seq.track_position(&self.song, i).map_or(0, |p| p.1);
            tm.track_tick[i].store(t, Relaxed);
        }
    }

    fn metronome(&mut self, l: &mut Block, r: &mut Block) {
        let mut next = self.events.iter().filter_map(|e| match e.kind {
            EventKind::Click(down) => Some((e.offset as usize, down)),
            _ => None,
        });
        let mut pending = next.next();
        for k in 0..QUANTUM {
            if let Some((at, down)) = pending
                && at == k
            {
                self.click = Decay::start(0.05, self.rate as f32);
                self.click_osc = Osc::default();
                self.click_hz = if down { 1_760.0 } else { 1_174.7 };
                pending = next.next();
            }
            if self.click.level > 1e-4 {
                let y =
                    self.click_osc.next(Wave::Sine, self.click_hz / self.rate as f32, 0.5) * self.click.next() * 0.35;
                l[k] += y;
                r[k] += y;
            }
        }
    }

    pub fn active_voices(&self) -> usize {
        self.tracks.iter().flatten().map(|t| t.voice.active()).sum()
    }
}

/// Mute and solo resolution: any solo silences every track that is not soloed.
pub fn audible(p: &Project, track: usize) -> bool {
    let any = p.tracks.iter().any(|t| t.solo);
    p.tracks.get(track).is_some_and(|t| !t.mute && (!any || t.solo))
}

/// Whether a track's own instrument is heard: a track may be there only to
/// play external equipment.
pub fn heard(p: &Project, track: usize) -> bool {
    audible(p, track) && p.tracks[track].midi.is_none_or(|m| m.sound)
}
