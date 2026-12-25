//! Prints how full each scene of the factory songs is, the fullest first:
//! `cargo run --release -p pf-content --example crowding`
//! With a name, prints who plays when in each of that song's scenes:
//! `cargo run --release -p pf-content --example crowding -- Jungle`
#[path = "../tests/common/mod.rs"]
mod common;

use common::*;
use pf_model::{Project, STEP, Scene};
use std::collections::BTreeSet;

/// One row per part and one column per sixteenth, four bars at most. A `/` is
/// an attack that misses the sixteenths.
fn grid(p: &Project, s: &Scene) {
    let bar = p.sig.bar_ticks();
    let all = attacks(p, s);
    let steps = (p.scene_bars(s.id).min(4) * bar / STEP) as usize;
    let parts: BTreeSet<_> = all.iter().map(|a| &a.part).collect();
    for part in parts {
        let mut row = vec!['.'; steps];
        for a in all.iter().filter(|a| a.part == *part) {
            if let Some(c) = row.get_mut((a.tick / STEP) as usize) {
                *c = if a.tick % STEP == 0 && *c != '/' { 'x' } else { '/' };
            }
        }
        let bars = row.chunks((bar / STEP) as usize);
        let bars: Vec<String> =
            bars.map(|b| b.chunks(4).map(|c| c.iter().collect::<String>()).collect::<Vec<_>>().join(" ")).collect();
        println!("  {part:12} {}", bars.join(" | "));
    }
}

fn main() {
    if let Some(want) = std::env::args().nth(1) {
        for (_, p) in all_starters().iter().filter(|x| x.0.eq_ignore_ascii_case(&want)) {
            for s in &p.scenes {
                println!("{}", s.name);
                grid(p, s);
            }
        }
        return;
    }
    let mut rows = vec![];
    for (name, p) in all_starters() {
        for (i, s) in p.scenes.iter().enumerate() {
            let c = crowding(&p, s);
            rows.push((
                (c.irregular.len(), c.attacks as u32),
                format!(
                    "{:5.1} attacks {:5.1} scattered {:4.0} % anchored {:4.0} % backbeat  {name} {} [{}]: {} of {} busy parts irregular: {}",
                    c.attacks, c.scattered, c.anchored * 100.0, c.backbeat * 100.0,
                    i + 1, s.name, c.irregular.len(), c.busy.len(), c.irregular.join(", ")
                ),
            ));
        }
    }
    rows.sort_by_key(|r| std::cmp::Reverse(r.0));
    rows.iter().for_each(|r| println!("{}", r.1));
}
