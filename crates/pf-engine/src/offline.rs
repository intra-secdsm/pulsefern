use crate::*;
use pf_dsp::{Block, LIMITER_LATENCY, QUANTUM};
use pf_model::*;
use std::borrow::Cow;

#[derive(Clone, Copy, Debug)]
pub struct RenderOptions {
    pub rate: u32,
    /// Extra time after the last bar for releases and effect tails.
    pub tail_seconds: f32,
    /// Bars to render when the project has no song arrangement.
    pub scene_bars: u32,
    /// Part of the song as first bar, counted from zero, and number of bars.
    /// Playing starts there in silence: nothing rings over from before.
    pub part: Option<(u32, u32)>,
}

impl Default for RenderOptions {
    fn default() -> Self {
        Self { rate: 48_000, tail_seconds: 2.0, scene_bars: 8, part: None }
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

/// What a render produced besides sound.
#[derive(Clone, Debug)]
pub struct Summary {
    pub trace: Vec<Traced>,
    /// Length of the music itself, without the tail.
    pub music_frames: u64,
    pub total_frames: u64,
    pub dropped: u64,
    pub faults: u64,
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

/// One piece of a stem render. Everything handed out covers the same moments.
pub struct StemPart<'a> {
    /// Tracks in project order, after inserts, EQ, fader and pan.
    pub tracks: &'a [Vec<[f32; 2]>],
    /// Returns, after their effects and faders.
    pub returns: &'a [Vec<[f32; 2]>],
    /// The finished mix, after the master channel.
    pub mix: &'a [[f32; 2]],
}

/// What to play, and for how long.
struct Plan<'a> {
    project: Cow<'a, Project>,
    mode: Mode,
    start: u64,
    /// Frames of music, and frames including the tail.
    music: u64,
    total: u64,
}

/// End the song at a bar, splitting the section that is playing there.
fn cut_song(p: &mut Project, end: u32) {
    let mut out = vec![];
    let mut left = end;
    for s in std::mem::take(&mut p.song) {
        let whole = (left / s.bars).min(s.repeats);
        if whole > 0 {
            out.push(Section { repeats: whole, ..s.clone() });
            left -= whole * s.bars;
        }
        if whole < s.repeats {
            if left > 0 {
                let id = SectionId(p.fresh());
                out.push(Section { id, bars: left, repeats: 1, ..s });
            }
            break;
        }
    }
    p.song = out;
}

fn plan<'a>(p: &'a Project, o: &RenderOptions) -> Plan<'a> {
    let bar = p.sig.bar_ticks() as u64;
    let mut project = Cow::Borrowed(p);
    let (mut mode, mut start) = (Mode::Song, 0);
    let music = if p.song.is_empty() {
        mode = Mode::Scene;
        q32_round(p.tempo.ticks_to_q32(o.scene_bars as u64 * bar, o.rate))
    } else {
        let all = p.song_bars();
        let (first, end) = o.part.map_or((0, all), |(a, n)| (a.min(all), a.saturating_add(n).min(all)));
        if end < all {
            cut_song(project.to_mut(), end);
        }
        start = first as u64 * bar;
        PlaySong::compile(p).span(start, end as u64 * bar, o.rate)
    };
    let total = music + (o.tail_seconds.max(0.0) as f64 * o.rate as f64) as u64;
    Plan { project, mode, start, music, total }
}

/// Frames the music occupies, before any tail.
pub fn music_frames(p: &Project, o: &RenderOptions) -> u64 {
    plan(p, o).music
}

/// Record the releases caused by stopping a scene.
fn close_notes(trace: &mut Vec<Traced>, sample: u64) {
    let off: std::collections::HashSet<u32> = trace.iter().filter(|t| t.on.is_none()).map(|t| t.id).collect();
    let open: Vec<Traced> = trace.iter().filter(|t| t.on.is_some() && !off.contains(&t.id)).copied().collect();
    trace.extend(open.into_iter().map(|t| Traced { sample, on: None, ..t }));
}

/// Run the engine over a plan. `each` receives every block of output and the
/// tapped signals behind it, and may cancel by returning false. The first
/// `latency` frames of the output precede bar one; the taps have no latency.
fn run(
    plan: &Plan,
    rate: u32,
    tap: bool,
    mut progress: impl FnMut(f32) -> bool,
    mut each: impl FnMut(&[[f32; 2]], Option<&Tap>) -> bool,
) -> Option<Summary> {
    let p = &*plan.project;
    let (mut e, _remote) = Engine::new(p, rate);
    e.seq.mode = plan.mode;
    if tap {
        e.tap = Some(Box::new(Tap {
            tracks: vec![[[0.0; QUANTUM]; 2]; p.tracks.len()],
            returns: [[[0.0; QUANTUM]; 2]; NUM_RETURNS],
        }));
    }
    let (music, end) = (plan.music, plan.total + latency(p) as u64);
    let mut trace = vec![];
    e.handle(Command::Play { tick: plan.start, count_in: 0 });
    let mut buf = [0.0f32; QUANTUM * 2];
    let mut at = 0u64;
    let mut stopped = false;
    while at < end {
        if !stopped && at >= music && plan.mode == Mode::Scene {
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
                EventKind::Click(_) | EventKind::Pulse(_) => {}
            }
        }
        if !each(buf.as_chunks::<2>().0, e.tap.as_deref()) {
            return None;
        }
        at += QUANTUM as u64;
        if at.is_multiple_of(QUANTUM as u64 * 512) && !progress(at as f32 / plan.total.max(1) as f32) {
            return None;
        }
    }
    let t = &e.telemetry;
    let load = |a: &std::sync::atomic::AtomicU64| a.load(std::sync::atomic::Ordering::Relaxed);
    Some(Summary {
        trace,
        music_frames: music,
        total_frames: plan.total,
        dropped: load(&t.dropped),
        faults: load(&t.faults),
    })
}

/// Limiters look ahead; dropping that latency keeps bar one at sample zero.
fn latency(p: &Project) -> usize {
    p.master.effects.iter().filter(|f| f.kind == EffectKind::Limiter && !f.bypass).count() * LIMITER_LATENCY
}

/// Render the song, or the first scene when there is no song, exactly as live
/// playback would sound. `progress` gets a 0..1 value and may cancel by
/// returning false.
pub fn render(p: &Project, o: &RenderOptions, progress: impl FnMut(f32) -> bool) -> Option<Rendered> {
    let plan = plan(p, o);
    let mut frames = Vec::with_capacity(plan.total as usize + QUANTUM);
    let s = run(&plan, o.rate, false, progress, |b, _| {
        frames.extend_from_slice(b);
        true
    })?;
    frames.drain(..latency(p).min(frames.len()));
    frames.truncate(plan.total as usize);
    Some(Rendered {
        rate: o.rate,
        frames,
        trace: s.trace,
        music_frames: s.music_frames,
        dropped: s.dropped,
        faults: s.faults,
    })
}

/// Blocks collected before a piece of the stems is handed out.
const PIECE: usize = 512;

/// Render every track and return separately, in one pass and in small pieces,
/// so that long songs need little memory. Added up, tracks and returns are what
/// enters the master channel. `each` may cancel by returning false.
pub fn render_stems(
    p: &Project,
    o: &RenderOptions,
    progress: impl FnMut(f32) -> bool,
    mut each: impl FnMut(&StemPart) -> bool,
) -> Option<Summary> {
    let plan = plan(p, o);
    let total = plan.total as usize;
    let mut skip = latency(p);
    let mut tracks = vec![vec![]; p.tracks.len()];
    let mut returns = vec![vec![]; NUM_RETURNS];
    let mut mix: Vec<[f32; 2]> = vec![];
    // Frames handed out so far. The mix lags behind the taps by the latency,
    // so each piece is as long as the mix allows.
    let mut done = 0;
    let mut hand_out = |tracks: &mut [Vec<[f32; 2]>], returns: &mut [Vec<[f32; 2]>], mix: &mut Vec<[f32; 2]>| {
        let n = mix.len().min(total - done);
        let cut = |v: &[Vec<[f32; 2]>]| v.iter().map(|t| t[..n].to_vec()).collect::<Vec<_>>();
        let go = each(&StemPart { tracks: &cut(tracks), returns: &cut(returns), mix: &mix[..n] });
        for v in tracks.iter_mut().chain(returns).chain([mix]) {
            v.drain(..n);
        }
        done += n;
        go
    };
    let s = run(&plan, o.rate, true, progress, |b, tap| {
        let Some(tap) = tap else { return false };
        let add = |v: &mut Vec<[f32; 2]>, [l, r]: &[Block; 2]| v.extend(l.iter().zip(r).map(|(l, r)| [*l, *r]));
        tracks.iter_mut().zip(&tap.tracks).for_each(|(v, t)| add(v, t));
        returns.iter_mut().zip(&tap.returns).for_each(|(v, t)| add(v, t));
        let late = skip.min(b.len());
        skip -= late;
        mix.extend_from_slice(&b[late..]);
        mix.len() < PIECE * QUANTUM || hand_out(&mut tracks, &mut returns, &mut mix)
    })?;
    hand_out(&mut tracks, &mut returns, &mut mix).then_some(s)
}

/// What to record into a sample.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Bounce {
    /// One track by itself, after its fader and without the returns.
    Track(TrackId),
    /// Everything that is heard, with the returns, before the master channel.
    Mix,
}

/// Record a scene from its start for `ticks`, plus a tail. A muted track is
/// recorded as if it were on. The master channel, the performance filter and
/// beat repeat are left out, because the sample will pass through them again.
pub fn bounce(p: &Project, scene: SceneId, what: Bounce, ticks: u64, rate: u32, tail: f32) -> Option<SampleData> {
    let mut p = p.clone();
    p.song.clear();
    let i = p.scenes.iter().position(|s| s.id == scene)?;
    p.scenes.swap(0, i);
    if let Bounce::Track(id) = what {
        for t in &mut p.tracks {
            t.solo = false;
            t.mute &= t.id != id;
        }
        p.track(id)?;
    }
    let music = q32_round(p.tempo.ticks_to_q32(ticks, rate));
    let total = music + (tail.max(0.0) as f64 * rate as f64) as u64;
    if total > MAX_SAMPLE_FRAMES as u64 {
        return None;
    }
    let plan = Plan { project: Cow::Borrowed(&p), mode: Mode::Scene, start: 0, music, total };
    let mut frames = vec![[0.0f32; 2]; total as usize];
    let mut at = 0;
    run(
        &plan,
        rate,
        true,
        |_| true,
        |_, tap| {
            let Some(tap) = tap else { return false };
            let one = |t: &[Block; 2], out: &mut [[f32; 2]]| {
                for (k, o) in out.iter_mut().enumerate().take(QUANTUM) {
                    o[0] += t[0][k];
                    o[1] += t[1][k];
                }
            };
            let out = frames.get_mut(at..).unwrap_or(&mut []);
            for (t, x) in p.tracks.iter().zip(&tap.tracks) {
                if what == Bounce::Mix || what == Bounce::Track(t.id) {
                    one(x, out);
                }
            }
            if what == Bounce::Mix {
                tap.returns.iter().for_each(|x| one(x, out));
            }
            at += QUANTUM;
            true
        },
    )?;
    Some(SampleData { rate, frames })
}
