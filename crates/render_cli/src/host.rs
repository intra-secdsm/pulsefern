//! Facts about the machine and build. What cannot be determined is `null`.
use serde_json::{Value, json};
use std::fs::read_to_string;

fn field(file: &str, key: &str, sep: char) -> Option<String> {
    let text = read_to_string(file).ok()?;
    let line = text.lines().find(|l| l.split(sep).next().is_some_and(|k| k.trim() == key))?;
    Some(line.split_once(sep)?.1.trim().trim_matches('"').to_string())
}

pub fn describe() -> Value {
    json!({
        "os": std::env::consts::OS,
        "os_release": field("/etc/os-release", "PRETTY_NAME", '='),
        "kernel": read_to_string("/proc/sys/kernel/osrelease").ok().map(|s| s.trim().to_string()),
        "arch": std::env::consts::ARCH,
        "cpu": field("/proc/cpuinfo", "model name", ':'),
        "logical_cpus": std::thread::available_parallelism().ok().map(|n| n.get()),
        "render_cli": env!("CARGO_PKG_VERSION"),
        "toolchain": env!("BUILT_WITH"),
        "build": if cfg!(debug_assertions) { "debug" } else { "release" },
    })
}

/// Processor time used so far by the main thread, in seconds.
pub fn cpu_seconds() -> Option<f64> {
    let s = read_to_string("/proc/self/schedstat").ok()?;
    Some(s.split_whitespace().next()?.parse::<u64>().ok()? as f64 * 1e-9)
}

/// Memory figure from the kernel, such as `VmRSS` or `VmHWM`, in bytes.
pub fn memory(key: &str) -> Option<u64> {
    let kb = field("/proc/self/status", key, ':')?;
    Some(kb.strip_suffix("kB")?.trim().parse::<u64>().ok()? * 1024)
}
