use crate::*;
use pf_model::*;

/// Keeps a running engine in step with the authoring project by sending only
/// what changed. Undo, preset loads and knob moves all take this one path.
pub struct Syncer {
    remote: Remote,
    last: Project,
    rate: u32,
}

/// A track must be rebuilt when its shape, rather than a value, changes.
fn same_shape(a: &Project, x: &Track, b: &Project, y: &Track) -> bool {
    let lanes = |t: &Track| t.instrument.lanes.iter().map(|l| (l.model, l.choke, l.sample)).collect::<Vec<_>>();
    let data = |p: &Project, t: &Track| {
        t.instrument
            .assets()
            .map(|id| p.asset(id).and_then(|a| a.data.as_ref()).map(std::sync::Arc::as_ptr))
            .collect::<Vec<_>>()
    };
    x.id == y.id
        && x.instrument.kind == y.instrument.kind
        && x.instrument.sample == y.instrument.sample
        && lanes(x) == lanes(y)
        && data(a, x) == data(b, y)
        && same_fx(&x.effects, &y.effects)
}
fn same_fx(a: &[Effect], b: &[Effect]) -> bool {
    a.len() == b.len() && a.iter().zip(b).all(|(a, b)| a.id == b.id && a.kind == b.kind)
}

fn same_music(a: &Project, b: &Project) -> bool {
    a.seed == b.seed
        && a.vary_chance == b.vary_chance
        && a.sig == b.sig
        && a.swing == b.swing
        && a.tempo == b.tempo
        && a.tempo_marks == b.tempo_marks
        && a.song == b.song
        && a.scenes == b.scenes
        && a.tracks.iter().zip(&b.tracks).all(|(x, y)| x.arp == y.arp && x.midi == y.midi && x.patterns == y.patterns)
}

fn diff_values(out: &mut Vec<Command>, c: ChannelId, a: (&[f32], &[Effect]), b: (&[f32], &[Effect])) {
    for (i, (x, y)) in a.0.iter().zip(b.0).enumerate() {
        if x != y {
            out.push(Command::Param(c, Target::Strip(i as u8), *y));
        }
    }
    for (s, (x, y)) in a.1.iter().zip(b.1).enumerate() {
        if x.bypass != y.bypass {
            out.push(Command::Bypass(c, s as u8, y.bypass));
        }
        for (i, (p, q)) in x.params.iter().zip(&y.params).enumerate() {
            if p != q {
                out.push(Command::Param(c, Target::Fx { slot: s as u8, param: i as u8 }, *q));
            }
        }
    }
}

/// Tell sidechains where their tracks are, wherever that has changed.
fn diff_keys(out: &mut Vec<Command>, c: ChannelId, a: (&Project, &[Effect]), b: (&Project, &[Effect])) {
    for (s, (x, y)) in a.1.iter().zip(b.1).enumerate() {
        let k = key_index(b.0, y);
        if key_index(a.0, x) != k {
            out.push(Command::Key(c, s as u8, k));
        }
    }
}

impl Syncer {
    pub fn new(remote: Remote, project: &Project, rate: u32) -> Self {
        Self { remote, last: project.performed().into_owned(), rate }
    }
    pub fn telemetry(&self) -> &Telemetry {
        &self.remote.telemetry
    }

    /// Free whatever the audio thread has finished with.
    pub fn collect(&mut self) {
        while self.remote.garbage.pop().is_ok() {}
    }

    /// Send one command. Returns false if the queue is full.
    pub fn send(&mut self, c: Command) -> bool {
        self.remote.commands.push(c).is_ok()
    }

    /// Bring the engine up to date with `p`. Returns false, having sent
    /// nothing, when the queue lacks room; calling again later is enough.
    pub fn sync(&mut self, p: &Project) -> bool {
        self.collect();
        let p = &*p.performed();
        let out = self.diff(p);
        if out.is_empty() {
            return true;
        }
        if self.remote.commands.slots() < out.len() {
            return false;
        }
        for c in out {
            // Cannot fail: this is the only producer and the space was checked.
            let _ = self.remote.commands.push(c);
        }
        self.last = p.clone();
        true
    }

    fn diff(&self, p: &Project) -> Vec<Command> {
        let old = &self.last;
        let fr = self.rate as f32;
        let assets = |id| p.asset(id).and_then(|a| a.data.clone());
        let mut out = vec![];
        let keep: Vec<Option<usize>> = p
            .tracks
            .iter()
            .map(|t| old.tracks.iter().position(|o| o.id == t.id).filter(|i| same_shape(old, &old.tracks[*i], p, t)))
            .collect();
        let relayout = old.tracks.len() != p.tracks.len() || keep.iter().enumerate().any(|(i, k)| *k != Some(i));
        if relayout {
            let slots = p
                .tracks
                .iter()
                .zip(&keep)
                .enumerate()
                .map(|(i, (t, k))| match k {
                    Some(i) => Slot::Keep(*i),
                    None => {
                        let mut n = Box::new(TrackRt::new(t, &assets, fr));
                        n.ch.set_keys(p, &t.effects);
                        n.sends = audible(p, i);
                        n.ch.snap_gate(heard(p, i));
                        Slot::New(n)
                    }
                })
                .collect();
            out.push(Command::Layout(Box::new(Layout {
                slots,
                tracks: p.tracks.iter().map(|_| None).collect(),
                map: vec![None; old.tracks.len()],
                song: Box::new(PlaySong::compile(p)),
            })));
        } else if !same_music(old, p) {
            out.push(Command::Song(Box::new(PlaySong::compile(p))));
        }
        for (i, (t, k)) in p.tracks.iter().zip(&keep).enumerate() {
            let c = ChannelId::Track(i as u16);
            if let Some(o) = k.map(|k| &old.tracks[k]) {
                diff_values(&mut out, c, (&o.strip, &o.effects), (&t.strip, &t.effects));
                diff_keys(&mut out, c, (old, &o.effects), (p, &t.effects));
                let (a, b) = (&o.instrument, &t.instrument);
                let n = if b.is_drum() { b.lanes.len() * DRUM_STRIDE as usize } else { b.params.len() };
                for id in 0..n as u16 {
                    if let Some(v) = b.param(id)
                        && a.param(id) != Some(v)
                    {
                        out.push(Command::Param(c, Target::Inst(id), v));
                    }
                }
            }
            let gates = |p: &Project, i| (heard(p, i), audible(p, i));
            let (sound, notes) = gates(p, i);
            if k.map(|k| gates(old, k)) != Some((sound, notes)) {
                out.push(Command::Gate { track: i as u16, sound, notes });
            }
        }
        let buses = old.returns.iter().zip(&p.returns).enumerate().map(|(i, b)| (ChannelId::Return(i as u8), b));
        for (id, (a, b)) in buses.chain([(ChannelId::Master, (&old.master, &p.master))]) {
            if same_fx(&a.effects, &b.effects) {
                diff_values(&mut out, id, (&a.strip, &a.effects), (&b.strip, &b.effects));
                diff_keys(&mut out, id, (old, &a.effects), (p, &b.effects));
            } else {
                let mut n = Box::new(Channel::new(&b.strip, &b.effects, fr, id == ChannelId::Master));
                n.set_keys(p, &b.effects);
                out.push(Command::Bus(id, n));
            }
        }
        let perform = Perform::of(&p.performance);
        if perform != Perform::of(&old.performance) {
            out.push(Command::Perform(perform));
        }
        out
    }
}
