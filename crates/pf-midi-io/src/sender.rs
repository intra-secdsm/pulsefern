//! Sends what the engine has played at the moment it is heard. The engine
//! works in blocks and ahead of time, so each message carries the output
//! frame it belongs to, and this thread waits until that frame is due.
use crate::Sink;
use pf_engine::{OutMsg, OutPort};
use pf_model::MIDI_PORTS;
use rtrb::Consumer;
use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender};
use std::time::{Duration, Instant};

/// Longest wait between two looks at the engine's queue.
const TICK: Duration = Duration::from_millis(1);
const IDLE: Duration = Duration::from_millis(20);

/// Tells when an output frame is due. Callbacks come at uneven times, but
/// the sound card's clock is even.
#[derive(Default)]
pub struct FrameClock {
    rate: f64,
    zero: Option<(Instant, u64)>,
    /// Seconds by which callbacks come later than counted from `zero`.
    offset: f64,
    /// Seconds in a callback.
    block: f64,
}

impl FrameClock {
    pub fn new(rate: u32) -> Self {
        Self { rate: rate as f64, ..Default::default() }
    }
    /// `block` is the length of the callback that computes the frame.
    pub fn mark(&mut self, frame: u64, at: Instant, block: u32) {
        let block = block as f64 / self.rate;
        // The largest block counts, as some systems vary the size.
        self.block = if block > self.block { block } else { self.block + (block - self.block) * 0.002 };
        let Some((zero, first)) = self.zero.filter(|z| frame >= z.1) else {
            (self.zero, self.offset) = (Some((at, frame)), 0.0);
            return;
        };
        let e = seconds(at, zero) - (frame - first) as f64 / self.rate - self.offset;
        if e.abs() > 0.05 {
            // The device has paused or skipped.
            (self.zero, self.offset) = (Some((at, frame)), 0.0);
        } else {
            self.offset += e * 0.02;
        }
    }
    /// When the frame reaches the sound card: one block after its callback.
    pub fn due(&self, frame: u64) -> Option<Instant> {
        let (zero, first) = self.zero?;
        let s = (frame as f64 - first as f64) / self.rate + self.offset + self.block;
        Some(shift(zero, s))
    }
}

fn seconds(a: Instant, b: Instant) -> f64 {
    if a >= b { (a - b).as_secs_f64() } else { -(b - a).as_secs_f64() }
}
fn shift(t: Instant, s: f64) -> Instant {
    let d = Duration::from_secs_f64(s.abs().min(1e6));
    if s >= 0.0 { t + d } else { t.checked_sub(d).unwrap_or(t) }
}

pub(crate) enum ToSender {
    /// A new engine's queue and its sample rate.
    Queue(Consumer<OutMsg>, u32),
    Open(String, Box<dyn Sink>),
    Close(String),
    Setup {
        ports: [Option<String>; MIDI_PORTS],
        clock: [bool; MIDI_PORTS],
        delay_ms: f32,
    },
    Quit,
}

struct Output {
    sink: Box<dyn Sink>,
    /// Channel and note of what is sounding.
    held: HashSet<(u8, u8)>,
    running: bool,
    /// Has been told the position at which it will start.
    told: bool,
    broken: bool,
}

/// Where receivers of our clock are, for those that join late.
#[derive(Default)]
struct Count {
    running: bool,
    /// Clock pulses from the beginning of the song to the next one.
    next: u64,
}

impl Count {
    /// Take in a message. Returns the number of a pulse sent while running.
    fn follow(&mut self, b: &[u8]) -> Option<u64> {
        match *b {
            [0xF2, a, b] => self.next = (a as u64 | (b as u64) << 7) * 6,
            [0xFA] => (self.running, self.next) = (true, 0),
            [0xFB] => self.running = true,
            [0xFC] => self.running = false,
            [0xF8] if self.running => {
                self.next += 1;
                return Some(self.next - 1);
            }
            _ => {}
        }
        None
    }
}

impl Output {
    fn send(&mut self, b: &[u8]) -> Result<(), String> {
        match b[0] & 0xF0 {
            0x90 => _ = self.held.insert((b[0] & 15, b[1])),
            0x80 => _ = self.held.remove(&(b[0] & 15, b[1])),
            _ if b[0] == 0xFA || b[0] == 0xFB => (self.running, self.told) = (true, false),
            _ if b[0] == 0xFC => self.running = false,
            _ => {}
        }
        self.sink.send(b)
    }
    /// Before pulse number `n`: start a device that was plugged in or chosen
    /// while the others are running. It can only start on a sixteenth note.
    fn join(&mut self, n: u64) -> Result<(), String> {
        if self.running {
            return Ok(());
        }
        let at = n.div_ceil(6);
        if n % 6 == 5 || (n.is_multiple_of(6) && !self.told) {
            let at = (at & 0x3FFF) as u16;
            self.send(&[0xF2, (at & 0x7F) as u8, (at >> 7) as u8])?;
            self.told = true;
        }
        if n.is_multiple_of(6) { self.send(&[0xFB]) } else { Ok(()) }
    }
    fn end_notes(&mut self) {
        for (c, n) in std::mem::take(&mut self.held) {
            let _ = self.sink.send(&[0x80 | c, n, 0]);
        }
    }
    fn stop(&mut self) {
        self.told = false;
        if std::mem::take(&mut self.running) {
            let _ = self.sink.send(&[0xFC]);
        }
    }
    /// Leave the device silent.
    fn finish(&mut self) {
        self.end_notes();
        self.stop();
    }
    fn panic(&mut self) {
        self.finish();
        for c in 0..16 {
            for m in [[0xB0 | c, 64, 0], [0xB0 | c, 123, 0], [0xB0 | c, 120, 0], [0xE0 | c, 0, 0x40]] {
                let _ = self.sink.send(&m);
            }
        }
    }
}

/// The body of the sending thread. `failed` hears of outputs that no longer
/// accept messages.
pub(crate) fn run(rx: &Receiver<ToSender>, failed: &Sender<(String, String)>) {
    let mut queue: Option<Consumer<OutMsg>> = None;
    let mut clock = FrameClock::default();
    let mut outs: HashMap<String, Output> = HashMap::new();
    let mut ports: [Option<String>; MIDI_PORTS] = Default::default();
    let mut clocked = [false; MIDI_PORTS];
    let mut delay = 0.0;
    let mut count = Count::default();
    let mut waiting: VecDeque<OutMsg> = VecDeque::new();
    loop {
        let next = match waiting.front() {
            Some(OutMsg::Send { frame, .. }) => clock.due(*frame).map(|t| shift(t, delay)),
            _ => None,
        };
        let wait = if outs.is_empty() { IDLE } else { TICK };
        let wait = next.map_or(wait, |t| wait.min(t.saturating_duration_since(Instant::now())));
        match rx.recv_timeout(wait) {
            Ok(ToSender::Queue(q, rate)) => {
                // The old engine is gone and with it the ends of its notes.
                waiting.clear();
                outs.values_mut().for_each(Output::finish);
                queue = Some(q);
                clock = FrameClock::new(rate);
                count = Count::default();
            }
            Ok(ToSender::Open(name, sink)) => {
                outs.insert(name, Output { sink, held: HashSet::new(), running: false, told: false, broken: false });
            }
            Ok(ToSender::Close(name)) => {
                if let Some(mut o) = outs.remove(&name) {
                    o.finish();
                }
            }
            Ok(ToSender::Setup { ports: p, clock: c, delay_ms }) => {
                // Only what a device no longer gets has to end.
                for (name, o) in &mut outs {
                    let has = |p: &[Option<String>; MIDI_PORTS], i: usize| p[i].as_ref() == Some(name);
                    let timed = |p, c: &[bool; MIDI_PORTS]| (0..MIDI_PORTS).any(|i| has(p, i) && c[i]);
                    if (0..MIDI_PORTS).any(|i| has(&ports, i) && !has(&p, i)) {
                        o.end_notes();
                    }
                    if !timed(&p, &c) {
                        o.stop();
                    }
                }
                (ports, clocked, delay) = (p, c, delay_ms as f64 / 1e3);
            }
            Ok(ToSender::Quit) | Err(RecvTimeoutError::Disconnected) => {
                outs.values_mut().for_each(Output::finish);
                return;
            }
            Err(RecvTimeoutError::Timeout) => {}
        }
        while let Some(Ok(m)) = queue.as_mut().map(Consumer::pop) {
            match m {
                OutMsg::Mark { frame, at, block } => clock.mark(frame, at, block),
                OutMsg::Send { .. } => waiting.push_back(m),
                OutMsg::Panic => {
                    waiting.clear();
                    outs.values_mut().for_each(Output::panic);
                }
            }
        }
        let now = Instant::now();
        while let Some(OutMsg::Send { frame, to, len, data }) = waiting.front().copied() {
            if clock.due(frame).is_some_and(|t| shift(t, delay) > now) {
                break;
            }
            waiting.pop_front();
            let data = &data[..len as usize];
            let pulse = if to == OutPort::Clock { count.follow(data) } else { None };
            let mut done: [Option<&String>; MIDI_PORTS] = [None; MIDI_PORTS];
            for (i, name) in ports.iter().enumerate() {
                let Some(name) = name else { continue };
                let wanted = match to {
                    OutPort::Notes(p) => p as usize == i,
                    OutPort::Clock => clocked[i],
                };
                // Two ports may lead to one device, which needs one clock.
                if !wanted || done.contains(&Some(name)) {
                    continue;
                }
                done[i] = Some(name);
                if let Some(o) = outs.get_mut(name).filter(|o| !o.broken)
                    && let Err(e) = pulse.map_or(Ok(()), |n| o.join(n)).and_then(|()| o.send(data))
                {
                    o.broken = true;
                    let _ = failed.send((name.clone(), e));
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn uneven_callbacks_give_even_times() {
        let mut c = FrameClock::new(48_000);
        let mut rng = pf_model::Rng::new(5);
        let zero = Instant::now();
        let mut worst = 0.0f64;
        for k in 0..4_000u64 {
            // Callbacks of 512 frames come up to 3 ms late, and the sound
            // card runs 50 parts in a million fast.
            let even = k as f64 * 512.0 / 48_000.0 / 1.000_05;
            c.mark(k * 512, zero + Duration::from_secs_f64(even + rng.unit() as f64 * 0.003), 512);
            if k > 400 {
                let t = seconds(c.due(k * 512 + 100).unwrap(), zero);
                let want = even + 0.0015 + 612.0 / 48_000.0;
                worst = worst.max((t - want).abs());
            }
        }
        assert!(worst < 0.000_6, "{:.3} ms", worst * 1e3);
        // After a pause the times jump at once.
        let late = zero + Duration::from_secs(100);
        c.mark(4_000 * 512, late, 512);
        assert!((seconds(c.due(4_000 * 512).unwrap(), late) - 512.0 / 48_000.0).abs() < 1e-3);
        // A large callback computed in two parts is heard after all of it.
        let mut c = FrameClock::new(48_000);
        for k in 0..100u64 {
            let at = zero + Duration::from_secs_f64((k * 1_024) as f64 / 48_000.0);
            c.mark(k * 1_024, at, 2_048);
            assert!((seconds(c.due(k * 1_024).unwrap(), at) - 2_048.0 / 48_000.0).abs() < 1e-6);
        }
    }

    #[test]
    fn a_device_that_joins_late_is_started_in_time_with_the_others() {
        use std::sync::{Arc, Mutex};
        #[derive(Clone, Default)]
        struct Tape(Arc<Mutex<Vec<Vec<u8>>>>);
        impl Sink for Tape {
            fn send(&mut self, b: &[u8]) -> Result<(), String> {
                self.0.lock().unwrap().push(b.to_vec());
                Ok(())
            }
        }
        for first in 0..12u64 {
            let tape = Tape::default();
            let sink = Box::new(tape.clone());
            let mut o = Output { sink, held: HashSet::new(), running: false, told: false, broken: false };
            let mut c = Count::default();
            assert_eq!(c.follow(&[0xF8]), None);
            c.follow(&[0xF2, 4, 0]);
            c.follow(&[0xFB]);
            for k in 0..30 {
                let n = c.follow(&[0xF8]).unwrap();
                assert_eq!(n, 24 + k);
                if k >= first {
                    o.join(n).unwrap();
                    o.send(&[0xF8]).unwrap();
                }
            }
            let t = tape.0.lock().unwrap();
            let go = t.iter().position(|m| m[..] == [0xFB]).unwrap() as u64;
            let told: Vec<_> = t.iter().filter(|m| m[0] == 0xF2).collect();
            let pulses = t[..go as usize].iter().filter(|m| m[..] == [0xF8]).count() as u64;
            assert_eq!(told.len(), 1, "{t:?}");
            assert_eq!((first + pulses) % 6, 0);
            assert_eq!(told[0][1] as u64 * 6, 24 + first + pulses, "{first}: {t:?}");
            assert_eq!(t.iter().filter(|m| m[..] == [0xFB]).count(), 1);
        }
    }
}
