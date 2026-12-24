//! Standard MIDI files: notes, velocity, tempo, time signature and key.
//!
//! Export lets the real sequencer play the material on a clock of one sample
//! per tick, so swing, micro-timing, repeats, arpeggios and chance come out as
//! they are heard. Import keeps every note at its exact tick. Whatever a MIDI
//! file cannot hold, or Pulsefern cannot use, is listed for the user.
use crate::{ProjectError, disk};
use midly::num::{u4, u7, u15, u24, u28};
use midly::{Format, Header, MetaMessage, MidiMessage, Smf, Timing, TrackEvent, TrackEventKind};
use pf_model::*;
use pf_sequencer::{Event, EventKind, MAX_EVENTS, Mode, PlaySection, PlaySong, Sequencer};
use std::collections::{BTreeMap, HashMap, VecDeque};
use std::path::Path;

/// Largest MIDI file that is opened; real ones rarely reach 1 MB.
const MAX_MIDI_BYTES: u64 = 8 << 20;
/// Channel 10, which General MIDI reserves for drums.
const DRUMS: u8 = 9;

/// What to write into a MIDI file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MidiScope {
    Song,
    /// One pass of a scene.
    Scene(SceneId),
    /// One pass of the pattern a track plays in a scene.
    Pattern(SceneId, TrackId),
}

pub struct MidiExport {
    pub bytes: Vec<u8>,
    pub notes: usize,
    /// What the file leaves out, in plain language.
    pub lost: Vec<String>,
}

/// "1 slide", "3 slides".
fn count(n: usize, what: &str) -> String {
    format!("{n} {what}{}", if n == 1 { "" } else { "s" })
}

// ----- Drum notes -----

/// General MIDI notes for a kind of drum, best first.
fn general(m: DrumModel) -> &'static [u8] {
    match m {
        DrumModel::Kick => &[36, 35],
        DrumModel::Snare => &[38, 40],
        DrumModel::Clap => &[39],
        DrumModel::ClosedHat => &[42, 44],
        DrumModel::OpenHat => &[46],
        DrumModel::Rim => &[37, 75, 76, 77],
        DrumModel::Tom => &[45, 47, 48, 50, 43, 41, 60, 61, 62, 63, 64, 65, 66],
        DrumModel::Cymbal => &[49, 51, 57, 59, 52, 53, 55],
        DrumModel::Cowbell => &[56, 67, 68, 80, 81],
        DrumModel::Shaker => &[70, 69, 82, 54],
        DrumModel::Zap => &[78, 79, 71, 72, 73, 74],
    }
}

/// The MIDI note of every lane of a kit; no two lanes share one.
pub fn drum_notes(i: &Instrument) -> Vec<u8> {
    let mut out: Vec<u8> = vec![];
    for l in &i.lanes {
        let free = general(l.model).iter().copied().chain(83..=127).chain(0..35).find(|n| !out.contains(n));
        out.push(free.unwrap_or(0));
    }
    out
}

/// The lane a MIDI drum note belongs on: the exact one, or one of its kind.
fn drum_lane(i: &Instrument, notes: &[u8], key: u8) -> Option<u8> {
    if let Some(l) = notes.iter().position(|n| *n == key) {
        return Some(l as u8);
    }
    let model = DrumModel::ALL.into_iter().find(|m| general(*m).contains(&key))?;
    let mut same = (0..i.lanes.len()).filter(|l| i.lanes[*l].model == model);
    // Of several toms, low notes take the first and high ones the last.
    if key <= 45 { same.next() } else { same.next_back() }.map(|l| l as u8)
}

// ----- Keys -----

/// Sharps, or flats if negative, of the major key on each root.
const SHARPS: [i8; 12] = [0, -5, 2, -3, 4, -1, 6, 1, -4, 3, -2, 5];

fn key_signature(k: Key) -> Option<(i8, bool)> {
    match k.scale {
        Scale::Major => Some((SHARPS[k.root as usize % 12], false)),
        Scale::Minor => Some((SHARPS[(k.root as usize + 3) % 12], true)),
        _ => None,
    }
}
fn key_from(sharps: i8, minor: bool) -> Option<Key> {
    let major = (sharps.clamp(-7, 7) as i32 * 7).rem_euclid(12) as u8;
    (-7..=7).contains(&sharps).then(|| {
        if minor {
            Key { root: (major + 9) % 12, scale: Scale::Minor }
        } else {
            Key { root: major, scale: Scale::Major }
        }
    })
}

// ----- Export -----

/// A note as played: start and end tick, key, velocity.
type Played = (u64, u64, u8, u8);

/// Every note of `song`, played once from the start, by track.
fn play(mut song: PlaySong, tracks: usize) -> (Vec<Vec<Played>>, u64) {
    // At 60 BPM and 960 samples a second, one sample is one tick.
    song.tempo = Tempo(60_000);
    song.tempos.clear();
    let mut seq = Sequencer::new(PPQ);
    seq.mode = Mode::Song;
    seq.play(&song, 0, 0);
    let mut out = vec![vec![]; tracks];
    let mut open: HashMap<u32, (usize, Played)> = HashMap::new();
    let mut events: Vec<Event> = Vec::with_capacity(MAX_EVENTS);
    let mut at = 0;
    while at < song.song_len() + 64 {
        events.clear();
        seq.advance(&song, 32, &mut events);
        for e in &events {
            let now = at + e.offset as u64;
            match e.kind {
                EventKind::On(h) => {
                    open.insert(e.id, (e.track as usize, (now, now, h.pitch, h.vel)));
                }
                EventKind::Off => {
                    if let Some((t, mut n)) = open.remove(&e.id) {
                        n.1 = now.max(n.0 + 1);
                        out[t].push(n);
                    }
                }
                EventKind::Click(_) => {}
            }
        }
        at += 32;
    }
    out.iter_mut().for_each(|t| t.sort_by_key(|n| (n.0, n.2)));
    (out, seq.dropped)
}

/// A MIDI key can sound only once per channel, so a note ends where the next
/// on the same key begins. Returns how many were cut or were exact doubles.
fn separate(notes: &mut Vec<Played>) -> usize {
    let mut cut = 0;
    let mut last: HashMap<u8, usize> = HashMap::new();
    let mut drop = vec![];
    for i in 0..notes.len() {
        let (start, _, key, _) = notes[i];
        if let Some(j) = last.insert(key, i)
            && notes[j].1 > start
        {
            cut += 1;
            if notes[j].0 == start {
                drop.push(j);
            } else {
                notes[j].1 = start;
            }
        }
    }
    drop.iter().rev().for_each(|j| {
        notes.remove(*j);
    });
    cut
}

/// Puts events with absolute ticks into a track.
fn track<'a>(mut events: Vec<(u64, u8, TrackEventKind<'a>)>, end: u64) -> Vec<TrackEvent<'a>> {
    // At the same tick releases come first, so a repeated key starts anew.
    events.sort_by_key(|e| (e.0, e.1));
    events.push((end.max(events.last().map_or(0, |e| e.0)), 9, TrackEventKind::Meta(MetaMessage::EndOfTrack)));
    let mut at = 0;
    events
        .into_iter()
        .map(|(t, _, kind)| {
            let delta = u28::new((t - at).min(0x0fff_ffff) as u32);
            at = t;
            TrackEvent { delta, kind }
        })
        .collect()
}

/// Convert music to a MIDI file, with one track per audible track. `swing`
/// writes the project's swing into the notes; without it they stay on the grid
/// for a program that has its own swing.
pub fn export_midi(p: &Project, scope: MidiScope, swing: bool) -> Result<MidiExport, ProjectError> {
    let missing = || ProjectError::Invalid("there is nothing there to export".into());
    let mut p = p.clone();
    let mut song = PlaySong::compile(&p);
    let bar = p.sig.bar_ticks() as u64;
    let mut only = None;
    if let MidiScope::Scene(s) | MidiScope::Pattern(s, _) = scope {
        let scene = p.scenes.iter().position(|x| x.id == s).ok_or_else(missing)?;
        let mut end = p.scene_bars(s) as u64 * bar;
        if let MidiScope::Pattern(_, t) = scope {
            only = Some(t);
            let pat = p.scenes[scene].slots.get(&t).and_then(|x| p.track(t)?.pattern(*x)).ok_or_else(missing)?;
            end = pat.len_ticks() as u64;
        }
        song.sections = vec![PlaySection { scene: scene as u16, start: 0, end }];
        p.tempo_marks.clear();
    }
    if song.sections.is_empty() {
        return Err(missing());
    }
    if !swing {
        song.swing = Swing::default();
    }
    let end = song.song_len();
    let solo = p.tracks.iter().any(|t| t.solo);
    let heard = |t: &Track| only.map_or(!t.mute && (!solo || t.solo), |o| o == t.id);
    let used: Vec<Vec<PatternId>> = p
        .tracks
        .iter()
        .map(|t| {
            let scenes = song.sections.iter().map(|s| s.scene as usize).collect::<std::collections::BTreeSet<_>>();
            let mut v: Vec<_> = scenes.iter().filter_map(|s| p.scenes[*s].slots.get(&t.id).copied()).collect();
            v.sort();
            v.dedup();
            v
        })
        .collect();
    let (mut played, dropped) = play(song.clone(), p.tracks.len());

    let mut head = vec![(0, 0, TrackEventKind::Meta(MetaMessage::TrackName(p.name.as_bytes())))];
    let den = p.sig.den.trailing_zeros() as u8;
    let click = (p.sig.beat_ticks() * 24 / PPQ) as u8;
    head.push((0, 1, TrackEventKind::Meta(MetaMessage::TimeSignature(p.sig.num, den, click, 8))));
    if let Some((s, minor)) = key_signature(p.key) {
        head.push((0, 1, TrackEventKind::Meta(MetaMessage::KeySignature(s, minor))));
    }
    let tempo = |t: Tempo| {
        let us = (60_000_000_000 + t.0 as u64 / 2) / t.0 as u64;
        TrackEventKind::Meta(MetaMessage::Tempo(u24::new(us as u32)))
    };
    if p.tempo_marks.first().is_none_or(|m| m.bar > 0) {
        head.push((0, 1, tempo(p.tempo)));
    }
    for m in p.tempo_marks.iter().filter(|m| (m.bar as u64 * bar) < end) {
        head.push((m.bar as u64 * bar, 1, tempo(m.tempo)));
    }
    if scope == MidiScope::Song {
        for s in &song.sections {
            let name = p.scenes[s.scene as usize].name.as_bytes();
            head.push((s.start, 2, TrackEventKind::Meta(MetaMessage::Marker(name))));
        }
    }
    let header = Header { format: Format::Parallel, timing: Timing::Metrical(u15::new(PPQ as u16)) };
    let mut smf = Smf { header, tracks: vec![track(head, end)] };

    let (mut notes, mut cut, mut silent, mut melodic) = (0, 0, 0, 0);
    let (mut locks, mut lanes, mut slides, mut glides, mut accents, mut chance) = (0, 0, 0, 0, 0, 0);
    for (i, t) in p.tracks.iter().enumerate() {
        if !heard(t) {
            silent += usize::from(only.is_none());
            continue;
        }
        for pat in used[i].iter().filter_map(|id| t.pattern(*id)) {
            lanes += pat.automation.iter().filter(|a| !a.points.is_empty()).count();
            for n in pat.notes.iter().filter(|n| n.start < pat.len_ticks()) {
                locks += n.locks.len();
                slides += usize::from(n.slide != 0);
                glides += usize::from(n.glide);
                accents += usize::from(n.accent);
                chance += usize::from(n.prob < 100);
            }
        }
        let list = &mut played[i];
        let channel = if t.instrument.is_drum() {
            let keys = drum_notes(&t.instrument);
            list.iter_mut().for_each(|n| n.2 = keys.get(n.2 as usize).copied().unwrap_or(0));
            DRUMS
        } else {
            // Skipping channel 10; past 15 parts, channels are shared.
            let c = (melodic % 15) as u8;
            melodic += 1;
            c + u8::from(c >= DRUMS)
        };
        list.sort_by_key(|n| (n.0, n.2));
        cut += separate(list);
        notes += list.len();
        let mut ev = vec![(0, 0, TrackEventKind::Meta(MetaMessage::TrackName(t.name.as_bytes())))];
        let channel = u4::new(channel);
        for &(start, end, key, vel) in list.iter() {
            let key = u7::new(key.min(127));
            let on = MidiMessage::NoteOn { key, vel: u7::new(vel.clamp(1, 127)) };
            ev.push((start, 4, TrackEventKind::Midi { channel, message: on }));
            let off = MidiMessage::NoteOff { key, vel: u7::new(64) };
            ev.push((end, 3, TrackEventKind::Midi { channel, message: off }));
        }
        smf.tracks.push(track(ev, end));
    }

    let mut lost = vec!["Sounds, effects, mixer settings and performance controls".to_string()];
    let mut add = |n: usize, text: String| {
        if n > 0 {
            lost.push(text);
        }
    };
    add(locks, count(locks, "step lock"));
    add(lanes, count(lanes, "automation lane"));
    add(slides, count(slides, "pitch slide"));
    add(glides, count(glides, "glide"));
    add(accents, format!("{} (velocity is kept)", count(accents, "accent")));
    add(chance, format!("{}: played or left out as in the first pass", count(chance, "chance setting")));
    add(cut, format!("{} shortened or merged because the same key sounded twice", count(cut, "note")));
    add(silent, format!("{} that cannot be heard now", count(silent, "track")));
    add(dropped as usize, format!("{} too dense to play", count(dropped as usize, "note")));
    let mut bytes = vec![];
    smf.write_std(&mut bytes).map_err(|e| ProjectError::Midi(e.to_string()))?;
    Ok(MidiExport { bytes, notes, lost })
}

/// Export to a file, replacing it only when complete.
pub fn save_midi(p: &Project, scope: MidiScope, swing: bool, path: &Path) -> Result<MidiExport, ProjectError> {
    use std::io::Write;
    let m = export_midi(p, scope, swing)?;
    disk::write_atomic(path, |w| w.write_all(&m.bytes).map_err(ProjectError::io("write", path)))?;
    Ok(m)
}

// ----- Import -----

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MidiNote {
    /// In Pulsefern's ticks from the start of the file.
    pub start: u64,
    pub len: u64,
    pub key: u8,
    pub vel: u8,
}

/// The notes of one channel of one track.
#[derive(Clone, Debug)]
pub struct MidiTrack {
    pub name: String,
    pub drums: bool,
    pub notes: Vec<MidiNote>,
}

impl MidiTrack {
    /// A guess at what should play it.
    pub fn kind(&self) -> InstrumentKind {
        if self.drums {
            return InstrumentKind::Drum;
        }
        let low = self.notes.iter().map(|n| n.key as usize).sum::<usize>() < self.notes.len() * 48;
        let chords = self.notes.windows(2).any(|w| w[0].start == w[1].start);
        if low && !chords { InstrumentKind::Bass } else { InstrumentKind::Poly }
    }
}

/// A MIDI file as read, before anything is added to a project.
#[derive(Clone, Debug)]
pub struct MidiFile {
    pub name: String,
    pub tempo: Option<Tempo>,
    /// Later tempo changes at their ticks.
    pub tempos: Vec<(u64, Tempo)>,
    pub sig: Option<TimeSig>,
    pub key: Option<Key>,
    /// Section names at their ticks.
    pub markers: Vec<(u64, String)>,
    pub tracks: Vec<MidiTrack>,
    /// What was not taken over, in plain language.
    pub lost: Vec<String>,
}

fn text(b: &[u8]) -> String {
    String::from_utf8_lossy(b).chars().filter(|c| !c.is_control()).take(60).collect::<String>().trim().to_string()
}

pub fn open_midi(path: &Path) -> Result<MidiFile, ProjectError> {
    let (f, _) = disk::open(path)?;
    let bytes = disk::read_limited(f, MAX_MIDI_BYTES, "the MIDI file")?;
    let mut m = read_midi(&bytes)?;
    if m.name.is_empty() {
        m.name = path.file_stem().map(|s| text(s.to_string_lossy().as_bytes())).unwrap_or_default();
    }
    Ok(m)
}

/// Read a MIDI file. It is not trusted: nothing in it can cause more work or
/// memory than its size justifies.
pub fn read_midi(bytes: &[u8]) -> Result<MidiFile, ProjectError> {
    let bad = |e: String| ProjectError::Midi(e);
    let smf = Smf::parse(bytes).map_err(|e| bad(e.to_string()))?;
    let Timing::Metrical(ppq) = smf.header.timing else {
        return Err(bad("it is timed in film frames, not in beats".into()));
    };
    let ppq = ppq.as_int() as u64;
    if ppq == 0 {
        return Err(bad("it has no time division".into()));
    }
    if smf.header.format == Format::Sequential {
        return Err(bad("it holds several independent songs; save them as separate files".into()));
    }
    let ticks = |t: u64| ((t as u128 * PPQ as u128 + ppq as u128 / 2) / ppq as u128) as u64;
    let mut out = MidiFile {
        name: String::new(),
        tempo: None,
        tempos: vec![],
        sig: None,
        key: None,
        markers: vec![],
        tracks: vec![],
        lost: vec![],
    };
    let (mut controls, mut bends, mut programs, mut sigs, mut limited) = (0, 0, 0, 0, 0);
    let mut tempos: BTreeMap<u64, Tempo> = BTreeMap::new();
    for (i, events) in smf.tracks.iter().enumerate() {
        let mut at = 0u64;
        let mut name = String::new();
        let mut parts: BTreeMap<u8, Vec<MidiNote>> = BTreeMap::new();
        let mut open: HashMap<(u8, u8), VecDeque<usize>> = HashMap::new();
        for e in events {
            at += e.delta.as_int() as u64;
            let now = ticks(at);
            match e.kind {
                TrackEventKind::Meta(MetaMessage::TrackName(n)) if name.is_empty() => name = text(n),
                TrackEventKind::Meta(MetaMessage::Marker(m)) => out.markers.push((now, text(m))),
                TrackEventKind::Meta(MetaMessage::Tempo(us)) => {
                    let bpm = 60_000_000.0 / us.as_int().max(1) as f64;
                    limited += usize::from(!(MIN_BPM..=MAX_BPM).contains(&bpm));
                    // Files store whole microseconds; prefer the round tempo
                    // that is stored the same way.
                    let round = (bpm * 100.0).round() / 100.0;
                    let same = (60_000_000.0 / round).round() == us.as_int() as f64;
                    tempos.insert(now, Tempo::from_bpm(if same { round } else { bpm }));
                }
                TrackEventKind::Meta(MetaMessage::TimeSignature(num, den, ..)) => {
                    let s = TimeSig { num, den: 1u8.checked_shl(den as u32).unwrap_or(0) };
                    if out.sig.is_none() && s.is_valid() {
                        out.sig = Some(s);
                    } else if out.sig != Some(s) {
                        sigs += 1;
                    }
                }
                TrackEventKind::Meta(MetaMessage::KeySignature(s, minor)) if out.key.is_none() => {
                    out.key = key_from(s, minor);
                }
                TrackEventKind::Midi { channel, message } => {
                    let c = channel.as_int();
                    match message {
                        MidiMessage::NoteOn { key, vel } if vel.as_int() > 0 => {
                            let list = parts.entry(c).or_default();
                            open.entry((c, key.as_int())).or_default().push_back(list.len());
                            list.push(MidiNote { start: now, len: 0, key: key.as_int(), vel: vel.as_int() });
                        }
                        MidiMessage::NoteOn { key, .. } | MidiMessage::NoteOff { key, .. } => {
                            let first = open.get_mut(&(c, key.as_int())).and_then(VecDeque::pop_front);
                            if let Some(n) = first.and_then(|k| parts.get_mut(&c)?.get_mut(k)) {
                                n.len = (now - n.start).max(1);
                            }
                        }
                        MidiMessage::ProgramChange { .. } => programs += 1,
                        MidiMessage::PitchBend { .. } => bends += 1,
                        _ => controls += 1,
                    }
                }
                _ => {}
            }
        }
        // Notes that never end last until the track does.
        let end = ticks(at);
        let many = parts.len() > 1;
        for (c, mut notes) in parts {
            for n in notes.iter_mut().filter(|n| n.len == 0) {
                n.len = end.saturating_sub(n.start).max(1);
            }
            notes.sort_by_key(|n| (n.start, n.key));
            let mut name = if name.is_empty() { format!("Track {}", i + 1) } else { name.clone() };
            if many {
                name += &format!(" ch {}", c + 1);
            }
            out.tracks.push(MidiTrack { name, drums: c == DRUMS, notes });
        }
        if i == 0 {
            out.name = name;
        }
    }
    if out.tracks.is_empty() {
        return Err(bad("it contains no notes".into()));
    }
    let mut tempos = tempos.into_iter();
    match tempos.next() {
        Some((0, t)) => out.tempo = Some(t),
        // Before the first change, MIDI files play at 120.
        Some(first) => {
            out.tempo = Some(Tempo::default());
            out.tempos.push(first);
        }
        None => {}
    }
    out.tempos.extend(tempos);
    let mut add = |n: usize, text: String| {
        if n > 0 {
            out.lost.push(text);
        }
    };
    add(programs, count(programs, "instrument choice"));
    add(controls, count(controls, "controller movement"));
    add(bends, count(bends, "pitch bend"));
    add(sigs, count(sigs, "later or unusual time signature"));
    add(limited, format!("{} outside 40-300 BPM, moved to the nearest", count(limited, "tempo")));
    Ok(out)
}

/// Cut notes into a pattern of `len` ticks beginning at `from`. Returns how
/// many held notes were cut off at its end and how many did not fit.
fn part(notes: &[MidiNote], from: u64, len: u64, lane: impl Fn(u8) -> Option<u8>) -> (Vec<Note>, usize, usize) {
    let a = notes.partition_point(|n| n.start < from);
    let b = notes.partition_point(|n| n.start < from + len);
    let (mut out, mut held, mut left) = (vec![], 0, 0);
    for n in &notes[a..b] {
        let Some(pitch) = lane(n.key).filter(|_| out.len() < MAX_NOTES) else {
            left += 1;
            continue;
        };
        let start = n.start - from;
        held += usize::from(start + n.len > len);
        let mut x = Note::new(start as u32, n.len.min(len - start) as u32, pitch);
        x.vel = n.vel.clamp(1, 127);
        out.push(x);
    }
    (out, held, left)
}

fn place(i: &Instrument) -> impl Fn(u8) -> Option<u8> + '_ {
    let keys = drum_notes(i);
    move |k| if i.is_drum() { drum_lane(i, &keys, k) } else { Some(k) }
}

impl MidiFile {
    /// Length up to the end of the last note.
    pub fn len_ticks(&self) -> u64 {
        self.tracks.iter().flat_map(|t| &t.notes).map(|n| n.start + n.len).max().unwrap_or(0)
    }

    /// Lay the file out as a project: patterns of a few bars, a scene for every
    /// different combination of them, and a song that plays them in order.
    /// `sound` supplies the instrument of each track. Returns the project and
    /// what was lost on the way.
    pub fn to_project(
        &self,
        mut sound: impl FnMut(&mut Project, InstrumentKind) -> Instrument,
    ) -> (Project, Vec<String>) {
        let mut p = Project::empty();
        p.name = if self.name.is_empty() { "MIDI import".into() } else { self.name.clone() };
        p.tempo = self.tempo.unwrap_or_default();
        p.sig = self.sig.unwrap_or_default();
        p.key = self.key.unwrap_or_default();
        let bar = p.sig.bar_ticks() as u64;
        let all = self.len_ticks().div_ceil(bar).max(1);
        // Longer parts when the song would otherwise need too many scenes.
        let longest = (MAX_STEPS as u64 * STEP as u64 / bar).max(1);
        let mut size = longest.min(4);
        while size < longest && all.div_ceil(size) > MAX_SCENES as u64 {
            size = (size * 2).min(longest);
        }
        let bars = all.min(size * MAX_SCENES as u64);
        let (mut held, mut left) = (0, 0);
        let mut scenes: Vec<BTreeMap<TrackId, PatternId>> = vec![BTreeMap::new(); bars.div_ceil(size) as usize];
        for t in self.tracks.iter().take(MAX_TRACKS) {
            let i = sound(&mut p, t.kind());
            let Some(id) = p.add_track(&t.name, i) else { break };
            let mut patterns: Vec<Pattern> = vec![];
            for (k, slots) in scenes.iter_mut().enumerate() {
                let from = k as u64 * size;
                let n = size.min(bars - from);
                let at = p.tracks.len() - 1;
                let (notes, h, l) = part(&t.notes, from * bar, n * bar, place(&p.tracks[at].instrument));
                held += h;
                left += l;
                if notes.is_empty() {
                    continue;
                }
                let steps = (n * bar / STEP as u64) as u32;
                let same = |x: &&Pattern| x.steps == steps && x.notes == notes;
                let pat = match patterns.iter().find(same) {
                    Some(x) => x.id,
                    None => {
                        let mut x = Pattern::new(PatternId(p.fresh()), format!("{}", patterns.len() + 1), steps);
                        x.notes = notes;
                        patterns.push(x);
                        patterns[patterns.len() - 1].id
                    }
                };
                slots.insert(id, pat);
            }
            // Only now, since equal patterns were found by their missing ids.
            for x in &mut patterns {
                for n in &mut x.notes {
                    n.id = NoteId(p.fresh());
                }
                x.sort();
            }
            if !patterns.is_empty() {
                p.tracks.last_mut().expect("just added").patterns = patterns;
            }
        }
        p.scenes.clear();
        for (k, slots) in scenes.into_iter().enumerate() {
            let n = size.min(bars - k as u64 * size) as u32;
            let scene = match p.scenes.iter().find(|s| s.slots == slots) {
                Some(s) => s.id,
                None => {
                    let id = SceneId(p.fresh());
                    let marker = self.markers.iter().find(|m| m.0 == k as u64 * size * bar && !m.1.is_empty());
                    let name = marker.map_or_else(|| format!("Part {}", p.scenes.len() + 1), |m| m.1.clone());
                    p.scenes.push(Scene { id, name, slots });
                    id
                }
            };
            match p.song.last_mut() {
                Some(s) if s.scene == scene && s.bars == n && s.repeats < 64 => s.repeats += 1,
                _ => {
                    let id = SectionId(p.fresh());
                    p.song.push(Section { id, scene, kind: SectionKind::Main, bars: n, repeats: 1 });
                }
            }
        }
        let mut moved = 0;
        for &(at, tempo) in &self.tempos {
            let b = (at + bar / 2) / bar;
            moved += usize::from(b * bar != at);
            if b == 0 {
                p.tempo = tempo;
            } else if b < bars {
                let room = p.tempo_marks.len() < MAX_SECTIONS;
                match p.tempo_marks.last_mut() {
                    Some(m) if m.bar as u64 == b => m.tempo = tempo,
                    _ if room => p.tempo_marks.push(TempoMark { bar: b as u32, tempo }),
                    _ => {}
                }
            }
        }
        let mut lost = self.lost.clone();
        let mut add = |n: usize, text: String| {
            if n > 0 {
                lost.push(text);
            }
        };
        let extra = self.tracks.len().saturating_sub(MAX_TRACKS);
        add(extra, format!("{} beyond the limit of {MAX_TRACKS}", count(extra, "track")));
        add(
            (all - bars) as usize,
            format!("{} at the end, beyond the longest song", count((all - bars) as usize, "bar")),
        );
        add(left, format!("{} without a matching drum, or too many in one pattern", count(left, "note")));
        add(held, format!("{} cut where a pattern ends", count(held, "held note")));
        add(moved, format!("{} moved to the nearest bar", count(moved, "tempo change")));
        (p, lost)
    }

    /// The beginning of one track as a pattern for an existing instrument, as
    /// long as a pattern can be. The ids in it are not assigned yet.
    pub fn to_pattern(&self, track: usize, i: &Instrument, sig: TimeSig) -> Option<(Pattern, Vec<String>)> {
        let t = self.tracks.get(track)?;
        let bar = sig.bar_ticks() as u64;
        let all = t.notes.iter().map(|n| n.start + n.len).max()?.div_ceil(bar).max(1);
        let bars = all.min((MAX_STEPS as u64 * STEP as u64 / bar).max(1));
        let (notes, held, left) = part(&t.notes, 0, bars * bar, place(i));
        let mut pat = Pattern::new(PatternId(0), "MIDI", (bars * bar / STEP as u64) as u32);
        pat.notes = notes;
        pat.sort();
        let mut lost = self.lost.clone();
        if all > bars {
            lost.push(format!("Everything after bar {bars}, the longest a pattern can be"));
        }
        if left > 0 {
            lost.push(format!("{} without a matching drum, or too many in one pattern", count(left, "note")));
        }
        if held > 0 {
            lost.push(format!("{} cut where the pattern ends", count(held, "held note")));
        }
        Some((pat, lost))
    }
}
