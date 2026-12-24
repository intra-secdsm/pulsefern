use crate::asset::{self, asset_path, is_hash};
use crate::disk::{self, read_limited, write_atomic};
use crate::{MAX_AUDIO_BYTES, MAX_MANIFEST_BYTES, ProjectError};
use pf_model::*;
use serde::Deserialize;
use serde_json::Value;
use std::borrow::Cow;
use std::collections::{HashMap, HashSet};
use std::fs::File;
use std::io::{BufReader, Read, Seek, SeekFrom, Write};
use std::path::{Component, Path};
use std::sync::Arc;
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipArchive, ZipWriter};

const MANIFEST: &str = "manifest.json";
/// Room for the manifest and whatever an archiver adds (folders, notes).
const MAX_ENTRIES: usize = MAX_ASSETS + 32;
const MAX_NAME: usize = 256;

pub struct Loaded {
    pub project: Project,
    /// Things the user should know about, in plain language.
    pub warnings: Vec<String>,
    /// Assets whose audio could not be loaded and may be relinked.
    pub missing: Vec<AssetId>,
}

/// Converts a manifest of one schema version to the next.
type Step = fn(Value) -> Result<Value, String>;
/// Oldest schema that can still be opened.
const OLDEST: u32 = 1;
/// `STEPS[i]` upgrades schema `OLDEST + i`. The length makes the build fail
/// until a new schema version comes with its migration.
const STEPS: [Step; (SCHEMA_VERSION - OLDEST) as usize] = [
    // 2 adds instruments, effects, modulation and sidechains; what was there is unchanged.
    Ok, // 3 adds performance controls and the beat repeat effect; again nothing else changes.
    Ok, // 4 adds an optional MIDI output to tracks.
    Ok,
];

/// Open a project package, or a bare manifest with an `assets` folder beside it.
pub fn load(path: &Path) -> Result<Loaded, ProjectError> {
    let (mut file, len) = disk::open(path)?;
    let err = ProjectError::io("read", path);
    let mut magic = vec![];
    (&mut file).take(4).read_to_end(&mut magic).map_err(&err)?;
    file.rewind().map_err(&err)?;
    let not_ours = |e| match e {
        ProjectError::NotAProject(_) => ProjectError::NotAProject(path.to_owned()),
        e => e,
    };
    if magic == b"PK\x03\x04" {
        return load_package(file, len).map_err(not_ours);
    }
    if !magic.trim_ascii_start().starts_with(b"{") {
        return Err(ProjectError::NotAProject(path.to_owned()));
    }
    let bytes = read_limited(file, MAX_MANIFEST_BYTES, "the manifest")?;
    let project = parse_manifest(&bytes).map_err(not_ours)?;
    let mut budget = MAX_AUDIO_BYTES;
    finish(project, |hash| read_beside(path, hash, &mut budget))
}

/// Read a sample stored next to a bare manifest. `None` when there is none.
pub fn read_beside(manifest: &Path, hash: &str, budget: &mut u64) -> Option<Result<SampleData, String>> {
    let (f, _) = disk::open(&manifest.with_file_name("assets").join(format!("{hash}.wav"))).ok()?;
    Some(asset::decode(f, hash, budget))
}

fn load_package(mut file: File, len: u64) -> Result<Loaded, ProjectError> {
    let bad = |e: zip::result::ZipError| ProjectError::Damaged(e.to_string());
    refuse_zip64(&mut file, len)?;
    let mut zip = ZipArchive::new(BufReader::new(file)).map_err(bad)?;
    if zip.len() > MAX_ENTRIES {
        return Err(ProjectError::TooLarge(format!("the package holds {} files", zip.len())));
    }
    if zip.has_duplicate_names() {
        return Err(ProjectError::Damaged("two entries share a name".into()));
    }
    // Nothing is ever extracted, but such names only occur in hostile files.
    for i in 0..zip.len() {
        let e = zip.by_index_data(i).map_err(bad)?;
        let name = e.name().map_err(bad)?;
        let escapes = name.contains(['\\', ':', '\0'])
            || Path::new(&*name).components().any(|c| !matches!(c, Component::Normal(_) | Component::CurDir));
        if escapes {
            return Err(ProjectError::UnsafePath(name.chars().take(80).collect()));
        }
    }
    let manifest = match zip.by_name(MANIFEST) {
        Ok(f) => read_limited(f, MAX_MANIFEST_BYTES, "the manifest")?,
        Err(zip::result::ZipError::FileNotFound) => return Err(ProjectError::NotAProject(MANIFEST.into())),
        Err(e) => return Err(bad(e)),
    };
    let project = parse_manifest(&manifest)?;
    // Audio is stored uncompressed, so a small file that claims to hold a lot
    // of it is a decompression bomb.
    let mut budget = MAX_AUDIO_BYTES.min((64 << 20) + len.saturating_mul(64));
    finish(project, |hash| {
        let i = zip.index_for_name(&asset_path(hash))?;
        Some(zip.by_index(i).map_err(|e| e.to_string()).and_then(|f| asset::decode(f, hash, &mut budget)))
    })
}

/// A ZIP64 directory can claim billions of entries, for which the archive
/// reader would reserve memory up front. Packages never need that format.
fn refuse_zip64(file: &mut File, len: u64) -> Result<(), ProjectError> {
    const END: &[u8] = b"PK\x05\x06";
    const LOCATOR: &[u8] = b"PK\x06\x07";
    const GAP: usize = 20;
    let bad = |e: std::io::Error| ProjectError::Damaged(e.to_string());
    file.seek(SeekFrom::Start(len.saturating_sub(1 << 17))).map_err(bad)?;
    let mut tail = vec![];
    (&mut *file).take(1 << 17).read_to_end(&mut tail).map_err(bad)?;
    file.rewind().map_err(bad)?;
    if tail.windows(GAP + 4).any(|w| w.starts_with(LOCATOR) && w.ends_with(END)) {
        return Err(ProjectError::TooLarge("the package uses the ZIP64 format, which Pulsefern never writes".into()));
    }
    Ok(())
}

pub fn parse_manifest(bytes: &[u8]) -> Result<Project, ProjectError> {
    parse_with(bytes, OLDEST, &STEPS)
}

fn parse_with(bytes: &[u8], oldest: u32, steps: &[Step]) -> Result<Project, ProjectError> {
    #[derive(Deserialize)]
    struct Head {
        schema: u64,
        #[serde(default)]
        next_id: u64,
    }
    let bad = |e: serde_json::Error| ProjectError::Damaged(e.to_string());
    let head: Head = serde_json::from_slice(bytes).map_err(|e| match e.classify() {
        serde_json::error::Category::Data => ProjectError::NotAProject(MANIFEST.into()),
        _ => bad(e),
    })?;
    let supported = oldest + steps.len() as u32;
    if head.schema > supported as u64 {
        return Err(ProjectError::Newer { found: head.schema, supported });
    }
    if head.schema < oldest as u64 {
        return Err(ProjectError::Damaged(format!("unknown format version {}", head.schema)));
    }
    // Ids count upwards from here for as long as the project is edited.
    if head.next_id > u64::MAX / 2 {
        return Err(ProjectError::Damaged("identifier counter out of range".into()));
    }
    if head.schema == supported as u64 {
        return serde_json::from_slice(bytes).map_err(bad);
    }
    let mut v: Value = serde_json::from_slice(bytes).map_err(bad)?;
    for schema in head.schema as u32..supported {
        v = steps[(schema - oldest) as usize](v)
            .map_err(|e| ProjectError::Damaged(format!("upgrading from format {schema}: {e}")))?;
        v["schema"] = (schema + 1).into();
    }
    serde_json::from_value(v).map_err(bad)
}

/// Check a parsed project and attach its audio.
fn finish(
    mut project: Project,
    fetch: impl FnMut(&str) -> Option<Result<SampleData, String>>,
) -> Result<Loaded, ProjectError> {
    project.validate().map_err(ProjectError::Damaged)?;
    let mut warnings = vec![];
    let tamed = tame(&mut project);
    if tamed > 0 {
        warnings.push(format!("{tamed} out-of-range settings were brought back into range."));
    }
    let missing = attach(&mut project.assets, fetch, &mut warnings)?;
    Ok(Loaded { project, warnings, missing })
}

/// Load the audio of every asset, noting those that have to do without.
pub fn attach(
    assets: &mut [Asset],
    mut fetch: impl FnMut(&str) -> Option<Result<SampleData, String>>,
    warnings: &mut Vec<String>,
) -> Result<Vec<AssetId>, ProjectError> {
    if let Some(a) = assets.iter().find(|a| !is_hash(&a.hash)) {
        return Err(ProjectError::UnsafePath(a.hash.chars().take(80).collect()));
    }
    let mut missing = vec![];
    let mut seen: HashMap<String, Option<Arc<SampleData>>> = HashMap::new();
    for a in assets {
        let data = seen.entry(a.hash.clone()).or_insert_with(|| match fetch(&a.hash) {
            Some(Ok(d)) => Some(Arc::new(d)),
            Some(Err(why)) => {
                warnings.push(format!("Sample \"{}\" {why}. Relink it to hear it again.", a.name));
                None
            }
            None => {
                warnings.push(format!("Sample \"{}\" is missing. Relink it to hear it again.", a.name));
                None
            }
        });
        a.data = data.clone();
        if a.data.is_none() {
            missing.push(a.id);
        }
    }
    Ok(missing)
}

/// Clamp the values `Project::validate` only checks for being finite. A gain
/// of 1e30 is finite too, but nobody should have to hear it.
pub fn tame(p: &mut Project) -> usize {
    let mut n = 0;
    let mut clamp = |v: &mut f32, s: &ParamSpec| {
        let ok = v.clamp(s.min, s.max);
        n += usize::from(ok != *v);
        *v = ok;
    };
    let buses = p.returns.iter_mut().chain([&mut p.master]).map(|b| &mut b.strip);
    for strip in buses.chain(p.tracks.iter_mut().map(|t| &mut t.strip)) {
        strip.iter_mut().zip(STRIP).for_each(|(v, s)| clamp(v, s));
    }
    for t in &mut p.tracks {
        let mut patterns = std::mem::take(&mut t.patterns);
        for q in &mut patterns {
            for l in q.notes.iter_mut().flat_map(|n| &mut n.locks) {
                if let Some(s) = t.spec(l.target) {
                    clamp(&mut l.value, s);
                }
            }
            for a in &mut q.automation {
                if let Some(s) = t.spec(a.target) {
                    a.points.iter_mut().for_each(|q| clamp(&mut q.value, s));
                }
            }
        }
        t.patterns = patterns;
    }
    let names = [&mut p.name, &mut p.genre].into_iter().chain(p.scenes.iter_mut().map(|s| &mut s.name));
    let tracks = p.tracks.iter_mut().flat_map(|t| {
        let lanes = t.instrument.lanes.iter_mut().map(|l| &mut l.name);
        [&mut t.name, &mut t.instrument.preset]
            .into_iter()
            .chain(lanes)
            .chain(t.patterns.iter_mut().map(|q| &mut q.name))
    });
    let assets = p.assets.iter_mut().map(|a| &mut a.name);
    for s in names.chain(tracks).chain(assets) {
        if let Some((i, _)) = s.char_indices().nth(MAX_NAME) {
            s.truncate(i);
            n += 1;
        }
    }
    n
}

/// Check that a project can be written and read back, and serialise it.
/// Returns the project with its asset hashes brought up to date.
fn prepare(p: &Project, pretty: bool) -> Result<(Cow<'_, Project>, Vec<u8>), ProjectError> {
    p.validate().map_err(ProjectError::Invalid)?;
    let mut p = Cow::Borrowed(p);
    let mut total = 0;
    for i in 0..p.assets.len() {
        let a = &p.assets[i];
        let Some(d) = &a.data else { continue };
        asset::check(d).map_err(|e| ProjectError::Invalid(format!("sample \"{}\" {e}", a.name)))?;
        total += (asset::HEADER + d.frames.len() * asset::FRAME) as u64;
        // Trusting a stale hash would make the sample unreadable later.
        let hash = asset::hash(d);
        if hash != a.hash {
            p.to_mut().assets[i].hash = hash;
        }
    }
    if total > MAX_AUDIO_BYTES {
        return Err(ProjectError::TooLarge(format!(
            "the project uses {} MB of samples and the limit is {} MB. Remove or shorten some",
            total >> 20,
            MAX_AUDIO_BYTES >> 20
        )));
    }
    let json = if pretty { serde_json::to_vec_pretty(&*p) } else { serde_json::to_vec(&*p) };
    let json = json.map_err(|e| ProjectError::Invalid(e.to_string()))?;
    if json.len() as u64 > MAX_MANIFEST_BYTES {
        return Err(ProjectError::TooLarge("the project has too many notes to be stored".into()));
    }
    // Never replace a good file by one that could not be opened again.
    parse_manifest(&json).map_err(|e| ProjectError::Invalid(e.to_string()))?;
    Ok((p, json))
}

/// Save as a single portable package. `path` keeps its previous contents
/// unless the new ones were written completely.
pub fn save(p: &Project, path: &Path) -> Result<(), ProjectError> {
    let (p, json) = prepare(p, false)?;
    let io = ProjectError::io("write", path);
    let bad = |e| match e {
        zip::result::ZipError::Io(e) => io(e),
        e => ProjectError::Invalid(e.to_string()),
    };
    write_atomic(path, |w| {
        let mut zip = ZipWriter::new(w);
        let plain = SimpleFileOptions::default().unix_permissions(0o644);
        zip.start_file(MANIFEST, plain.compression_method(CompressionMethod::Deflated)).map_err(bad)?;
        zip.write_all(&json).map_err(&io)?;
        let mut done = HashSet::new();
        for a in &p.assets {
            let Some(d) = a.data.as_ref().filter(|_| done.insert(&a.hash)) else { continue };
            zip.start_file(asset_path(&a.hash), plain.compression_method(CompressionMethod::Stored)).map_err(bad)?;
            asset::encode(d, |b| zip.write_all(b)).map_err(&io)?;
        }
        zip.finish().map_err(bad)?;
        Ok(())
    })
}

/// Save as a readable manifest with its samples in an `assets` folder beside it.
pub fn save_folder(p: &Project, manifest: &Path) -> Result<(), ProjectError> {
    let (p, mut json) = prepare(p, true)?;
    json.push(b'\n');
    write_beside(&p.assets, manifest)?;
    write_atomic(manifest, |w| w.write_all(&json).map_err(ProjectError::io("write", manifest)))
}

/// Write samples next to a bare manifest, skipping those already there.
pub fn write_beside(assets: &[Asset], manifest: &Path) -> Result<(), ProjectError> {
    let dir = manifest.with_file_name("assets");
    for a in assets {
        let Some(d) = &a.data else { continue };
        std::fs::create_dir_all(&dir).map_err(ProjectError::io("create", &dir))?;
        let path = dir.join(format!("{}.wav", a.hash));
        let mut any_size = u64::MAX;
        if !matches!(read_beside(manifest, &a.hash, &mut any_size), Some(Ok(_))) {
            write_atomic(&path, |w| asset::encode(d, |b| w.write_all(b)).map_err(ProjectError::io("write", &path)))?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A made-up format 0 that stored the tempo in BPM and had no swing.
    fn from_zero(mut v: Value) -> Result<Value, String> {
        let bpm = v["bpm"].as_f64().ok_or("no tempo")?;
        v["tempo"] = ((bpm * 1000.0).round() as u64).into();
        v["swing"] = serde_json::to_value(Swing::default()).map_err(|e| e.to_string())?;
        Ok(v)
    }

    #[test]
    fn old_manifests_are_migrated_step_by_step() {
        let mut p = Project::empty();
        p.tempo = Tempo::from_bpm(97.5);
        let mut v = serde_json::to_value(&p).unwrap();
        v["schema"] = 0.into();
        v["bpm"] = 97.5.into();
        for k in ["tempo", "swing"] {
            v.as_object_mut().unwrap().remove(k);
        }
        let old = serde_json::to_vec(&v).unwrap();
        p.schema = 1;
        assert_eq!(parse_with(&old, 0, &[from_zero]).unwrap(), p);
        assert!(matches!(parse_manifest(&old), Err(ProjectError::Damaged(_))), "no such version in real files");
        v.as_object_mut().unwrap().remove("bpm");
        let e = parse_with(&serde_json::to_vec(&v).unwrap(), 0, &[from_zero]).unwrap_err();
        assert!(e.to_string().contains("no tempo"));
    }

    /// Fixtures as the older versions of the program stored them.
    #[test]
    fn older_projects_open_unchanged() {
        let files: [&[u8]; 3] = [
            include_bytes!("../tests/projects/version-1.json"),
            include_bytes!("../tests/projects/version-2.json"),
            include_bytes!("../tests/projects/version-3.json"),
        ];
        assert_eq!(files.len() as u32, SCHEMA_VERSION - 1, "keep a file of each version");
        for (old, version) in files.into_iter().zip(1..) {
            let mut a: Value = serde_json::from_slice(old).unwrap();
            assert_eq!(a["schema"], version);
            let new = parse_manifest(old).unwrap();
            assert_eq!(new.schema, SCHEMA_VERSION);
            new.validate().unwrap();
            // Written back, it differs only in the version number.
            a["schema"] = SCHEMA_VERSION.into();
            let b: Value = serde_json::from_slice(&serde_json::to_vec(&new).unwrap()).unwrap();
            assert!(a == b, "version {version}");
        }
    }

    #[test]
    fn newer_manifests_are_refused_before_anything_else_is_read() {
        let e = parse_manifest(br#"{"schema": 7, "tracks": "something new"}"#).unwrap_err();
        assert!(matches!(e, ProjectError::Newer { found: 7, supported: SCHEMA_VERSION }), "{e}");
    }

    #[test]
    fn floats_survive_json_exactly() {
        let mut rng = Rng::new(9);
        for _ in 0..200_000 {
            let x = f32::from_bits(rng.next_u64() as u32);
            if x.is_finite() {
                let s = serde_json::to_string(&x).unwrap();
                assert_eq!(serde_json::from_str::<f32>(&s).unwrap().to_bits(), x.to_bits(), "{s}");
            }
        }
    }
}
