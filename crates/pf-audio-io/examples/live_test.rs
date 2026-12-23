//! Plays a busy test pattern on a real device and prints callback statistics.
//!
//! `live_test [seconds] [buffer frames or 0] [listening level 0..1] [device id]`
use pf_audio_io::*;
use pf_engine::{Command, Engine};
use pf_model::*;
use std::time::Duration;

#[global_allocator]
static ALLOC: pf_rtcheck::CheckedAlloc = pf_rtcheck::CheckedAlloc;

fn load() -> Project {
    let mut p = Project::empty();
    let kinds = [InstrumentKind::Drum, InstrumentKind::Bass, InstrumentKind::Poly, InstrumentKind::Poly];
    for (i, k) in kinds.into_iter().cycle().take(8).enumerate() {
        let t = p.add_track(&format!("t{i}"), Instrument::new(k)).unwrap();
        let pid = p.tracks[i].patterns[0].id;
        for s in 0..16u32 {
            let n = match k {
                InstrumentKind::Drum => Note::new(s * STEP, STEP, if s % 4 == 0 { 0 } else { 3 + (s % 2) as u8 }),
                InstrumentKind::Bass => Note::new(s * STEP, STEP, 36 + [0u8, 0, 12, 3][s as usize % 4]),
                _ if s % 4 == 0 => Note::new(s * STEP, 4 * STEP, 60 + [0u8, 3, 7, 10][s as usize / 4]),
                _ => continue,
            };
            p.add_note(t, pid, n).unwrap();
        }
        p.tracks[i].strip[strip::VOLUME] = -10.0;
        p.tracks[i].strip[strip::SEND_A] = 0.2;
        let e = Effect::new(SlotId(p.fresh()), EffectKind::ALL[i % 6]);
        p.tracks[i].effects.push(e);
    }
    p
}

fn main() {
    let mut a = std::env::args().skip(1);
    let secs: u64 = a.next().and_then(|s| s.parse().ok()).unwrap_or(5);
    let buffer = a.next().and_then(|s| s.parse().ok()).filter(|b| *b > 0);
    let level: f32 = a.next().and_then(|s| s.parse().ok()).unwrap_or(0.1);
    let device = a.next();
    for d in list_devices() {
        println!("{} {} [{}] {}", if d.is_default { "*" } else { " " }, d.name, d.host, d.id);
    }
    let p = load();
    let mut remote = None;
    let cfg = AudioConfig { device, rate: Some(48_000), buffer };
    let out = Output::open(&cfg, |rate| {
        let (e, r) = Engine::new(&p, rate);
        remote = Some(r);
        e
    });
    let out = match out {
        Ok(o) => o,
        Err(e) => {
            eprintln!("{e}");
            std::process::exit(1);
        }
    };
    out.stats.set_monitor(level);
    println!(
        "opened {} via {}: {} Hz, {} channels, {}, requested buffer {:?}",
        out.device, out.host, out.rate, out.channels, out.format, out.requested_buffer
    );
    let mut r = remote.expect("open() builds the engine");
    let _ = r.commands.push(Command::Play { tick: 0, count_in: 0 });
    for _ in 0..secs * 10 {
        std::thread::sleep(Duration::from_millis(100));
        if out.health() != Health::Running {
            println!("stream stopped: {:?}", out.health());
            break;
        }
    }
    println!("{:#?}", out.stats.report());
    println!("callback heap operations: {}", pf_rtcheck::violations());
    println!("voices at end: {:?}, dropped events: {:?}", r.telemetry.voices, r.telemetry.dropped);
}
