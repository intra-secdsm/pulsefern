//! MIDI at the engine's edge. Messages come in and go out through bounded
//! queues and carry times, so that the threads that talk to devices need no
//! clock of their own. Nothing here knows about devices or allocates.
use pf_model::{MIDI_PORTS, PatternId, Tempo};
use rtrb::{Consumer, Producer, RingBuffer};
use std::f64::consts::TAU;
use std::sync::atomic::{AtomicU8, AtomicU64, Ordering::Relaxed};
use std::time::Instant;

use crate::AtomicF32;

const LIVE_CAPACITY: usize = 1024;
pub(crate) const OUT_CAPACITY: usize = 4096;
/// Notes that may sound on external equipment at once.
const MAX_SENT: usize = 640;
/// Room kept in the outgoing queue so that a note can always be ended.
const RESERVE: usize = MAX_SENT + 64;
/// Received messages handled per callback.
pub(crate) const LIVE_PER_CALL: usize = 256;
/// Ticks between two clock pulses.
const PULSE: f64 = pf_sequencer::PULSE as f64;
pub const CLOCK_TICKS: u64 = pf_sequencer::PULSE;
/// Ticks in one unit of a song position message, a sixteenth note.
pub(crate) const SIXTEENTH: u64 = pf_model::STEP as u64;
/// Beyond this distance following jumps instead of catching up.
const JUMP: f64 = pf_model::STEP as f64;
/// Most the tempo is bent to catch up.
const CATCH_UP: f64 = 0.12;
/// Seconds without a pulse after which the clock counts as lost.
const LOST: f64 = 0.5;
/// Tempos that a clock is believed to have. Outside of them pulses were
/// held up on their way and arrived together.
const SLOWEST: f64 = 10.0;
const FASTEST: f64 = 400.0;

/// Something received, on its way to the audio thread.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum LiveMsg {
    NoteOn {
        /// Chosen by the sender and unique among held notes.
        id: u32,
        track: u16,
        pitch: u8,
        vel: u8,
        /// Output port that must not receive the note, because it came from
        /// the same device.
        not_to: Option<u8>,
    },
    /// Ends the note wherever its track has moved to.
    NoteOff {
        id: u32,
    },
    /// Pitch bend as semitones for the track's own sound, and as the
    /// original 14-bit value for external equipment.
    Bend {
        track: u16,
        semitones: f32,
        raw: u16,
        not_to: Option<u8>,
    },
    /// Any other channel message, passed on to the track's MIDI output.
    Pass {
        track: u16,
        status: u8,
        data: [u8; 2],
        not_to: Option<u8>,
    },
    Clock,
    Start,
    Continue,
    Stop,
    /// Song position in sixteenth notes.
    Position(u16),
}

#[derive(Clone, Copy, Debug)]
pub struct Received {
    pub at: Instant,
    pub msg: LiveMsg,
}

/// Ports that receive clock are a setting of the computer, notes go to one port.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OutPort {
    Notes(u8),
    Clock,
}

#[derive(Clone, Copy, Debug)]
pub enum OutMsg {
    /// Output frame `frame` was computed for the time `at`, in a callback of
    /// `block` frames.
    Mark {
        frame: u64,
        at: Instant,
        block: u32,
    },
    Send {
        frame: u64,
        to: OutPort,
        len: u8,
        data: [u8; 3],
    },
    /// Silence every channel of every port.
    Panic,
}

/// A note played by hand, reported back with the musical position at which
/// the engine took it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Played {
    pub id: u32,
    pub track: u16,
    pub pitch: u8,
    /// Zero for the end of a note.
    pub vel: u8,
    /// Pattern and tick inside it, while the track is playing. During a
    /// count-in the tick is negative: the distance to the start.
    pub at: Option<(PatternId, i32)>,
    /// Position on a line that never jumps, to measure lengths.
    pub tick: u64,
    /// Seconds between its arrival and the callback that took it.
    pub waited: f32,
}

/// The other ends of the engine's MIDI queues.
pub struct MidiLink {
    pub live: Producer<Received>,
    pub out: Consumer<OutMsg>,
    pub played: Consumer<Played>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct MidiSetup {
    /// Send notes of the tracks that have an output.
    pub notes: bool,
    /// Send clock, start, stop and position.
    pub clock: bool,
    /// Follow a received clock instead of keeping time.
    pub follow: bool,
    /// Seconds by which to play ahead of the received clock, to make up for
    /// the time sound takes to leave the computer.
    pub ahead: f32,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(u8)]
pub enum SyncState {
    /// This program keeps the time.
    #[default]
    Off,
    /// No clock is arriving.
    NoClock,
    /// Clock is arriving and playback is stopped or about to start.
    Ready,
    Running,
}

/// For display only.
#[derive(Default)]
pub struct MidiStatus {
    state: AtomicU8,
    pub bpm: AtomicF32,
    /// Distance from the received clock, in milliseconds; positive is late.
    pub error_ms: AtomicF32,
    /// Typical deviation of single pulses from an even clock.
    pub jitter_ms: AtomicF32,
    /// See [`MidiStatus::place`].
    place: AtomicU64,
    /// Messages that could not be sent because the queue was full.
    pub dropped: AtomicU64,
}

impl MidiStatus {
    pub fn state(&self) -> SyncState {
        match self.state.load(Relaxed) {
            1 => SyncState::NoClock,
            2 => SyncState::Ready,
            3 => SyncState::Running,
            _ => SyncState::Off,
        }
    }
    /// While running: how many pulses this engine has received, and the tick
    /// that belongs to the latest one.
    pub fn place(&self) -> Option<(u32, u64)> {
        let v = self.place.load(Relaxed);
        (self.state() == SyncState::Running).then_some(((v >> 32) as u32, v & 0xFFFF_FFFF))
    }
    pub(crate) fn set_place(&self, pulses: u32, tick: u64) {
        self.place.store((pulses as u64) << 32 | tick.min(u32::MAX as u64), Relaxed);
    }
    pub(crate) fn set_state(&self, s: SyncState) {
        self.state.store(s as u8, Relaxed);
    }
}

/// Evens out the arrival times of clock pulses. A second-order loop: the
/// expected time of the next pulse and the spacing are both corrected by a
/// share of each pulse's error, a large one at first and a small one later.
#[derive(Clone, Debug)]
pub struct ClockFilter {
    rate: f64,
    seen: u32,
    /// Unexpected pulses in a row, and when the first of them came.
    odd: u32,
    odd_at: f64,
    raw: f64,
    /// Latest distances between pulses as received.
    gaps: [f64; 3],
    /// Estimated time of the latest pulse, in frames.
    pub at: f64,
    /// Estimated frames between pulses.
    pub period: f64,
    /// Mean square error.
    noise: f64,
}

impl ClockFilter {
    pub fn new(rate: u32) -> Self {
        Self {
            rate: rate as f64,
            seen: 0,
            odd: 0,
            odd_at: 0.0,
            raw: 0.0,
            gaps: [0.0; 3],
            at: 0.0,
            period: 0.0,
            noise: 0.0,
        }
    }
    /// `guess` is the tempo to assume before a second pulse has arrived.
    pub fn pulse(&mut self, at: f64, guess: Tempo) {
        let gap = at - self.raw;
        if self.seen == 0 || gap.abs() >= self.rate * LOST {
            *self = Self { seen: 1, raw: at, at, period: self.rate * 60.0 / (24.0 * guess.bpm()), ..Self::new(1) }
                .with_rate(self.rate);
            return;
        }
        // Pulses taken by different callbacks can appear in the wrong order
        // by a hair.
        let gap = gap.max(0.0);
        let at = self.raw + gap;
        self.raw = at;
        self.gaps = [self.gaps[1], self.gaps[2], gap];
        let frames = |bpm: f64| self.rate * 60.0 / (24.0 * bpm);
        let (least, most) = (frames(FASTEST), frames(SLOWEST));
        let fits = |p: f64| (least..=most).contains(&p);
        if self.seen == 1 {
            self.at = at;
            if fits(gap) {
                (self.seen, self.period) = (2, gap);
            }
            return;
        }
        self.seen = self.seen.saturating_add(1);
        let e = at - (self.at + self.period);
        self.at += self.period;
        if e.abs() > self.period * 0.6 {
            // Pulses held up on their way are ignored; several in a row at
            // even distances mean that the tempo has jumped.
            if self.odd == 0 {
                self.odd_at = at;
            }
            self.odd += 1;
            let need = if self.seen < 8 { 2 } else { 4 };
            let last = &self.gaps[if need == 2 { 1 } else { 0 }..];
            let (lo, hi) = last.iter().fold((f64::MAX, 0.0f64), |(l, h), g| (l.min(*g), h.max(*g)));
            let new = if self.odd >= need && hi < lo * 1.5 {
                last.iter().sum::<f64>() / last.len() as f64
            } else if self.odd >= 24 {
                (at - self.odd_at) / (self.odd - 1) as f64
            } else {
                return;
            };
            if fits(new) {
                (self.at, self.period, self.seen, self.odd) = (at, new, 2, 0);
            }
            return;
        }
        self.odd = 0;
        // Bandwidth in hertz: from 4 down to 0.7 within the first two beats.
        let band = (4.0 * 0.5f64.powf((self.seen - 2) as f64 / 18.0)).max(0.7);
        let w = (TAU * band * self.period / self.rate).min(0.7);
        self.at += std::f64::consts::SQRT_2 * w * e;
        self.period = (self.period + w * w * e).clamp(least, most);
        self.noise += (e * e - self.noise) * 0.04;
    }
    fn with_rate(mut self, rate: f64) -> Self {
        self.rate = rate;
        self
    }
    /// Whether pulses have kept coming until `now`.
    pub fn alive(&self, now: f64) -> bool {
        self.seen > 0 && now - self.raw < self.rate * LOST
    }
    pub fn bpm(&self) -> f64 {
        self.rate * 60.0 / (24.0 * self.period.max(1.0))
    }
    pub fn jitter_ms(&self) -> f64 {
        self.noise.sqrt() * 1e3 / self.rate
    }
}

/// Keeps the sequencer in step with a received clock.
pub(crate) struct Follower {
    pub filter: ClockFilter,
    /// Start here with the next pulse.
    pub armed: Option<u64>,
    /// Monotonic tick of the first pulse, and pulses since.
    run: Option<(u64, u64)>,
    /// Tempo for effects, which must not hear every small correction.
    pub steady: Tempo,
}

pub(crate) enum Step {
    Nothing,
    /// Play from this tick.
    Start(u64),
    /// Play at this tempo.
    Tempo(Tempo),
    /// Move by this many ticks.
    Jump(i64),
}

impl Follower {
    pub fn new(rate: u32) -> Self {
        Self { filter: ClockFilter::new(rate), armed: None, run: None, steady: Tempo::default() }
    }
    pub fn running(&self) -> bool {
        self.run.is_some()
    }
    pub fn halt(&mut self) {
        self.armed = None;
        self.run = None;
    }
    pub fn tempo(&self, ratio: f64) -> Tempo {
        // Wider than what a project may hold: the other side decides.
        Tempo((self.filter.bpm() * ratio * 1000.0).round().clamp(10_000.0, 1_000_000.0) as u32)
    }
    pub fn pulse(&mut self, at: f64, guess: Tempo) -> Step {
        self.filter.pulse(at, guess);
        let t = Tempo::from_bpm(self.filter.bpm());
        if (t.bpm() / self.steady.bpm() - 1.0).abs() > 0.004 {
            self.steady = t;
        }
        if let Some(tick) = self.armed.take() {
            return Step::Start(tick);
        }
        if let Some((_, n)) = &mut self.run {
            *n += 1;
        }
        Step::Nothing
    }
    /// The sequencer has started; `base` is its monotonic position.
    pub fn started(&mut self, base: u64) {
        self.run = Some((base, 0));
    }
    pub fn base(&self) -> Option<u64> {
        self.run.map(|r| r.0)
    }
    /// Ticks from where playback is, `done` after the first pulse, to where
    /// the other side is at its latest pulse.
    pub fn distance(&self, done: f64) -> Option<f64> {
        self.run.map(|r| PULSE * r.1 as f64 - done)
    }
    pub fn shift(&mut self, base: u64) {
        if let Some(r) = &mut self.run {
            r.0 = base;
        }
    }
    /// How to get to where the clock is at frame `now`. `done` is the
    /// distance played since the first pulse. Returns the error in ticks too.
    pub fn correct(&self, now: f64, done: f64) -> (f64, Step) {
        let Some((_, n)) = self.run else { return (0.0, Step::Nothing) };
        let err = PULSE * (n as f64 + (now - self.filter.at) / self.filter.period.max(1.0)) - done;
        if err.abs() > JUMP {
            return (err, Step::Jump(err as i64));
        }
        // Make up for the difference within about a quarter of a second.
        let speed = self.filter.bpm() / 60.0 * pf_model::PPQ as f64;
        let bend = (err / (speed * 0.25)).clamp(-CATCH_UP, CATCH_UP);
        (err, Step::Tempo(self.tempo(1.0 + bend)))
    }
}

#[derive(Clone, Copy, Debug)]
struct Sent {
    id: u32,
    track: u16,
    port: u8,
    status: u8,
    note: u8,
    /// Ended, but the message did not fit into the queue yet.
    due: Option<u64>,
}

/// Messages on their way out, and which notes still have to be ended.
pub(crate) struct Sender {
    out: Producer<OutMsg>,
    sent: Vec<Sent>,
    pub dropped: u64,
}

impl Sender {
    pub fn mark(&mut self, frame: u64, at: Instant, block: u32) {
        if self.out.slots() > RESERVE {
            let _ = self.out.push(OutMsg::Mark { frame, at, block });
        }
    }
    pub fn send(&mut self, frame: u64, to: OutPort, bytes: &[u8]) {
        let mut data = [0; 3];
        data[..bytes.len()].copy_from_slice(bytes);
        if self.out.slots() <= RESERVE {
            self.dropped += 1;
        } else {
            let _ = self.out.push(OutMsg::Send { frame, to, len: bytes.len() as u8, data });
        }
    }
    pub fn note_on(&mut self, frame: u64, id: u32, track: u16, (port, channel, note): (u8, u8, u8), vel: u8) {
        // The same key twice: the first note ends, as MIDI has no way to
        // tell the two apart.
        self.end(frame, |s| s.port == port && s.status == channel && s.note == note);
        if self.sent.len() >= MAX_SENT || self.out.slots() <= RESERVE {
            self.dropped += 1;
            return;
        }
        self.send(frame, OutPort::Notes(port), &[0x90 | channel, note, vel.max(1)]);
        self.sent.push(Sent { id, track, port, status: channel, note, due: None });
    }
    pub fn note_off(&mut self, frame: u64, id: u32) {
        self.end(frame, |s| s.id == id);
    }
    pub fn end_all(&mut self, frame: u64) {
        self.end(frame, |_| true);
    }
    fn end(&mut self, frame: u64, which: impl Fn(&Sent) -> bool) {
        for s in self.sent.iter_mut().filter(|s| s.due.is_none() && which(s)) {
            s.due = Some(frame);
        }
        self.flush();
    }
    /// Send the ends of notes. What does not fit stays and is tried again.
    pub fn flush(&mut self) {
        let out = &mut self.out;
        self.sent.retain(|s| {
            let Some(frame) = s.due else { return true };
            let to = OutPort::Notes(s.port);
            out.push(OutMsg::Send { frame, to, len: 3, data: [0x80 | s.status, s.note, 0] }).is_err()
        });
    }
    /// Follow a change of track order; notes of removed tracks end.
    pub fn remap(&mut self, frame: u64, map: &[Option<u16>]) {
        for s in self.sent.iter_mut().filter(|s| s.due.is_none()) {
            match map.get(s.track as usize).copied().flatten() {
                Some(t) => s.track = t,
                None => s.due = Some(frame),
            }
        }
        self.flush();
    }
    pub fn panic(&mut self) {
        if self.out.push(OutMsg::Panic).is_ok() {
            self.sent.clear();
        } else {
            self.end_all(0);
        }
    }
    #[cfg(test)]
    pub fn sounding(&self) -> usize {
        self.sent.len()
    }
}

/// Everything about MIDI the engine keeps.
pub(crate) struct MidiState {
    pub setup: MidiSetup,
    pub live: Consumer<Received>,
    pub played: Producer<Played>,
    pub sender: Sender,
    pub follow: Follower,
    /// Clock pulses received so far.
    pub pulses: u32,
    /// Receivers of our clock have to be started with the next sixteenth.
    pub joining: bool,
    /// The position they were told since they were last started.
    pub announced: Option<u64>,
    /// Frames until the next pulse while nothing plays.
    pub idle: f64,
    pub was_playing: bool,
}

impl MidiState {
    pub fn new(rate: u32) -> (Self, MidiLink) {
        let (live, live_rx) = RingBuffer::new(LIVE_CAPACITY);
        let (out_tx, out) = RingBuffer::new(OUT_CAPACITY);
        let (played_tx, played) = RingBuffer::new(LIVE_CAPACITY);
        let s = Self {
            setup: MidiSetup::default(),
            live: live_rx,
            played: played_tx,
            sender: Sender { out: out_tx, sent: Vec::with_capacity(MAX_SENT), dropped: 0 },
            follow: Follower::new(rate),
            pulses: 0,
            joining: false,
            announced: None,
            idle: 0.0,
            was_playing: false,
        };
        (s, MidiLink { live, out, played })
    }
    /// Tell receivers of our clock where they will start.
    pub fn announce(&mut self, frame: u64, tick: u64) {
        if self.announced != Some(tick) && tick > 0 {
            let u = (tick / SIXTEENTH) as u16 & 0x3FFF;
            self.sender.send(frame, OutPort::Clock, &[0xF2, (u & 0x7F) as u8, (u >> 7) as u8]);
        }
        self.announced = Some(tick);
    }
}

const _: () = assert!(RESERVE < OUT_CAPACITY && MIDI_PORTS < 128);

#[cfg(test)]
mod tests {
    use super::*;
    use pf_model::Rng;

    fn feed(f: &mut ClockFilter, from: f64, bpm: f64, n: usize, jitter: f64, rng: &mut Rng) -> f64 {
        let gap = 48_000.0 * 60.0 / (24.0 * bpm);
        for k in 0..n {
            f.pulse(from + gap * k as f64 + (rng.unit() as f64) * jitter * 48.0, Tempo::default());
        }
        from + gap * n as f64
    }

    #[test]
    fn an_uneven_clock_is_smoothed_and_tempo_changes_are_followed() {
        let mut rng = Rng::new(1);
        let mut f = ClockFilter::new(48_000);
        // USB delivers messages up to a millisecond late.
        let t = feed(&mut f, 1_000.0, 128.0, 24 * 8, 1.0, &mut rng);
        assert!((f.bpm() - 128.0).abs() < 0.3, "{}", f.bpm());
        let late = f.at - (t - 48_000.0 * 60.0 / (24.0 * 128.0));
        assert!((late - 24.0).abs() < 12.0, "the average delay is half a millisecond: {late}");
        assert!((0.1..0.5).contains(&f.jitter_ms()), "{}", f.jitter_ms());
        let t = feed(&mut f, t, 140.0, 24 * 8, 1.0, &mut rng);
        assert!((f.bpm() - 140.0).abs() < 0.3, "{}", f.bpm());
        // Twice as fast at once.
        let t = feed(&mut f, t, 280.0, 24 * 8, 1.0, &mut rng);
        assert!((f.bpm() - 280.0).abs() < 1.0, "{}", f.bpm());
        assert!(f.alive(t) && !f.alive(t + 48_000.0));
        // After a pause it starts afresh.
        feed(&mut f, t + 100_000.0, 90.0, 24 * 8, 0.0, &mut rng);
        assert!((f.bpm() - 90.0).abs() < 0.01, "{}", f.bpm());
    }

    #[test]
    fn a_late_pulse_does_not_disturb_the_tempo() {
        let mut f = ClockFilter::new(48_000);
        for k in 0..200 {
            let hold = if k == 150 { 900.0 } else { 0.0 };
            f.pulse(k as f64 * 1_000.0 + hold, Tempo::default());
        }
        assert!((f.bpm() - 120.0).abs() < 0.01, "{}", f.bpm());
        assert!((f.at - 199_000.0).abs() < 1.0);
    }

    #[test]
    fn pulses_that_arrive_together_do_not_change_the_tempo() {
        for (from, together) in [(100, 6), (100, 12), (0, 2), (1, 3), (4, 5)] {
            let mut f = ClockFilter::new(48_000);
            for k in 0..200 {
                let held = (from..from + together).contains(&k);
                let at = if held { from + together - 1 } else { k };
                // Taken by another callback, one seems to come too early.
                let hair = if k == 150 && !held { -1_000.4 } else { 0.0 };
                f.pulse(at as f64 * 1_000.0 + hair, Tempo::from_bpm(97.0));
                if k > from + together + 24 {
                    assert!((f.bpm() - 120.0).abs() < 4.0, "{from} {together} {k}: {}", f.bpm());
                }
                assert!(f.bpm() < 401.0);
            }
            assert!((f.bpm() - 120.0).abs() < 0.2, "{from} {together}: {}", f.bpm());
        }
    }

    #[test]
    fn note_ends_survive_a_full_queue() {
        let (mut s, mut link) = MidiState::new(48_000);
        for i in 0..2_000u32 {
            let to = ((i % 4) as u8, (i / 4 % 16) as u8, (i / 64) as u8);
            s.sender.note_on(0, i, 0, to, 100);
        }
        assert_eq!((s.sender.sounding(), s.sender.dropped), (MAX_SENT, 2_000 - MAX_SENT as u64));
        // Clock fills what room there is, except for the ends of notes.
        for _ in 0..OUT_CAPACITY {
            s.sender.send(0, OutPort::Clock, &[0xF8]);
        }
        s.sender.end_all(9);
        let mut held = std::collections::HashSet::new();
        while let Ok(m) = link.out.pop() {
            let OutMsg::Send { to: OutPort::Notes(port), data: [st, n, _], .. } = m else { continue };
            let key = (port, st & 15, n);
            assert!(if st & 0xf0 == 0x90 { held.insert(key) } else { held.remove(&key) });
        }
        assert!(held.is_empty() && s.sender.sounding() == 0);
    }
}
