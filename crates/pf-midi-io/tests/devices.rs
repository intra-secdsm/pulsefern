//! T16 for M7: devices that come and go, imitated.
use pf_engine::*;
use pf_midi_io::*;
use pf_model::*;
use std::any::Any;
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

#[derive(Default)]
struct World {
    ports: Ports,
    open: HashMap<String, InputHandler>,
    outs: Vec<String>,
    sent: Vec<(String, Vec<u8>)>,
    busy: bool,
    /// Ports opened so far.
    opened: usize,
}

#[derive(Clone, Default)]
struct Mock(Arc<Mutex<World>>);

struct Closer(Mock, String);
impl Drop for Closer {
    fn drop(&mut self) {
        self.0.0.lock().unwrap().open.remove(&self.1);
    }
}
struct Out(Mock, String);
impl Sink for Out {
    fn send(&mut self, b: &[u8]) -> Result<(), String> {
        let mut w = self.0.0.lock().unwrap();
        if !w.ports.outputs.iter().any(|p| p.name == self.1) {
            return Err("gone".into());
        }
        w.sent.push((self.1.clone(), b.to_vec()));
        Ok(())
    }
}
impl Drop for Out {
    fn drop(&mut self) {
        self.0.0.lock().unwrap().outs.retain(|o| *o != self.1);
    }
}

impl Backend for Mock {
    fn scan(&mut self) -> Result<Ports, String> {
        Ok(self.0.lock().unwrap().ports.clone())
    }
    fn open_input(&mut self, name: &str, h: InputHandler) -> Result<Box<dyn Any + Send>, String> {
        let mut w = self.0.lock().unwrap();
        if w.busy {
            return Err("in use".into());
        }
        w.opened += 1;
        assert!(w.open.insert(name.into(), h).is_none(), "{name} was opened twice");
        Ok(Box::new(Closer(self.clone(), name.into())))
    }
    fn open_output(&mut self, name: &str) -> Result<Box<dyn Sink>, String> {
        let mut w = self.0.lock().unwrap();
        w.opened += 1;
        w.outs.push(name.into());
        drop(w);
        Ok(Box::new(Out(self.clone(), name.into())))
    }
}

impl Mock {
    fn plug(&self, inputs: &[&str], outputs: &[&str]) {
        let own = |n: &[&str]| n.iter().map(|s| Port::from(*s)).collect();
        self.0.lock().unwrap().ports = Ports { inputs: own(inputs), outputs: own(outputs) };
    }
    fn play(&self, name: &str, bytes: &[u8]) -> bool {
        // Take the handler out, as a driver calls it without any lock.
        let Some(mut h) = self.0.lock().unwrap().open.remove(name) else { return false };
        h(bytes);
        self.0.lock().unwrap().open.insert(name.into(), h);
        true
    }
    fn is_open(&self, name: &str) -> bool {
        self.0.lock().unwrap().open.contains_key(name)
    }
}

fn until(what: &str, mut f: impl FnMut() -> bool) {
    let end = Instant::now() + Duration::from_secs(5);
    while !f() {
        assert!(Instant::now() < end, "timed out: {what}");
        std::thread::sleep(Duration::from_millis(2));
    }
}

fn project() -> Project {
    let mut p = Project::empty();
    p.add_track("Bass", Instrument::new(InstrumentKind::Bass)).unwrap();
    p.tracks[0].midi = Some(MidiSend { port: 0, channel: 2, sound: true });
    p
}

fn attach(m: &Midi, p: &Project) -> (Engine, Remote) {
    let (e, mut r) = Engine::new(p, 48_000);
    let MidiLink { live, out, .. } = r.midi.take().unwrap();
    m.connect(live, out, 48_000);
    m.router().set_tracks(p.tracks.iter().map(|t| TrackRoute::of(p, t, false)).collect(), Some(0));
    (e, r)
}

#[test]
fn devices_may_come_and_go_at_any_time() {
    let mock = Mock::default();
    let config = MidiConfig { outputs: [Some("Synth".into()), None, None, None], ..Default::default() };
    let m = Midi::new(mock.clone(), config.clone(), || {});
    let p = project();
    let (mut e, _r) = attach(&m, &p);
    let mut out = [0.0; 256];
    mock.plug(&["Keys", "Midi Through Port-0"], &["Synth"]);
    m.configure(&config);
    until("the keyboard opens", || mock.play("Keys", &[0x90, 60, 100]));
    assert!(!mock.is_open("Midi Through Port-0"), "loops are off unless asked for");
    e.process(&mut out);
    assert_eq!(e.active_voices(), 1);
    let i = m.info().inputs[0].clone();
    assert!(i.open && m.quiet_for(&i).unwrap() < Duration::from_secs(5));

    // Pulled out with the key down: the note ends.
    mock.plug(&[], &["Synth"]);
    m.configure(&config);
    until("the keyboard closes", || !mock.is_open("Keys") && m.info().inputs.is_empty());
    for _ in 0..2_000 {
        e.process(&mut out);
    }
    assert_eq!(e.active_voices(), 0);

    // Another program has it; as soon as that ends it works again, without
    // anything being asked of the user.
    mock.0.lock().unwrap().busy = true;
    mock.plug(&["Keys"], &["Synth"]);
    until("the error shows", || m.info().inputs.first().is_some_and(|i| i.error.as_deref() == Some("in use")));
    mock.0.lock().unwrap().busy = false;
    until("it is tried again", || mock.play("Keys", &[0x90, 60, 100, 60, 0]));

    // The channel can be changed while it is open.
    let mut c = config.clone();
    c.set_input(InputConfig { name: "Keys".into(), on: false, channel: None });
    m.configure(&c);
    until("switched off", || !mock.is_open("Keys"));
    drop(m);
    assert!(mock.0.lock().unwrap().outs.is_empty());
}

#[test]
fn what_sounds_outside_ends_when_the_engine_or_the_program_does() {
    let mock = Mock::default();
    mock.plug(&[], &["Synth"]);
    let config = MidiConfig {
        outputs: [Some("Synth".into()), Some("Synth".into()), None, None],
        clock_out: [true, true, false, false],
        ..Default::default()
    };
    let m = Midi::new(mock.clone(), config.clone(), || {});
    let mut p = project();
    let pat = p.tracks[0].patterns[0].id;
    let t = p.tracks[0].id;
    p.add_note(t, pat, Note::new(0, 16 * STEP, 45));
    until("the output opens", || m.info().outputs.first().is_some_and(|o| o.open));
    let play = |m: &Midi| {
        let (mut e, r) = attach(m, &p);
        e.handle(Command::Midi(MidiSetup { notes: true, clock: true, ..Default::default() }));
        e.handle(Command::Play { tick: 0, count_in: 0 });
        let mut out = [0.0; 512];
        let zero = Instant::now();
        for k in 0..20 {
            let at = zero + Duration::from_secs_f64(k as f64 * 256.0 / 48_000.0);
            std::thread::sleep(at.saturating_duration_since(Instant::now()));
            e.process_at(&mut out, Some(Due { at, block: 256 }));
        }
        (e, r)
    };
    let count = |b: u8| mock.0.lock().unwrap().sent.iter().filter(|s| s.1[0] == b).count();
    let one = play(&m);
    until("the note starts", || count(0x92) == 1);
    assert_eq!(count(0xFA), 1, "one device gets one start, however many ports lead to it");
    drop(one);
    let two = play(&m);
    until("again", || count(0x92) == 2);
    assert_eq!((count(0x82), count(0xFC)), (1, 1), "a new engine ends the old one's notes");
    drop(m);
    drop(two);
    assert_eq!((count(0x82), count(0xFC)), (2, 2));
}

#[test]
fn twins_and_quick_hands_are_told_apart() {
    let mock = Mock::default();
    let port = |name: &str, id: &str| Port { name: name.into(), id: id.into() };
    let set = |inputs: Vec<Port>, outputs: Vec<Port>| mock.0.lock().unwrap().ports = Ports { inputs, outputs };
    let config = MidiConfig { outputs: [Some("Pad".into()), None, None, None], ..Default::default() };
    let twins = || vec![port("Pad", "20:0"), port("Pad #2", "24:0")];
    set(twins(), twins());
    let m = Midi::new(mock.clone(), config.clone(), || {});
    until("both open", || mock.is_open("Pad") && mock.is_open("Pad #2"));
    let opened = || mock.0.lock().unwrap().opened;
    let n = opened();
    m.configure(&config);
    std::thread::sleep(Duration::from_millis(50));
    assert_eq!(opened(), n, "what works stays open");
    // The first one leaves, and the other takes over its name.
    set(vec![port("Pad", "24:0")], vec![port("Pad", "24:0")]);
    m.configure(&config);
    until("the other is opened by its new name", || !mock.is_open("Pad #2") && mock.is_open("Pad"));
    assert_eq!(opened(), n + 2, "input and output");
    // Out and in again between two looks.
    set(vec![port("Pad", "24:0 again")], vec![port("Pad", "24:0 again")]);
    m.configure(&config);
    until("opened afresh", || opened() == n + 4 && mock.is_open("Pad"));
}

#[test]
fn a_change_at_one_port_leaves_the_others_alone() {
    let mock = Mock::default();
    mock.plug(&[], &["One", "Two"]);
    let mut config = MidiConfig { outputs: [Some("One".into()), None, None, None], ..Default::default() };
    config.clock_out = [true, true, false, false];
    let m = Midi::new(mock.clone(), config.clone(), || {});
    let p = project();
    until("the output opens", || m.info().outputs.first().is_some_and(|o| o.open));
    let (mut e, _r) = attach(&m, &p);
    e.handle(Command::Midi(MidiSetup { notes: true, clock: true, ..Default::default() }));
    e.handle(Command::Play { tick: 0, count_in: 0 });
    let zero = Instant::now();
    let mut out = [0.0; 512];
    for k in 0..150u32 {
        let at = zero + Duration::from_secs_f64(k as f64 * 256.0 / 48_000.0);
        std::thread::sleep(at.saturating_duration_since(Instant::now()));
        e.process_at(&mut out, Some(Due { at, block: 256 }));
        if k == 50 {
            config.outputs[1] = Some("Two".into());
            m.configure(&config);
        }
    }
    let w = mock.0.lock().unwrap();
    let to = |n: &str, b: u8| w.sent.iter().filter(|s| s.0 == n && s.1[0] == b).count();
    assert_eq!((to("One", 0xFA), to("One", 0xFC), to("One", 0xFB)), (1, 0, 0));
    assert_eq!((to("Two", 0xF2), to("Two", 0xFB)), (1, 1), "the late one is started as well");
    assert!(to("One", 0xF8) > to("Two", 0xF8) && to("Two", 0xF8) > 10);
}
