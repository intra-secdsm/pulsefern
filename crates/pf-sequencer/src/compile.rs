use pf_model::*;

/// A single trigger, after ratchets and arpeggios have been expanded.
#[derive(Clone, Copy, Debug)]
pub struct Hit {
    pub start: u32,
    pub len: u32,
    pub pitch: u8,
    pub vel: u8,
    pub prob: u8,
    pub accent: bool,
    pub glide: bool,
    pub slide: i8,
    pub micro: i16,
    /// Shared by all hits of one ratchet so chance applies to the whole group.
    pub group: u64,
    pub n_locks: u8,
    pub locks: [Lock; MAX_LOCKS],
}

impl Hit {
    pub fn locks(&self) -> &[Lock] {
        &self.locks[..self.n_locks as usize]
    }
}

#[derive(Clone, Debug)]
pub struct PlayPattern {
    pub id: PatternId,
    pub len: u32,
    /// Sorted by `start`; every hit starts inside the loop.
    pub hits: Vec<Hit>,
    pub automation: Vec<AutoLane>,
}

/// Where a track's notes go outside the program.
#[derive(Clone, Copy, Debug)]
pub struct PlayMidi {
    pub port: u8,
    pub channel: u8,
    /// Notes that stand for the lanes of a drum kit.
    pub drums: Option<[u8; MAX_LANES]>,
}

impl PlayMidi {
    fn of(t: &Track) -> Option<Self> {
        let m = t.midi?;
        let drums = t.instrument.is_drum().then(|| {
            let mut out = [0; MAX_LANES];
            for (o, n) in out.iter_mut().zip(drum_notes(&t.instrument)) {
                *o = n;
            }
            out
        });
        Some(Self { port: m.port, channel: m.channel, drums })
    }
    pub fn note(&self, pitch: u8) -> u8 {
        self.drums.map_or(pitch, |d| d[pitch as usize % MAX_LANES])
    }
}

#[derive(Clone, Debug)]
pub struct PlayTrack {
    pub id: TrackId,
    pub midi: Option<PlayMidi>,
    pub patterns: Vec<PlayPattern>,
}

#[derive(Clone, Debug)]
pub struct PlayScene {
    pub id: SceneId,
    /// Length of the longest pattern in ticks, whole bars.
    pub len: u64,
    /// Pattern index per track.
    pub slots: Vec<Option<u16>>,
}

/// One pass of a scene in the song; repeats are expanded.
#[derive(Clone, Copy, Debug)]
pub struct PlaySection {
    pub scene: u16,
    pub start: u64,
    pub end: u64,
}

/// Everything the audio thread needs to know about the music.
#[derive(Clone, Debug)]
pub struct PlaySong {
    pub seed: u64,
    pub vary_chance: bool,
    pub sig: TimeSig,
    pub swing: Swing,
    pub tempo: Tempo,
    pub tracks: Vec<PlayTrack>,
    pub scenes: Vec<PlayScene>,
    pub sections: Vec<PlaySection>,
    /// Song-mode tempo changes in ascending tick order.
    pub tempos: Vec<(u64, Tempo)>,
}

impl PlaySong {
    pub fn compile(p: &Project) -> Self {
        let bar = p.sig.bar_ticks() as u64;
        let tracks: Vec<PlayTrack> = p
            .tracks
            .iter()
            .map(|t| PlayTrack {
                id: t.id,
                midi: PlayMidi::of(t),
                patterns: t.patterns.iter().map(|x| compile_pattern(x, &t.arp, p.seed)).collect(),
            })
            .collect();
        let scenes: Vec<PlayScene> = p
            .scenes
            .iter()
            .map(|s| PlayScene {
                id: s.id,
                len: p.scene_bars(s.id) as u64 * bar,
                slots: p
                    .tracks
                    .iter()
                    .map(|t| {
                        let id = s.slots.get(&t.id)?;
                        t.patterns.iter().position(|x| x.id == *id).map(|i| i as u16)
                    })
                    .collect(),
            })
            .collect();
        let mut sections = Vec::new();
        let mut at = 0;
        for s in &p.song {
            let Some(scene) = p.scenes.iter().position(|x| x.id == s.scene) else {
                continue;
            };
            for _ in 0..s.repeats {
                let end = at + s.bars as u64 * bar;
                sections.push(PlaySection { scene: scene as u16, start: at, end });
                at = end;
            }
        }
        Self {
            seed: p.seed,
            vary_chance: p.vary_chance,
            sig: p.sig,
            swing: p.swing,
            tempo: p.tempo,
            tracks,
            scenes,
            sections,
            tempos: p.tempo_marks.iter().map(|m| (m.bar as u64 * bar, m.tempo)).collect(),
        }
    }

    pub fn song_len(&self) -> u64 {
        self.sections.last().map_or(0, |s| s.end)
    }
    /// Tempo in force at a song position.
    pub fn tempo_at(&self, tick: u64) -> Tempo {
        let i = self.tempos.partition_point(|t| t.0 <= tick);
        if i == 0 { self.tempo } else { self.tempos[i - 1].1 }
    }
    /// Sample position of a song tick when played from the top.
    pub fn song_sample(&self, tick: u64, rate: u32) -> u64 {
        self.span(0, tick, rate)
    }
    /// Samples from one song tick to a later one.
    pub fn span(&self, from: u64, tick: u64, rate: u32) -> u64 {
        let (mut q, mut at) = (0u128, from);
        for &(t, _) in self.tempos.iter().filter(|t| t.0 > from && t.0 < tick) {
            q += self.tempo_at(at).ticks_to_q32(t - at, rate);
            at = t;
        }
        q32_round(q + self.tempo_at(at).ticks_to_q32(tick - at, rate))
    }
}

fn hit_from(n: &Note) -> Hit {
    let mut locks = [Lock { target: Target::Strip(0), value: 0.0 }; MAX_LOCKS];
    let k = n.locks.len().min(MAX_LOCKS);
    locks[..k].copy_from_slice(&n.locks[..k]);
    Hit {
        start: n.start,
        len: n.len.max(1),
        pitch: n.pitch,
        vel: n.vel,
        prob: n.prob,
        accent: n.accent,
        glide: n.glide,
        slide: n.slide,
        micro: n.micro,
        group: n.id.0,
        n_locks: k as u8,
        locks,
    }
}

fn compile_pattern(p: &Pattern, arp: &Arp, seed: u64) -> PlayPattern {
    let len = p.len_ticks();
    let mut hits = Vec::with_capacity(p.notes.len());
    if arp.on {
        arpeggiate(p, arp, seed, &mut hits);
    } else {
        for n in p.notes.iter().filter(|n| n.start < len) {
            let base = hit_from(n);
            let r = n.ratchet.max(1) as u32;
            for i in 0..r {
                let a = n.len * i / r;
                let b = n.len * (i + 1) / r;
                if n.start + a >= len {
                    break;
                }
                hits.push(Hit { start: n.start + a, len: (b - a).max(1), glide: base.glide && i == 0, ..base });
            }
        }
    }
    hits.sort_by_key(|h| (h.start, h.pitch, h.group));
    PlayPattern {
        id: p.id,
        len,
        hits,
        automation: p.automation.iter().filter(|a| !a.points.is_empty()).cloned().collect(),
    }
}

/// Replace held chords by single notes on the arp grid.
fn arpeggiate(p: &Pattern, arp: &Arp, seed: u64, out: &mut Vec<Hit>) {
    let len = p.len_ticks();
    let rate = arp.rate.max(30);
    let (mut held_key, mut index) = (0u64, 0usize);
    let mut last = usize::MAX;
    for step in 0..len.div_ceil(rate) {
        let t = step * rate;
        // `notes` is ordered by start then pitch, which is also "as played".
        let mut held: Vec<&Note> = p.notes.iter().filter(|n| n.start <= t && n.end() > t && n.start < len).collect();
        if held.is_empty() {
            held_key = 0;
            continue;
        }
        let key = held.iter().fold(1, |k, n| hash64(&[k, n.id.0]));
        if key != held_key {
            held_key = key;
            index = 0;
        }
        if arp.mode != ArpMode::AsPlayed {
            held.sort_by_key(|n| (n.pitch, n.id));
        }
        let n = held.len() * arp.octaves.max(1) as usize;
        let i = match arp.mode {
            ArpMode::Up | ArpMode::AsPlayed => index % n,
            ArpMode::Down => n - 1 - index % n,
            ArpMode::UpDown => {
                let cycle = (2 * n).saturating_sub(2).max(1);
                let k = index % cycle;
                if k < n { k } else { cycle - k }
            }
            ArpMode::Random => {
                let mut k = (hash64(&[seed, p.id.0, step as u64]) % n as u64) as usize;
                if k == last && n > 1 {
                    k = (k + 1) % n;
                }
                k
            }
        };
        last = i;
        index += 1;
        let src = held[i % held.len()];
        let mut h = hit_from(src);
        h.pitch = (src.pitch as usize + 12 * (i / held.len())).min(127) as u8;
        h.start = t;
        h.len = (rate * arp.gate.clamp(1, 100) as u32 / 100).max(1);
        h.group = hash64(&[src.id.0, step as u64]);
        out.push(h);
    }
}
