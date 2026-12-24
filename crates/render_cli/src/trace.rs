use pf_engine::*;
use pf_model::*;
use pf_project::sha256_hex;
use serde_json::{Value, json};

/// A scheduled event at its absolute sample position.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Ev {
    pub sample: u64,
    pub track: u16,
    pub id: u32,
    /// Pitch and velocity of a trigger; `None` for a release.
    pub on: Option<(u8, u8)>,
}

impl From<&Traced> for Ev {
    fn from(t: &Traced) -> Self {
        Self { sample: t.sample, track: t.track, id: t.id, on: t.on }
    }
}

pub fn ons(e: &[Ev]) -> impl Iterator<Item = &Ev> {
    e.iter().filter(|e| e.on.is_some())
}

/// The engine's own scheduler, driven directly with blocks of any size. The
/// complete engine always steps it in fixed small blocks, which would hide
/// any dependence on block size.
pub struct Rig {
    pub engine: Engine,
    song: PlaySong,
    pub now: u64,
    pub events: Vec<Ev>,
}

impl Rig {
    pub fn new(p: &Project, rate: u32) -> Self {
        let mut engine = Engine::new(p, rate).0;
        engine.seq.mode = if p.song.is_empty() { Mode::Scene } else { Mode::Song };
        let mut r = Self { engine, song: PlaySong::compile(p), now: 0, events: vec![] };
        r.engine.seq.play(&r.song, 0, 0);
        r
    }
    pub fn seek(&mut self, tick: u64) {
        self.release();
        self.engine.seq.seek(&self.song, tick);
    }
    pub fn release(&mut self) {
        let mut buf = Vec::with_capacity(4096);
        self.engine.seq.release_all(0, &mut buf);
        self.collect(&buf);
    }
    fn collect(&mut self, buf: &[Event]) {
        for e in buf {
            let on = match e.kind {
                EventKind::On(h) => Some((h.pitch, h.vel)),
                EventKind::Off => None,
                EventKind::Click(_) | EventKind::Pulse(_) => continue,
            };
            self.events.push(Ev { sample: self.now + e.offset as u64, track: e.track, id: e.id, on });
        }
    }
    pub fn run(&mut self, frames: u64, block: u32) {
        let end = self.now + frames;
        let mut buf = Vec::with_capacity(4096);
        while self.now < end {
            let n = (end - self.now).min(block as u64) as u32;
            buf.clear();
            self.engine.seq.advance(&self.song, n, &mut buf);
            self.collect(&buf);
            self.now += n as u64;
        }
    }
}

/// Play a project from the top through the complete engine in fixed blocks.
pub fn play(p: &Project, rate: u32, frames: usize, block: usize) -> Vec<[f32; 2]> {
    let mut e = Engine::new(p, rate).0;
    e.seq.mode = if p.song.is_empty() { Mode::Scene } else { Mode::Song };
    e.handle(Command::Play { tick: 0, count_in: 0 });
    let mut out = vec![0.0; frames * 2];
    out.chunks_mut(block * 2).for_each(|b| e.process(b));
    out.as_chunks::<2>().0.to_vec()
}

pub fn pcm_hash(frames: &[[f32; 2]]) -> String {
    let bytes: Vec<u8> = frames.iter().flatten().flat_map(|x| x.to_le_bytes()).collect();
    sha256_hex(&bytes)
}

/// Every event of one pass at the given block size, with a fingerprint of the
/// audio that the complete engine makes of it.
pub fn report(p: &Project, identity: Value, rate: u32, block: u32) -> Value {
    let frames = music_frames(p, &RenderOptions { rate, ..Default::default() });
    let mut r = Rig::new(p, rate);
    r.run(frames, block);
    r.release();
    let events: Vec<Value> = r
        .events
        .iter()
        .map(|e| {
            json!({
                "sample": e.sample, "track": e.track, "id": e.id, "type": if e.on.is_some() { "on" } else { "off" },
                "pitch": e.on.map(|o| o.0), "velocity": e.on.map(|o| o.1),
            })
        })
        .collect();
    json!({
        "fixture": identity,
        "sample_rate": rate,
        "block_size": block,
        "frames": frames,
        "dropped_events": r.engine.seq.dropped,
        "audio_sha256": pcm_hash(&play(p, rate, frames as usize, block as usize)),
        "events": events,
    })
}
