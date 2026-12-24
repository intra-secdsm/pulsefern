//! Owns the output stream and the link to the engine, and keeps both alive.
use pf_audio_io::*;
use pf_engine::{ChannelId, Command, Engine, Mode, PREVIEW, Remote, Syncer, Telemetry, TrackRt};
use pf_model::*;
use std::sync::atomic::Ordering::Relaxed;
use std::sync::mpsc::{Receiver, channel};
use std::time::{Duration, Instant};

const RETRY: Duration = Duration::from_secs(2);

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
        }
    }

    /// Open the configured device, falling back to the default one and finally
    /// to a silent clock, so that editing always works.
    pub fn open(&mut self, p: &Project) {
        let resume = self
            .telemetry()
            .map(|t| (t.playing.load(Relaxed), t.tick.load(Relaxed), t.song_mode.load(Relaxed), t.scene.load(Relaxed)));
        self.output = None;
        self.syncer = None;
        let mut remote = None;
        let mut build = |rate| {
            let (e, r) = Engine::new(p, rate);
            remote = Some((r, rate));
            e
        };
        self.error = None;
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
        let out = out.unwrap_or_else(|e| {
            self.error = Some(format!("{e} Playing silently; retrying in the background."));
            self.retry = Some(Instant::now() + RETRY);
            Output::silent(build(48_000))
        });
        out.stats.set_monitor(self.monitor);
        self.output = Some(out);
        self.syncer = remote.map(|(r, rate): (Remote, u32)| Syncer::new(r, p, rate));
        if self.metronome {
            self.send(Command::Metronome(true));
        }
        self.send(Command::Loop(self.looped));
        if let Some((playing, tick, song, scene)) = resume {
            self.send(Command::SetMode(if song { Mode::Song } else { Mode::Scene }));
            self.send(Command::Launch(scene as usize, pf_engine::Quant::Now));
            self.send(if playing { Command::Play { tick, count_in: 0 } } else { Command::Seek(tick) });
        }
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
            self.open(p);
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
