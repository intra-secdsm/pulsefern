#![allow(dead_code, reason = "each test binary uses its own part")]
use pf_model::*;
use std::path::{Path, PathBuf};

/// A folder of its own for one test, removed afterwards.
pub struct Dir(pub PathBuf);

impl Dir {
    pub fn new(test: &str) -> Self {
        let d = std::env::temp_dir().join(format!("pulsefern-{test}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        Self(d)
    }
    pub fn at(&self, name: &str) -> PathBuf {
        self.0.join(name)
    }
}
impl Drop for Dir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}
impl AsRef<Path> for Dir {
    fn as_ref(&self) -> &Path {
        &self.0
    }
}

pub fn tone(rate: u32, frames: usize, step: f32) -> SampleData {
    let at = |i: usize| ((i as f32 * step).fract() - 0.5) * 0.8;
    SampleData { rate, frames: (0..frames).map(|i| [at(i), -0.7 * at(i + 9)]).collect() }
}

/// A project in which every field differs from its default.
pub fn full() -> Project {
    let mut p = Project::empty();
    p.name = "Röund \"trip\" 🎛".into();
    p.notes = "two\nlines".into();
    p.genre = "Electro".into();
    p.tempo = Tempo(127_531);
    p.sig = TimeSig { num: 7, den: 8 };
    p.swing = Swing { permille: 587, unit: SwingUnit::Eighth };
    p.key.root = 7;
    p.seed = u64::MAX - 12;
    p.vary_chance = false;
    for (i, data) in [tone(48_000, 9_000, 0.013), tone(22_050, 3_000, 0.002)].into_iter().enumerate() {
        let id = AssetId(p.fresh());
        p.assets.push(Asset { id, ..pf_project::make_asset(&format!("hit {i}"), "made for a test", data) });
    }
    for (i, k) in InstrumentKind::ALL.into_iter().enumerate() {
        let id = p.add_track(&format!("track {i}"), Instrument::new(k)).unwrap();
        let fx = [EffectKind::ALL[i], EffectKind::ALL[i + 6]].map(|k| Effect::new(SlotId(p.fresh()), k));
        p.duplicate_pattern(id, p.track(id).unwrap().patterns[0].id).unwrap();
        let t = p.track_mut(id).unwrap();
        t.effects = fx.to_vec();
        t.effects[1].bypass = i % 2 == 0;
        let last = t.effects[0].params.len() as u8 - 1;
        t.set_base(Target::Fx { slot: 0, param: last }, 0.123_456_79);
        t.set_base(Target::Strip(strip::VOLUME as u8), -7.1 / (i + 1) as f32);
        t.set_base(Target::Strip(strip::SEND_A as u8), 0.1 * i as f32);
        let fx_value = t.spec(Target::Fx { slot: 0, param: last }).unwrap().from_norm(0.9);
        t.instrument.preset = format!("preset {i}");
        t.instrument.set_param(3, 0.333_333_34);
        (t.scale_lock, t.gen_lock) = (i == 1, i == 2);
        t.color = [i as u8, 2, 3];
        t.arp = Arp { on: i == 2, mode: ArpMode::UpDown, rate: 160, octaves: 2, gate: 45 };
        let first = t.patterns[0].id;
        let q = &mut t.patterns[0];
        (q.steps, q.step_ticks) = (13 + i as u32, 160);
        q.automation = vec![AutoLane {
            target: Target::Strip(strip::PAN as u8),
            points: vec![AutoPoint { tick: 5, value: -0.7 }, AutoPoint { tick: 1500, value: 0.1 }],
        }];
        for s in 0..13 {
            let mut n = Note::new(s * 160 + 3, 250, if i == 0 { s as u8 % 12 } else { 40 + s as u8 });
            (n.vel, n.prob, n.accent, n.glide) = (60 + s as u8, 100 - s as u8, s % 3 == 0, s % 4 == 1);
            (n.micro, n.ratchet, n.slide) = (s as i16 * 9 - 50, 1 + s as u8 % 4, s as i8 - 6);
            n.set_lock(Target::Inst(1), Some(0.1 + s as f32 * 0.07));
            n.set_lock(Target::Fx { slot: 0, param: last }, Some(fx_value));
            p.add_note(id, first, n).unwrap();
        }
    }
    p.tracks[0].instrument.lanes[2].sample = Some(p.assets[1].id);
    p.tracks[0].instrument.lanes[2].params[drum::SAMPLE_MIX] = 0.8;
    p.tracks[3].instrument.sample = Some(p.assets[0].id);
    p.tracks[1].mute = true;
    p.returns[1].strip[strip::EQ_LOW] = -3.3;
    p.master.strip[strip::VOLUME] = -1.7;
    let mut scene = p.scenes[0].clone();
    scene.id = SceneId(p.fresh());
    scene.name = "Break".into();
    scene.slots.remove(&p.tracks[2].id);
    scene.slots.insert(p.tracks[0].id, p.tracks[0].patterns[1].id);
    p.scenes.push(scene);
    for (i, kind) in [SectionKind::Intro, SectionKind::Drop].into_iter().enumerate() {
        let id = SectionId(p.fresh());
        p.song.push(Section { id, scene: p.scenes[i].id, kind, bars: 1, repeats: 1 + i as u32 });
    }
    p.tempo_marks.push(TempoMark { bar: 1, tempo: Tempo(141_007) });
    let place = Place::Track(p.tracks[1].id);
    let f = &mut p.performance;
    f.macros[1].name = "Süd".into();
    assert!(f.set_route(1, Route { place, target: Target::Inst(3), amount: -0.3 }));
    assert!(f.set_route(7, Route { place: Place::Return(1), target: Target::Fx { slot: 0, param: 1 }, amount: 0.7 }));
    (f.x, f.y) = (Axis::Macro(1), Axis::Filter);
    f.position = Position { macros: [0.1; MACROS], filter: -0.2, resonance: 0.3, division: 5, gate: 0.6, fade: 0.4 };
    p.validate().unwrap();
    p
}
