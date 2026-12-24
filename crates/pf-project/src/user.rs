//! Files the program keeps for the user: recovery copy, presets, patterns.
use crate::disk::{self, read_limited, write_atomic};
use crate::package::{attach, read_beside, write_beside};
use crate::{EXTENSION, MAX_AUDIO_BYTES, ProjectError, asset, save, sha256_hex};
use pf_model::*;
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

const MAX_LIBRARY_FILE: u64 = 8 << 20;
const MAX_LISTED: usize = 10_000;
const PRESET: &str = "pulsefern-preset";
const PATTERN: &str = "pulsefern-pattern";
const VERSION: u32 = 2;

/// Where the program keeps the user's files. `PULSEFERN_DATA_DIR` overrides
/// the platform's usual place.
pub fn data_dir() -> PathBuf {
    if let Some(d) = std::env::var_os("PULSEFERN_DATA_DIR").filter(|d| !d.is_empty()) {
        return d.into();
    }
    directories::ProjectDirs::from("", "", "Pulsefern")
        .map_or_else(|| std::env::temp_dir().join("pulsefern"), |d| d.data_dir().to_owned())
}

/// Write a recovery copy without touching the user's own file. Slow for large
/// projects; call from a background thread.
pub fn autosave(p: &Project) -> Result<PathBuf, ProjectError> {
    UserDir::default().autosave(p)
}
/// The recovery copy left by a session that did not end normally. Ask the user
/// about it before the first new autosave, which replaces it.
pub fn pending_recovery() -> Option<PathBuf> {
    UserDir::default().pending_recovery()
}
/// Forget the recovery copy: after a save, a clean exit, or when declined.
pub fn clear_recovery() {
    UserDir::default().clear_recovery();
}
/// Save an instrument under a name, replacing a preset of the same name and
/// kind. Instruments that play samples need [`save_preset_with`].
pub fn save_preset(name: &str, i: &Instrument) -> Result<PathBuf, ProjectError> {
    UserDir::default().save_preset(name, i, &[])
}
/// As [`save_preset`], taking any samples from the project's assets.
pub fn save_preset_with(name: &str, i: &Instrument, assets: &[Asset]) -> Result<PathBuf, ProjectError> {
    UserDir::default().save_preset(name, i, assets)
}
pub fn list_presets(kind: InstrumentKind) -> Vec<LibraryEntry> {
    UserDir::default().list_presets(kind)
}
/// Export a pattern to the user's library.
pub fn save_pattern(name: &str, t: &Track, p: PatternId) -> Result<PathBuf, ProjectError> {
    UserDir::default().save_pattern(name, t, p)
}
pub fn list_patterns() -> Vec<LibraryEntry> {
    UserDir::default().list_patterns()
}

/// The user's files below an explicit folder.
#[derive(Clone, Debug)]
pub struct UserDir(pub PathBuf);

impl Default for UserDir {
    fn default() -> Self {
        Self(data_dir())
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LibraryEntry {
    pub name: String,
    pub path: PathBuf,
}

#[derive(Serialize, Deserialize)]
struct Preset1 {
    format: String,
    version: u32,
    name: String,
    instrument: Instrument,
    samples: Vec<Asset>,
}

#[derive(Serialize, Deserialize)]
struct Pattern1 {
    format: String,
    version: u32,
    name: String,
    /// What the locks and automation refer to.
    instrument: InstrumentKind,
    effects: Vec<EffectKind>,
    pattern: Pattern,
}

fn kind_folder(k: InstrumentKind) -> &'static str {
    match k {
        InstrumentKind::Drum => "drum",
        InstrumentKind::Bass => "bass",
        InstrumentKind::Poly => "poly",
        InstrumentKind::Sampler => "sampler",
        InstrumentKind::Fm => "fm",
        InstrumentKind::Wavetable => "wavetable",
        InstrumentKind::Granular => "granular",
    }
}

/// A file name every platform accepts. Names that had to be altered get a
/// hash, so two different names never share a file, not even where the file
/// system ignores case.
fn file_name(name: &str) -> String {
    let safe: String = name.chars().map(|c| if c.is_alphanumeric() || " -_".contains(c) { c } else { '_' }).collect();
    let short: String = safe.trim().chars().take(48).collect();
    let device = ["con", "prn", "aux", "nul"].contains(&&*short.to_lowercase())
        || (short.len() == 4 && ["com", "lpt"].iter().any(|d| short.to_lowercase().starts_with(d)));
    if short == name && !short.is_empty() && !device && short == short.to_lowercase() {
        format!("{short}.json")
    } else {
        format!("{} {}.json", if device { "_" } else { short.trim() }, &sha256_hex(name.as_bytes())[..8]).trim().into()
    }
}

fn write_json(path: &Path, v: &impl Serialize) -> Result<(), ProjectError> {
    let mut json = serde_json::to_vec_pretty(v).map_err(|e| ProjectError::Invalid(e.to_string()))?;
    json.push(b'\n');
    write_atomic(path, |w| w.write_all(&json).map_err(ProjectError::io("write", path)))
}

fn read_json<T: DeserializeOwned>(path: &Path, format: &str) -> Result<T, ProjectError> {
    #[derive(Deserialize)]
    struct Head {
        format: String,
        version: u64,
    }
    let (f, _) = disk::open(path)?;
    let bytes = read_limited(f, MAX_LIBRARY_FILE, "the file")?;
    let head: Head = serde_json::from_slice(&bytes).map_err(|_| ProjectError::NotAProject(path.to_owned()))?;
    if head.format != format {
        return Err(ProjectError::NotAProject(path.to_owned()));
    }
    if head.version > VERSION as u64 {
        return Err(ProjectError::Newer { found: head.version, supported: VERSION });
    }
    serde_json::from_slice(&bytes).map_err(|e| ProjectError::Damaged(e.to_string()))
}

fn list(dir: &Path, format: &str) -> Vec<LibraryEntry> {
    #[derive(Deserialize)]
    struct Head {
        name: String,
    }
    let files = fs::read_dir(dir).into_iter().flatten().flatten().map(|e| e.path());
    let mut v: Vec<_> = files
        .filter(|p| p.extension().is_some_and(|e| e == "json"))
        .take(MAX_LISTED)
        .filter_map(|path| Some(LibraryEntry { name: read_json::<Head>(&path, format).ok()?.name, path }))
        .collect();
    v.sort_by_cached_key(|e| (e.name.to_lowercase(), e.path.clone()));
    v
}

fn remap(i: &mut Instrument, map: impl Fn(AssetId) -> Option<AssetId>) -> Option<()> {
    for s in i.sample.iter_mut().chain(i.lanes.iter_mut().filter_map(|l| l.sample.as_mut())) {
        *s = map(*s)?;
    }
    Some(())
}

impl UserDir {
    fn folder(&self, parts: &[&str]) -> Result<PathBuf, ProjectError> {
        let d = parts.iter().fold(self.0.clone(), |d, p| d.join(p));
        fs::create_dir_all(&d).map_err(ProjectError::io("create", &d))?;
        Ok(d)
    }
    fn recovery(&self) -> PathBuf {
        self.0.join("recovery").join(format!("autosave.{EXTENSION}"))
    }

    pub fn autosave(&self, p: &Project) -> Result<PathBuf, ProjectError> {
        self.folder(&["recovery"])?;
        let path = self.recovery();
        save(p, &path)?;
        Ok(path)
    }
    pub fn pending_recovery(&self) -> Option<PathBuf> {
        Some(self.recovery()).filter(|p| p.is_file())
    }
    pub fn clear_recovery(&self) {
        // Nothing useful can be done if it is already gone or locked.
        let _ = fs::remove_file(self.recovery());
    }

    pub fn save_preset(&self, name: &str, i: &Instrument, assets: &[Asset]) -> Result<PathBuf, ProjectError> {
        let mut samples: Vec<Asset> = vec![];
        for id in i.assets() {
            let a = assets.iter().find(|a| a.id == id);
            let Some((a, d)) = a.and_then(|a| Some((a, a.data.as_ref()?))) else {
                return Err(ProjectError::NeedsSample(name.into()));
            };
            asset::check(d).map_err(|e| ProjectError::Invalid(format!("sample \"{}\" {e}", a.name)))?;
            if samples.iter().all(|s| s.id != id) {
                samples.push(Asset { hash: asset::hash(d), ..a.clone() });
            }
        }
        let path = self.folder(&["presets", kind_folder(i.kind)])?.join(file_name(name));
        write_beside(&samples, &path)?;
        let instrument = Instrument { preset: name.into(), ..i.clone() };
        write_json(
            &path,
            &Preset1 { format: PRESET.into(), version: VERSION, name: name.into(), instrument, samples },
        )?;
        Ok(path)
    }
    /// Readable presets of one kind, by name. Unreadable files are left out.
    pub fn list_presets(&self, kind: InstrumentKind) -> Vec<LibraryEntry> {
        list(&self.0.join("presets").join(kind_folder(kind)), PRESET)
    }

    pub fn save_pattern(&self, name: &str, t: &Track, p: PatternId) -> Result<PathBuf, ProjectError> {
        let path = self.folder(&["patterns"])?.join(file_name(name));
        write_pattern(name, t, p, &path)?;
        Ok(path)
    }
    pub fn list_patterns(&self) -> Vec<LibraryEntry> {
        list(&self.0.join("patterns"), PATTERN)
    }
}

/// An instrument read from a preset file, with its samples.
#[derive(Debug)]
pub struct Preset {
    pub name: String,
    instrument: Instrument,
    samples: Vec<Asset>,
    /// Samples that could not be found; the preset is silent there.
    pub warnings: Vec<String>,
}

pub fn load_preset(path: &Path) -> Result<Preset, ProjectError> {
    let f: Preset1 = read_json(path, PRESET)?;
    let mut p = Preset { name: f.name, instrument: f.instrument, samples: f.samples, warnings: vec![] };
    if p.samples.len() > MAX_LANES + 1 {
        return Err(ProjectError::Damaged("too many samples".into()));
    }
    // Trying it on an empty project applies the same checks as opening one.
    let mut trial = Project::empty();
    let instrument = p.install(&mut trial)?;
    trial.add_track("", instrument);
    trial.validate().map_err(ProjectError::Damaged)?;
    let mut budget = MAX_AUDIO_BYTES;
    attach(&mut p.samples, |hash| read_beside(path, hash, &mut budget), &mut p.warnings)?;
    Ok(p)
}

impl Preset {
    /// Add the preset's samples to a project, reusing those it already has,
    /// and return the instrument for use in one of its tracks.
    pub fn install(&self, project: &mut Project) -> Result<Instrument, ProjectError> {
        let same = |a: &Asset, s: &Asset| a.hash == s.hash && (a.data.is_some() || s.data.is_none());
        let fresh = self.samples.iter().filter(|s| !project.assets.iter().any(|a| same(a, s))).count();
        if project.assets.len() + fresh > MAX_ASSETS {
            return Err(ProjectError::TooLarge(format!("a project can hold {MAX_ASSETS} samples")));
        }
        let mut map = vec![];
        for s in &self.samples {
            let id = project.assets.iter().find(|a| same(a, s)).map(|a| a.id).unwrap_or_else(|| {
                let id = AssetId(project.fresh());
                project.assets.push(Asset { id, ..s.clone() });
                id
            });
            map.push((s.id, id));
        }
        let mut i = self.instrument.clone();
        remap(&mut i, |id| map.iter().find(|m| m.0 == id).map(|m| m.1))
            .ok_or_else(|| ProjectError::Damaged("the preset does not name the sample it plays".into()))?;
        Ok(i)
    }
}

/// Write one pattern to a file of its own.
pub fn export_pattern(t: &Track, p: PatternId, path: &Path) -> Result<(), ProjectError> {
    write_pattern("", t, p, path)
}

/// An empty name keeps the pattern's own.
fn write_pattern(name: &str, t: &Track, p: PatternId, path: &Path) -> Result<(), ProjectError> {
    let mut pattern = t.pattern(p).ok_or_else(|| ProjectError::Invalid("the pattern no longer exists".into()))?.clone();
    if !name.is_empty() {
        pattern.name = name.into();
    }
    let file = Pattern1 {
        format: PATTERN.into(),
        version: VERSION,
        name: pattern.name.clone(),
        instrument: t.instrument.kind,
        effects: t.effects.iter().map(|e| e.kind).collect(),
        pattern,
    };
    write_json(path, &file)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ImportedPattern {
    pub id: PatternId,
    /// Locks and automation lanes left out because the track has no such
    /// control, or a different one in its place.
    pub dropped: usize,
}

/// Add a pattern file to a track under fresh ids. The project is unchanged on
/// failure.
pub fn import_pattern(path: &Path, project: &mut Project, track: TrackId) -> Result<ImportedPattern, ProjectError> {
    let f: Pattern1 = read_json(path, PATTERN)?;
    let mut next = project.clone();
    let t = next.track(track).ok_or_else(|| ProjectError::WrongTrack("the track no longer exists".into()))?;
    let kind = t.instrument.kind;
    if (kind == InstrumentKind::Drum) != (f.instrument == InstrumentKind::Drum) {
        let (a, b) = if kind == InstrumentKind::Drum { ("melodic", "drums") } else { ("a drum", "a melodic part") };
        return Err(ProjectError::WrongTrack(format!("it is {a} pattern and this track plays {b}")));
    }
    if t.patterns.len() >= MAX_PATTERNS {
        return Err(ProjectError::WrongTrack(format!("it already has {MAX_PATTERNS} patterns")));
    }
    // The two synthesizers share one parameter table, so their locks agree.
    let same_table = std::ptr::eq(kind.specs(), f.instrument.specs());
    let fits = |target: Target| {
        t.spec(target).is_some()
            && match target {
                Target::Inst(_) => same_table,
                Target::Strip(_) => true,
                Target::Fx { slot, .. } => {
                    let slot = slot as usize;
                    t.effects.get(slot).map(|e| e.kind) == f.effects.get(slot).copied()
                }
            }
    };
    let mut pattern = f.pattern;
    let mut dropped = pattern.automation.len();
    pattern.automation.retain(|a| fits(a.target));
    dropped -= pattern.automation.len();
    for n in &mut pattern.notes {
        dropped += n.locks.len();
        n.locks.retain(|l| fits(l.target));
        dropped -= n.locks.len();
    }
    let id = PatternId(next.fresh());
    pattern.id = id;
    for n in &mut pattern.notes {
        n.id = NoteId(next.fresh());
    }
    pattern.sort();
    if let Some(t) = next.track_mut(track) {
        t.patterns.push(pattern);
    }
    next.validate().map_err(ProjectError::Damaged)?;
    crate::package::tame(&mut next);
    *project = next;
    Ok(ImportedPattern { id, dropped })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn file_names_are_portable_and_distinct() {
        assert_eq!(file_name("warm bass"), "warm bass.json");
        for bad in ["", "  ", "../../etc/passwd", "CON", "com1", "a/b", "a\\b", "x\0", "Ünï:çødé", &"long ".repeat(99)]
        {
            let f = file_name(bad);
            assert!(
                f.len() < 160 && !f.contains(['/', '\\', ':', '\0', '.'].as_slice()) || f.matches('.').count() == 1
            );
            assert!(!f.contains(['/', '\\', ':', '\0']) && !f.starts_with('.'), "{f}");
            assert_ne!(f.split('.').next().unwrap().to_lowercase(), "con");
        }
        assert_ne!(file_name("a/b").to_lowercase(), file_name("a_b").to_lowercase());
        assert_ne!(file_name("Bass").to_lowercase(), file_name("bass").to_lowercase());
    }
}
