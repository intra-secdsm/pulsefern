use crate::{Channel, Keys, Telemetry, TrackRt};
use pf_dsp::*;
use pf_instruments::Trigger;
use pf_model::*;
use pf_sequencer::*;
use rtrb::{Consumer, Producer, RingBuffer};
use std::sync::Arc;
use std::sync::atomic::Ordering::Relaxed;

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

pub enum Command {
    Play {
        tick: u64,
        count_in: u32,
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
    /// Open or close a track after mute and solo have been resolved.
    Gate(u16, bool),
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
}

/// The interface's end of the engine queues.
pub struct Remote {
    pub commands: Producer<Command>,
    pub garbage: Consumer<Garbage>,
    pub telemetry: Arc<Telemetry>,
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
                t.ch.snap_gate(audible(p, i));
                t.ch.set_keys(p, &p.tracks[i].effects);
            }
        }
        let perform = Perform::of(&p.performance);
        let mut sweep = SweepFilter::default();
        sweep.amount.snap(perform.filter);
        sweep.resonance.snap(perform.resonance);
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
        };
        (e, Remote { commands: ctx, garbage: grx, telemetry })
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
    }

    pub fn handle(&mut self, c: Command) {
        match c {
            Command::Play { tick, count_in } => {
                self.release_all();
                self.seq.play(&self.song, tick, count_in);
            }
            Command::Pause => {
                self.seq.pause();
                self.release_all();
            }
            Command::Stop => {
                self.seq.stop();
                self.release_all();
            }
            Command::Seek(t) => {
                self.release_all();
                self.seq.seek(&self.song, t);
            }
            Command::SetMode(m) => {
                if m != self.seq.mode {
                    self.release_all();
                    self.seq.stop();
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
            Command::Gate(i, open) => {
                if let Some(c) = self.channel(ChannelId::Track(i)) {
                    c.set_gate(open);
                }
            }
            Command::NoteOn { track, pitch, vel } => {
                let len = self.rate as f32 * 0.25;
                if let Some(t) = self.track(track) {
                    let id = LIVE | pitch as u32;
                    t.release(id);
                    t.trigger(&Trigger {
                        id,
                        pitch,
                        vel,
                        accent: false,
                        glide: false,
                        slide: 0,
                        len_samples: len,
                        locks: &[],
                    });
                }
            }
            Command::NoteOff { track, pitch } => {
                if let Some(t) = self.track(track) {
                    t.release(LIVE | pitch as u32);
                }
            }
            Command::Preview(p) => {
                if let Some(old) = std::mem::replace(&mut self.preview, p) {
                    self.discard(Garbage::Track(old));
                }
            }
            Command::Perform(p) => self.perform = p,
            Command::Panic => {
                self.release_all();
                self.repeater.clear();
                self.sweep.clear();
                self.tracks.iter_mut().flatten().chain(&mut self.preview).for_each(|t| t.silence());
                self.returns.iter_mut().chain([&mut self.master]).for_each(|b| b.silence());
                self.fade = self.last;
            }
        }
    }

    /// Fill an interleaved stereo buffer of any length.
    pub fn process(&mut self, out: &mut [f32]) {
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
        self.seq.advance(&self.song, QUANTUM as u32, &mut self.events);
        let bpm = if playing { self.seq.tempo() } else { self.song.tempo };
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
