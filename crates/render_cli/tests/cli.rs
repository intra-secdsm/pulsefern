//! The command line as scripts use it.
use serde_json::Value;
use std::path::PathBuf;
use std::process::{Command, Output};

struct Dir(PathBuf);
impl Dir {
    fn new(test: &str) -> Self {
        let d = std::env::temp_dir().join(format!("render_cli-{test}-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        Self(d)
    }
    fn at(&self, name: &str) -> String {
        self.0.join(name).to_str().unwrap().into()
    }
    fn json(&self, name: &str) -> Value {
        serde_json::from_slice(&std::fs::read(self.at(name)).unwrap()).unwrap()
    }
}
impl Drop for Dir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn run(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_render_cli")).args(args).output().unwrap()
}
fn ok(args: &[&str]) -> String {
    let o = run(args);
    assert!(o.status.success(), "{args:?}: {}", String::from_utf8_lossy(&o.stderr));
    String::from_utf8(o.stdout).unwrap()
}

const TIMING: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../fixtures/timing.json");

#[test]
fn render_writes_audio_and_trace() {
    let d = Dir::new("render");
    let (wav, csv) = (d.at("a.wav"), d.at("a.csv"));
    ok(&["render", "--project", TIMING, "--output", &wav, "--bits=16", "--tail", "0.5", "--trace", &csv]);
    // Four bars and half a second of stereo 16-bit audio after the header.
    assert_eq!(std::fs::metadata(&wav).unwrap().len(), 44 + (384_000 + 24_000) * 4);
    let csv = std::fs::read_to_string(csv).unwrap();
    let on: Vec<u64> =
        csv.lines().filter(|l| l.contains(",on,")).map(|l| l.split(',').next().unwrap().parse().unwrap()).collect();
    assert_eq!(on, (0..64).map(|i| i * 6_000).collect::<Vec<u64>>());
    assert_eq!(csv.lines().count(), 1 + 128);
}

#[test]
fn benchmark_reports_every_figure() {
    let d = Dir::new("bench");
    let json = d.at("b.json");
    ok(&["benchmark", "--fixture", "full-load", "--json", &json, "--runs", "3", "--seconds", "2", "--seed", "7"]);
    let v = d.json("b.json");
    assert_eq!(v["callback"]["heap_operations"], 0);
    assert_eq!(v["callback"]["count"], 3 * 750);
    assert_eq!(
        (&v["dropped_events"], &v["non_finite_resets"], &v["stuck_after_stop"]),
        (&0.into(), &0.into(), &0.into())
    );
    assert_eq!((&v["config"]["seed"], &v["fixture"]["version"]), (&7.into(), &2.into()));
    assert!(v["peak_voices"].as_u64().unwrap() >= 12);
    let c = |k: &str| v["callback"][k].as_f64().unwrap();
    assert!(
        0.0 < c("p50_us") && c("p50_us") <= c("p95_us") && c("p95_us") <= c("p99_us") && c("p99_us") <= c("max_us")
    );
    let r = &v["real_time_factor"];
    assert!(r["min"].as_f64() <= r["median"].as_f64() && r["median"].as_f64() <= r["max"].as_f64());
}

#[test]
fn traces_do_not_depend_on_the_block_size() {
    let d = Dir::new("trace");
    let of = |block: &str| {
        ok(&["trace", "--fixture", "timing", "--block-size", block, "--json", &d.at("t.json")]);
        let v = d.json("t.json");
        (v["events"].clone(), v["audio_sha256"].clone())
    };
    let first = of("127");
    assert_eq!(first.0.as_array().unwrap().len(), 128);
    for b in ["128", "256", "512"] {
        assert_eq!(of(b), first);
    }
}

#[test]
fn verification_passes_and_is_honest_about_the_rest() {
    let d = Dir::new("verify");
    let table = ok(&["verify", "--json", &d.at("v.json")]);
    let v = d.json("v.json");
    let of = |result: &str| {
        let c = v["checks"].as_array().unwrap().iter().filter(|c| c["result"] == result);
        c.map(|c| c["id"].as_str().unwrap().to_string()).collect::<Vec<_>>()
    };
    assert_eq!(of("passed"), ["T02", "T03", "T04", "T05", "T12"]);
    assert_eq!(of("not run").len(), 11);
    assert!(table.contains("T14  not run"));
}

#[test]
fn mistakes_have_distinct_exit_codes() {
    let d = Dir::new("errors");
    let code = |args: &[&str]| {
        let o = run(args);
        assert!(String::from_utf8(o.stderr).unwrap().contains("error: "), "{args:?}");
        o.status.code()
    };
    let out = d.at("x");
    for usage in [
        &[][..],
        &["dance"],
        &["render", "--project", TIMING],
        &["render", "--project", TIMING, "--output", &out, "--bits", "12"],
        &["render", "--project", TIMING, "--output", &out, "--tail", "NaN"],
        &["benchmark", "--fixture", "timing", "--json", &out, "--runs", "2"],
        &["verify", "--json"],
    ] {
        assert_eq!(code(usage), Some(2), "{usage:?}");
    }
    let endless = std::fs::read_to_string(TIMING).unwrap().replace("\"repeats\": 1", "\"repeats\": 64");
    let endless = endless.replace("\"bars\": 4", "\"bars\": 256").replace("\"tempo\": 120000", "\"tempo\": 40000");
    std::fs::write(d.at("long.json"), endless).unwrap();
    std::fs::write(d.at("bad.json"), "{\"schema\": 99}").unwrap();
    for project in [d.at("none"), d.at("bad.json"), d.at("long.json")] {
        assert_eq!(code(&["render", "--project", &project, "--output", &out]), Some(1), "{project}");
    }
    assert!(!d.0.join("x").exists(), "nothing may be written after an error");
}
