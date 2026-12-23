use crate::*;
use pf_dsp::{LOOKAHEAD, QUANTUM};
use pf_model::*;

#[derive(Clone, Copy, Debug)]
pub struct RenderOptions {
    pub rate: u32,
    /// Extra time after the last bar for releases and effect tails.
    pub tail_seconds: f32,
    /// Bars to render when the project has no song arrangement.
    pub scene_bars: u32,
}

impl Default for RenderOptions {
    fn default() -> Self {
        Self { rate: 48_000, tail_seconds: 2.0, scene_bars: 8 }
    }
}

/// A scheduled event at its absolute sample position.
#[derive(Clone, Copy, Debug)]
pub struct Traced {
    pub sample: u64,
    pub track: u16,
    pub id: u32,
    pub on: Option<(u8, u8)>,
}

pub struct Rendered {
    pub rate: u32,
    pub frames: Vec<[f32; 2]>,
    pub trace: Vec<Traced>,
    /// Length of the music itself, without the tail.
    pub music_frames: u64,
    pub dropped: u64,
    pub faults: u64,
}

/// Frames the music occupies, before any tail.
pub fn music_frames(p: &Project, o: &RenderOptions) -> u64 {
    let song = PlaySong::compile(p);
    if song.sections.is_empty() {
        let ticks = o.scene_bars as u64 * p.sig.bar_ticks() as u64;
        q32_round(p.tempo.ticks_to_q32(ticks, o.rate))
    } else {
        song.song_sample(song.song_len(), o.rate)
    }
}

/// Record the releases caused by stopping a scene.
fn close_notes(trace: &mut Vec<Traced>, sample: u64) {
    let off: std::collections::HashSet<u32> = trace.iter().filter(|t| t.on.is_none()).map(|t| t.id).collect();
    let open: Vec<Traced> = trace.iter().filter(|t| t.on.is_some() && !off.contains(&t.id)).copied().collect();
    trace.extend(open.into_iter().map(|t| Traced { sample, on: None, ..t }));
}

/// Render the song, or the first scene when there is no song, exactly as live
/// playback would sound. `progress` gets a 0..1 value and may cancel by
/// returning false.
pub fn render(p: &Project, o: &RenderOptions, mut progress: impl FnMut(f32) -> bool) -> Option<Rendered> {
    let (mut e, _remote) = Engine::new(p, o.rate);
    e.seq.mode = if p.song.is_empty() { Mode::Scene } else { Mode::Song };
    let music = music_frames(p, o);
    let total = music + (o.tail_seconds.max(0.0) as f64 * o.rate as f64) as u64;
    // Limiters look ahead; dropping that latency keeps bar one at sample zero.
    let latency = p.master.effects.iter().filter(|f| f.kind == EffectKind::Limiter && !f.bypass).count() * LOOKAHEAD;
    let mut frames = Vec::with_capacity(total as usize + QUANTUM);
    let mut trace = vec![];
    e.handle(Command::Play { tick: 0, count_in: 0 });
    let mut buf = [0.0f32; QUANTUM * 2];
    let mut at = 0u64;
    let mut stopped = false;
    while at < total + latency as u64 {
        if !stopped && at >= music && e.seq.mode == Mode::Scene {
            // A looping scene has no end of its own; a song stops by itself.
            close_notes(&mut trace, music);
            e.handle(Command::Pause);
            stopped = true;
        }
        e.process(&mut buf);
        for ev in e.events() {
            let sample = at + ev.offset as u64;
            if sample >= music && matches!(ev.kind, EventKind::On(_)) {
                continue;
            }
            match ev.kind {
                EventKind::On(h) => {
                    trace.push(Traced { sample, track: ev.track, id: ev.id, on: Some((h.pitch, h.vel)) })
                }
                EventKind::Off => trace.push(Traced { sample, track: ev.track, id: ev.id, on: None }),
                EventKind::Click(_) => {}
            }
        }
        frames.extend(buf.as_chunks::<2>().0.iter().map(|f| [f[0], f[1]]));
        at += QUANTUM as u64;
        if at.is_multiple_of(QUANTUM as u64 * 512) && !progress(at as f32 / total.max(1) as f32) {
            return None;
        }
    }
    frames.drain(..latency.min(frames.len()));
    frames.truncate(total as usize);
    let t = &e.telemetry;
    let load = |a: &std::sync::atomic::AtomicU64| a.load(std::sync::atomic::Ordering::Relaxed);
    Some(Rendered {
        rate: o.rate,
        frames,
        trace,
        music_frames: music,
        dropped: load(&t.dropped),
        faults: load(&t.faults),
    })
}
