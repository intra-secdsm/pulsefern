//! Settings that belong to the user rather than to a project.
use crate::actions::Action;
use pf_audio_io::AudioConfig;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::PathBuf;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Prefs {
    pub device: Option<String>,
    pub rate: Option<u32>,
    pub buffer: Option<u32>,
    /// Listening level in dB; does not affect exports.
    pub monitor_db: f32,
    pub zoom: f32,
    pub hex_rows: bool,
    pub show_welcome: bool,
    /// Only the shortcuts that differ from the defaults.
    pub shortcuts: BTreeMap<Action, String>,
}

impl Default for Prefs {
    fn default() -> Self {
        Self {
            device: None,
            rate: None,
            buffer: Some(256),
            monitor_db: 0.0,
            zoom: 1.0,
            hex_rows: true,
            show_welcome: true,
            shortcuts: BTreeMap::new(),
        }
    }
}

fn path() -> PathBuf {
    pf_project::data_dir().join("settings.json")
}

impl Prefs {
    /// Unreadable settings fall back to defaults; they never block start-up.
    pub fn load() -> Self {
        let mut p: Self = std::fs::read(path()).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
        p.zoom = if p.zoom.is_finite() { p.zoom.clamp(0.6, 2.5) } else { 1.0 };
        p.monitor_db = if p.monitor_db.is_finite() { p.monitor_db.clamp(-60.0, 0.0) } else { 0.0 };
        p
    }
    pub fn save(&self) -> Result<(), String> {
        let path = path();
        let dir = path.parent().ok_or("no settings folder")?;
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
        let tmp = path.with_extension("tmp");
        let json = serde_json::to_vec_pretty(self).map_err(|e| e.to_string())?;
        std::fs::write(&tmp, json).and_then(|()| std::fs::rename(&tmp, &path)).map_err(|e| e.to_string())
    }
    pub fn audio(&self) -> AudioConfig {
        AudioConfig { device: self.device.clone(), rate: self.rate, buffer: self.buffer }
    }
    pub fn monitor_gain(&self) -> f32 {
        if self.monitor_db <= -59.9 { 0.0 } else { 10f32.powf(self.monitor_db / 20.0) }
    }
}
