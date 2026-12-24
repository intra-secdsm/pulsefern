//! Prints the measurements used to balance the factory content:
//! `cargo run --release -p pf-content --example levels`, followed by
//! `-- presets` to leave out the kits and starters.
#[path = "../tests/common/mod.rs"]
mod common;

use common::*;
use pf_content::presets;
use pf_model::{InstrumentKind, STEP};

fn main() {
    println!("presets: audition level, peak, true loudness");
    for kind in InstrumentKind::ALL {
        let rows = parallel(presets(kind), |p| {
            let f = play(&audition(p), 1.0).frames;
            format!(
                "{:12} {:18} {:6.1} {:6.1} {:6.1}",
                kind.name(),
                p.name,
                audition_level(p, &f),
                peak_db(&f),
                loudness(&f)
            )
        });
        println!("{}", rows.join("\n"));
    }
    if std::env::args().any(|a| a == "presets") {
        return;
    }
    println!("\nkits: loudness/peak of each lane on its own");
    let rows = parallel(presets(InstrumentKind::Drum), |k| {
        let p = audition(k);
        let lanes = (0..p.tracks[0].instrument.lanes.len() as u8).map(|l| {
            let mut p = p.clone();
            let pat = &mut p.tracks[0].patterns[0];
            pat.notes.retain(|n| n.pitch == 3);
            pat.notes.iter_mut().for_each(|n| n.pitch = l);
            pat.notes.retain(|n| n.start % (8 * STEP) == 0);
            let f = play(&p, 0.0).frames;
            format!("{:6.1}/{:5.1}", loudness(&f), peak_db(&f))
        });
        format!("{:14}{}", k.name, lanes.collect::<String>())
    });
    println!("{:14}{}", "", "KSCHORLTYBAZ".chars().map(|c| format!("{c:>12}")).collect::<String>());
    println!("{}", rows.join("\n"));
    println!(
        "\nstarters: song loudness, peak before the limiter, length; then scenes and solo tracks relative to the song"
    );
    let rows = parallel(&all_starters(), |(name, p)| {
        let mut p = p.clone();
        let limiter = p.master.effects.pop();
        assert!(limiter.is_some());
        let song = play(&p, 0.0).frames;
        let level = loudness(&song);
        let over = song.iter().filter(|x| x[0].abs().max(x[1].abs()) > 0.966).count() as f64 / song.len() as f64;
        let mut out = format!(
            "{name}: {level:.1} LUFS, peak {:.1} dB, over {:.3} %, {:.0} s",
            peak_db(&song),
            over * 100.0,
            song.len() as f64 / RATE as f64
        );
        let m = medley(&p);
        let f = play(&m, 0.0).frames;
        let n = f.len() / m.scenes.len();
        for (s, f) in m.scenes.iter().zip(f.chunks(n)) {
            out += &format!("\n    [{}] {:+.1}", s.name, loudness(f) - level);
        }
        for t in &m.tracks {
            let f = play(&only(&m, t.id), 0.0).frames;
            out += &format!("\n    {:16} {:+.1}  peak {:.1}", t.name, loudness(&f) - level, peak_db(&f));
        }
        let b = bands(&song);
        out + &format!("\n    bands {}", b.map(|x| format!("{x:.0}")).join(" "))
    });
    println!("{}", rows.join("\n"));
}
