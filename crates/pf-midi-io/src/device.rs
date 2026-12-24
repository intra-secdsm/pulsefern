//! Keeps the wanted devices open while they come and go.
use crate::sender::{self, ToSender};
use crate::{Backend, InEvent, InputConfig, Message, MidiConfig, Parser, Port, Ports, Router};
use pf_engine::{OutMsg, Received};
use rtrb::{Consumer, Producer};
use std::any::Any;
use std::collections::BTreeMap;
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::sync::mpsc::{Receiver, Sender, channel, sync_channel};
use std::sync::{Arc, Mutex, MutexGuard};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

/// How often to look for devices that were plugged in or pulled out.
const SCAN: Duration = Duration::from_secs(1);
/// Inputs open at once; note ids have room for this many.
const MAX_INPUTS: usize = 32;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PortInfo {
    pub name: String,
    pub open: bool,
    pub error: Option<String>,
    slot: Option<u8>,
}

/// What there is and what is in use, for display.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MidiInfo {
    pub inputs: Vec<PortInfo>,
    pub outputs: Vec<PortInfo>,
    /// Why MIDI does not work at all.
    pub error: Option<String>,
}

type Wake = Arc<dyn Fn() + Send + Sync>;

/// State shared between the window, the drivers' threads and the manager.
struct Shared {
    router: Mutex<Router>,
    info: Mutex<MidiInfo>,
    config: Mutex<MidiConfig>,
    zero: Instant,
    /// Milliseconds since `zero` of the latest message, by input.
    seen: [AtomicU64; MAX_INPUTS],
    wake: Wake,
}

/// A poisoned lock only means that a thread died while holding it; the data
/// is still usable, and a stuck note would be worse.
fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

pub struct Midi {
    shared: Arc<Shared>,
    /// Asks the manager to look again now; closing it ends the manager.
    poke: Option<Sender<()>>,
    out: Sender<ToSender>,
    events: Receiver<InEvent>,
    threads: Vec<JoinHandle<()>>,
}

impl Midi {
    /// `wake` is called from other threads when there is something to show.
    pub fn new(backend: impl Backend, config: MidiConfig, wake: impl Fn() + Send + Sync + 'static) -> Self {
        let (events_tx, events) = sync_channel(1024);
        let mut router = Router::new(events_tx);
        router.configure(&config);
        let shared = Arc::new(Shared {
            router: Mutex::new(router),
            info: Mutex::default(),
            config: Mutex::new(config),
            zero: Instant::now(),
            seen: [const { AtomicU64::new(0) }; MAX_INPUTS],
            wake: Arc::new(wake),
        });
        let (poke, poked) = channel();
        let (out, out_rx) = channel();
        let (failed_tx, failed) = channel();
        let mut threads = vec![];
        let spawn =
            |name: &str, f: Box<dyn FnOnce() + Send>| std::thread::Builder::new().name(name.into()).spawn(f).ok();
        let m = Manager {
            shared: shared.clone(),
            backend: Box::new(backend),
            out: out.clone(),
            failed,
            inputs: BTreeMap::new(),
            outputs: BTreeMap::new(),
        };
        threads.extend(spawn("midi devices", Box::new(move || m.run(&poked))));
        threads.extend(spawn("midi out", Box::new(move || sender::run(&out_rx, &failed_tx))));
        Self { shared, poke: Some(poke), out, events, threads }
    }

    /// Attach a new engine.
    /// Returns how many clock pulses came before it was attached.
    pub fn connect(&self, live: Producer<Received>, out: Consumer<OutMsg>, rate: u32) -> u64 {
        let before = lock(&self.shared.router).connect(live);
        let _ = self.out.send(ToSender::Queue(out, rate));
        before
    }
    pub fn configure(&self, c: &MidiConfig) {
        *lock(&self.shared.config) = c.clone();
        lock(&self.shared.router).configure(c);
        if let Some(p) = &self.poke {
            let _ = p.send(());
        }
    }
    pub fn router(&self) -> MutexGuard<'_, Router> {
        lock(&self.shared.router)
    }
    pub fn info(&self) -> MidiInfo {
        lock(&self.shared.info).clone()
    }
    /// Mapped controls that were moved, and everything while learning.
    pub fn events(&self) -> impl Iterator<Item = InEvent> + '_ {
        self.events.try_iter()
    }
    /// Time since an input sent something other than clock.
    pub fn quiet_for(&self, p: &PortInfo) -> Option<Duration> {
        let ms = self.shared.seen[p.slot? as usize % MAX_INPUTS].load(Relaxed);
        (ms > 0).then(|| self.shared.zero.elapsed().saturating_sub(Duration::from_millis(ms)))
    }
}

impl Drop for Midi {
    fn drop(&mut self) {
        self.poke = None;
        let _ = self.out.send(ToSender::Quit);
        for t in self.threads.drain(..) {
            let _ = t.join();
        }
    }
}

struct Input {
    slot: u8,
    /// Which of the ports of this name it is.
    id: String,
    /// The settings the open port was given.
    config: InputConfig,
    _port: Box<dyn Any + Send>,
}

struct Manager {
    shared: Arc<Shared>,
    backend: Box<dyn Backend>,
    out: Sender<ToSender>,
    failed: Receiver<(String, String)>,
    inputs: BTreeMap<String, Result<Input, String>>,
    /// By name, the id of the open port.
    outputs: BTreeMap<String, Result<String, String>>,
}

impl Manager {
    fn run(mut self, poked: &Receiver<()>) {
        use std::sync::mpsc::RecvTimeoutError::Disconnected;
        loop {
            self.update();
            if poked.recv_timeout(SCAN) == Err(Disconnected) {
                break;
            }
            while poked.try_recv().is_ok() {}
        }
        let names: Vec<String> = self.inputs.keys().cloned().collect();
        names.iter().for_each(|n| self.close_input(n));
    }

    /// Closing waits for the driver's thread, which may be waiting for the
    /// router, so the router must not be locked here before it is closed.
    fn close_input(&mut self, name: &str) {
        if let Some(Ok(i)) = self.inputs.remove(name) {
            let slot = i.slot;
            drop(i);
            lock(&self.shared.router).forget(slot);
        }
    }

    fn open_input(&mut self, c: InputConfig, id: String) -> Result<Input, String> {
        let used: Vec<u8> = self.inputs.values().flatten().map(|i| i.slot).collect();
        let slot = (0..MAX_INPUTS as u8).find(|s| !used.contains(s)).ok_or("Too many MIDI inputs are open.")?;
        self.shared.seen[slot as usize].store(0, Relaxed);
        let (shared, config) = (self.shared.clone(), c.clone());
        let mut parser = Parser::default();
        let port = self.backend.open_input(
            &c.name,
            Box::new(move |bytes| {
                let at = Instant::now();
                let mut show = false;
                parser.feed(bytes, |m| {
                    lock(&shared.router).receive(slot, &config, m, at);
                    show |= matches!(m, Message::Channel(..));
                });
                if show {
                    let ms = shared.zero.elapsed().as_millis() as u64;
                    shared.seen[slot as usize].store(ms.max(1), Relaxed);
                    (shared.wake)();
                }
            }),
        )?;
        Ok(Input { slot, id, config: c, _port: port })
    }

    fn update(&mut self) {
        lock(&self.shared.router).retry();
        let config = lock(&self.shared.config).clone();
        let (ports, error) = match self.backend.scan() {
            Ok(p) => (p, None),
            Err(e) => (Ports::default(), Some(e)),
        };

        let wanted: Vec<(InputConfig, &String)> = ports
            .inputs
            .iter()
            .map(|p| (config.input(&p.name), &p.id))
            .filter(|(c, _)| c.on || config.clock_in.as_deref() == Some(&c.name))
            .collect();
        let old: Vec<String> = self.inputs.keys().cloned().collect();
        for name in old {
            // A port that failed is tried again each time.
            let keep = matches!(&self.inputs[&name], Ok(i) if wanted.contains(&(i.config.clone(), &i.id)));
            if !keep {
                self.close_input(&name);
                self.inputs.remove(&name);
            }
        }
        for (c, id) in wanted {
            if !self.inputs.contains_key(&c.name) {
                let name = c.name.clone();
                let i = self.open_input(c, id.clone());
                self.inputs.insert(name, i);
            }
        }

        for (name, e) in self.failed.try_iter() {
            self.outputs.insert(name, Err(e));
        }
        let wanted: Vec<&Port> =
            ports.outputs.iter().filter(|p| config.outputs.iter().flatten().any(|n| *n == p.name)).collect();
        let old: Vec<String> = self.outputs.keys().cloned().collect();
        for name in old {
            let keep = matches!(&self.outputs[&name], Ok(id) if wanted.iter().any(|p| p.name == name && p.id == *id));
            if !keep {
                self.outputs.remove(&name);
                let _ = self.out.send(ToSender::Close(name));
            }
        }
        let _ = self.out.send(ToSender::Setup {
            ports: config.outputs.clone(),
            clock: config.clock_out,
            delay_ms: config.delay_ms,
        });
        for Port { name, id } in wanted {
            if !self.outputs.contains_key(name) {
                let r = self.backend.open_output(name).map(|sink| {
                    let _ = self.out.send(ToSender::Open(name.clone(), sink));
                    id.clone()
                });
                self.outputs.insert(name.clone(), r);
            }
        }

        let info = MidiInfo {
            inputs: ports
                .inputs
                .into_iter()
                .map(|Port { name, .. }| {
                    let i = self.inputs.get(&name);
                    PortInfo {
                        open: matches!(i, Some(Ok(_))),
                        error: i.and_then(|i| i.as_ref().err().cloned()),
                        slot: i.and_then(|i| i.as_ref().ok()).map(|i| i.slot),
                        name,
                    }
                })
                .collect(),
            outputs: ports
                .outputs
                .into_iter()
                .map(|Port { name, .. }| {
                    let o = self.outputs.get(&name);
                    let error = o.and_then(|o| o.as_ref().err().cloned());
                    PortInfo { open: matches!(o, Some(Ok(_))), error, slot: None, name }
                })
                .collect(),
            error,
        };
        let mut shown = lock(&self.shared.info);
        if *shown != info {
            *shown = info;
            drop(shown);
            (self.shared.wake)();
        }
    }
}
