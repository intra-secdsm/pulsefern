//! Owns the output stream and the link to the engine, and keeps both alive.
use pf_audio_io::*;
use pf_engine::{ChannelId, Command, Engine, MidiSetup, Mode, PREVIEW, Played, Remote, Syncer, Telemetry, TrackRt};
use pf_midi_io::{Midi, MidiConfig, TrackRoute};
use pf_model::*;
use std::sync::atomic::Ordering::Relaxed;
use std::sync::mpsc::{Receiver, channel};
use std::time::{Duration, Instant};

const RETRY: Duration = Duration::from_secs(2);

/// Where playback was when an engine was replaced.
struct Resume {
    playing: bool,
    tick: u64,
    song: bool,
    scene: u32,
    /// While following: number of a received clock pulse and its tick.
    clock: Option<(u64, u64)>,
}

pub struct Audio {
    output: Option<Output>,
    syncer: Option<Syncer>,
    pub config: AudioConfig,
    pub devices: Vec<DeviceInfo>,
    scan: Option<Receiver<Vec<DeviceInfo>>>,
    /// Shown to the user until audio works again.
    pub error: Option<String>,
    retry: Option<Instant>,
    monitor: f32,
    // Transport state that must survive a device change.
    pub looped: Option<(u64, u64)>,
    pub metronome: bool,
    /// Commands to send later: ends of tapped notes and preview phrases.
    later: Vec<(Instant, Command)>,
    /// Absent in tests, which have no devices.
    pub midi: Option<Midi>,
    played: Option<rtrb::Consumer<Played>>,
    setup: MidiSetup,
    /// Clock pulses received before the current engine was attached.
    before: u64,
    /// What the MIDI input was last told about the tracks.
    routes: (Vec<TrackRoute>, Option<usize>),
}

impl Audio {
    pub fn new(config: AudioConfig, monitor: f32) -> Self {
        Self {
            output: None,
            syncer: None,
            config,
            devices: vec![],
            scan: None,
            error: None,
            retry: None,
            monitor,
            looped: None,
            metronome: false,
            later: vec![],
            midi: None,
            played: None,
            setup: MidiSetup::default(),
            before: 0,
            routes: (vec![], None),
        }
    }

    /// Open the configured device, falling back to the default one and finally
    /// to a silent clock, so that editing always works.
    pub fn open(&mut self, p: &Project) {
        self.reopen(p, false);
    }

    /// While `retrying`, the silent engine keeps running until a device works,
    /// so that external equipment is not interrupted by each attempt.
    fn reopen(&mut self, p: &Project, retrying: bool) {
        let mut resume = self.place();
        if !retrying {
            self.output = None;
            self.syncer = None;
        }
        let old_error = self.error.take();
        let mut remote = None;
        let mut build = |rate| {
            let (e, r) = Engine::new(p, rate);
            remote = Some((r, rate));
            e
        };
        self.retry = None;
        let mut out = Output::open(&self.config, &mut build);
        if let Err(e) = &out
            && self.config.device.is_some()
        {
            self.error = Some(format!("{e} Using the default output instead."));
            out = Output::open(&AudioConfig { device: None, ..self.config.clone() }, &mut build);
        }
        if let Err(e) = &out
            && self.config != AudioConfig::default()
        {
            self.error = Some(format!("{e} Using the default output with its own settings instead."));
            out = Output::open(&AudioConfig::default(), &mut build);
        }
        if retrying {
            if out.is_err() {
                self.error = old_error;
                self.retry = Some(Instant::now() + RETRY);
                return;
            }
            resume = self.place();
        }
        let out = out.unwrap_or_else(|e| {
            self.error = Some(format!("{e} Playing silently; retrying in the background."));
            self.retry = Some(Instant::now() + RETRY);
            Output::silent(build(48_000))
        });
        out.stats.set_monitor(self.monitor);
        self.output = Some(out);
        self.syncer = remote.map(|(mut r, rate): (Remote, u32)| {
            if let Some(link) = r.midi.take() {
                if let Some(m) = &self.midi {
                    self.before = m.connect(link.live, link.out, rate);
                }
                self.played = Some(link.played);
            }
            Syncer::new(r, p, rate)
        });
        self.send(Command::Midi(self.setup));
        if self.metronome {
            self.send(Command::Metronome(true));
        }
        self.send(Command::Loop(self.looped));
        if let Some(r) = resume {
            self.send(Command::SetMode(if r.song { Mode::Song } else { Mode::Scene }));
            self.send(Command::Launch(r.scene as usize, pf_engine::Quant::Now));
            self.send(match r.clock {
                // The other side has gone on in the meantime.
                Some((pulse, tick)) => {
                    Command::Rejoin { tick: tick + self.before.saturating_sub(pulse) * pf_engine::CLOCK_TICKS }
                }
                None if r.playing => Command::Play { tick: r.tick, count_in: 0 },
                None => Command::Seek(r.tick),
            });
        }
    }
    fn place(&self) -> Option<Resume> {
        let t = self.telemetry()?;
        Some(Resume {
            playing: t.playing.load(Relaxed),
            tick: t.tick.load(Relaxed),
            song: t.song_mode.load(Relaxed),
            scene: t.scene.load(Relaxed),
            clock: t.midi.place().map(|(n, tick)| (self.before + n as u64, tick)),
        })
    }

    /// Push edits, notice lost devices and finish background scans.
    pub fn update(&mut self, p: &Project) {
        if let Some(rx) = &self.scan
            && let Ok(d) = rx.try_recv()
        {
            self.devices = d;
            self.scan = None;
        }
        match self.output.as_ref().map(Output::health) {
            Some(Health::Lost) => {
                self.open(p);
                self.error.get_or_insert_with(|| "The audio device was disconnected; switched to another.".into());
            }
            Some(Health::Rebuild) => self.open(p),
            _ => {}
        }
        if self.retry.is_some_and(|t| Instant::now() >= t) {
            self.reopen(p, true);
        }
        if let Some(s) = &mut self.syncer {
            s.sync(p);
        }
        let now = Instant::now();
        while let Some(i) = self.later.iter().position(|l| l.0 <= now) {
            let c = self.later.remove(i).1;
            self.send(c);
        }
    }

    /// Tell the MIDI side what it needs to know about the project.
    pub fn update_midi(&mut self, p: &Project, c: &MidiConfig, selected: Option<usize>) {
        let setup = MidiSetup {
            notes: self.midi.is_some() && c.sends_notes(),
            clock: self.midi.is_some() && c.sends_clock(),
            follow: self.midi.is_some() && c.clock_in.is_some(),
            // What is computed now is heard a buffer later.
            // Rounded, so that it does not change all the time.
            ahead: ((self.block_seconds() * 1e3 * 2.0).round() / 2e3) as f32 + c.ahead_ms / 1e3,
        };
        if setup != self.setup {
            self.setup = setup;
            self.send(Command::Midi(setup));
        }
        if let Some(m) = &self.midi {
            let now = (p.tracks.iter().map(|t| TrackRoute::of(p, t, c.pads_in_order)).collect(), selected);
            if now != self.routes {
                m.router().set_tracks(now.0.clone(), now.1);
                self.routes = now;
            }
        }
    }
    /// The next note played by hand.
    pub fn played(&mut self) -> Option<Played> {
        self.played.as_mut()?.pop().ok()
    }
    /// Length of an audio buffer as received.
    pub fn block_seconds(&self) -> f64 {
        self.output.as_ref().map_or(0.0, |o| o.stats.typical_frames() as f64 / o.rate as f64)
    }
    pub fn ticks_per_second(&self, own: Tempo) -> f64 {
        let ext = self.telemetry().map(|t| &t.midi).filter(|_| self.setup.follow).map(|m| m.bpm.get() as f64);
        ext.filter(|b| *b > 1.0).unwrap_or(own.bpm()) / 60.0 * PPQ as f64
    }

    pub fn rescan(&mut self) {
        if self.scan.is_none() {
            let (tx, rx) = channel();
            std::thread::spawn(move || {
                let _ = tx.send(list_devices());
            });
            self.scan = Some(rx);
        }
    }
    pub fn scanning(&self) -> bool {
        self.scan.is_some()
    }

    pub fn send(&mut self, c: Command) {
        if let Some(s) = &mut self.syncer {
            s.send(c);
        }
    }
    pub fn note(&mut self, track: usize, pitch: u8, vel: u8) {
        self.send(Command::NoteOn { track: track as u16, pitch, vel });
    }
    pub fn note_off(&mut self, track: usize, pitch: u8) {
        self.send(Command::NoteOff { track: track as u16, pitch });
    }
    /// Sound a note briefly.
    pub fn tap(&mut self, track: usize, pitch: u8, vel: u8) {
        self.note(track, pitch, vel);
        let off = Command::NoteOff { track: track as u16, pitch };
        self.later.push((Instant::now() + Duration::from_millis(220), off));
    }
    /// Play a short phrase on an instrument outside the song. `phrase` holds
    /// start and length in milliseconds, then pitch.
    pub fn preview(&mut self, t: &Track, assets: &[Asset], phrase: &[(u64, u64, u8)]) {
        let Some(rate) = self.output.as_ref().map(|o| o.rate) else { return };
        let find = |id: AssetId| assets.iter().find(|a| a.id == id).and_then(|a| a.data.clone());
        self.stop_preview();
        self.send(Command::Preview(Some(Box::new(TrackRt::new(t, &find, rate as f32)))));
        let now = Instant::now();
        for &(at, len, pitch) in phrase {
            let at = now + Duration::from_millis(at);
            self.later.push((at, Command::NoteOn { track: PREVIEW, pitch, vel: 100 }));
            self.later.push((at + Duration::from_millis(len), Command::NoteOff { track: PREVIEW, pitch }));
        }
        self.later.sort_by_key(|l| l.0);
    }
    pub fn stop_preview(&mut self) {
        self.later.retain(|l| {
            !matches!(l.1, Command::NoteOn { track: PREVIEW, .. } | Command::NoteOff { track: PREVIEW, .. })
        });
        self.send(Command::Preview(None));
    }
    pub fn set_monitor(&mut self, g: f32) {
        self.monitor = g;
        if let Some(o) = &self.output {
            o.stats.set_monitor(g);
        }
    }
    pub fn output(&self) -> Option<&Output> {
        self.output.as_ref()
    }
    pub fn telemetry(&self) -> Option<&Telemetry> {
        self.syncer.as_ref().map(Syncer::telemetry)
    }
    pub fn playing(&self) -> bool {
        self.telemetry().is_some_and(|t| t.playing.load(Relaxed))
    }
    pub fn tick(&self) -> u64 {
        self.telemetry().map_or(0, |t| t.tick.load(Relaxed))
    }
    pub fn song_mode(&self) -> bool {
        self.telemetry().is_some_and(|t| t.song_mode.load(Relaxed))
    }
    /// Playhead inside the pattern a track is playing.
    pub fn track_tick(&self, track: usize) -> Option<u32> {
        let t = self.telemetry()?;
        t.playing.load(Relaxed).then(|| t.track_tick.get(track).map(|v| v.load(Relaxed))).flatten()
    }
    /// The latest output for display, or `None` when audio is not running.
    /// Asking for it keeps the audio thread supplying it.
    pub fn scope(&self, out: &mut [[f32; 2]]) -> Option<u32> {
        let s = &self.telemetry()?.scope;
        s.wanted.store(true, Relaxed);
        s.latest(out);
        Some(s.rate())
    }
    pub fn stop_scope(&self) {
        if let Some(t) = self.telemetry() {
            t.scope.wanted.store(false, Relaxed);
        }
    }
    pub fn level(&self, c: ChannelId) -> (f32, f32) {
        let m = self.telemetry().and_then(|t| match c {
            ChannelId::Track(i) => t.tracks.get(i as usize),
            ChannelId::Return(i) => t.returns.get(i as usize),
            ChannelId::Master => Some(&t.master),
        });
        m.map_or((0.0, 0.0), |m| (m.l.get(), m.r.get()))
    }
}
