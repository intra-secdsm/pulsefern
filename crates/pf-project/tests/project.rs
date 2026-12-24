//! T10: persistence, recovery, and refusal of broken or hostile files.
mod common;
use common::*;
use pf_engine::{Engine, RenderOptions, render};
use pf_model::*;
use pf_project::*;
use std::fs;
use std::io::{Cursor, Write};
use std::path::Path;
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipWriter};

fn sound(p: &Project) -> Vec<[f32; 2]> {
    render(p, &RenderOptions { tail_seconds: 0.5, ..Default::default() }, |_| true).unwrap().frames
}

fn package(entries: &[(&str, &[u8])]) -> Vec<u8> {
    let mut z = ZipWriter::new(Cursor::new(vec![]));
    for (name, data) in entries {
        let method = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
        z.start_file(*name, method).unwrap();
        z.write_all(data).unwrap();
    }
    z.finish().unwrap().into_inner()
}

fn load_bytes(dir: &Dir, bytes: &[u8]) -> Result<Loaded, ProjectError> {
    let path = dir.at("input.pulsefern");
    fs::write(&path, bytes).unwrap();
    load(&path)
}

fn refused(r: Result<Loaded, ProjectError>, needle: &str) {
    let e = r.err().expect("must be refused").to_string();
    assert!(e.contains(needle), "{e}");
}

#[test]
fn a_full_project_survives_packages_and_folders() {
    let d = Dir::new("round-trip");
    let p = full();
    let before = sound(&p);
    assert!(before.iter().any(|f| f[0].abs() > 0.01));
    let (zip, json) = (d.at("song.pulsefern"), d.at("folder.json"));
    save(&p, &zip).unwrap();
    save_folder(&p, &json).unwrap();
    for path in [&zip, &json] {
        let l = load(path).unwrap();
        assert_eq!(l.warnings, [""; 0]);
        assert!(l.missing.is_empty());
        assert_eq!(l.project, p);
        assert_eq!(serde_json::to_value(&l.project).unwrap(), serde_json::to_value(&p).unwrap());
        assert!(sound(&l.project) == before, "render differs after reloading");
    }
    let first = fs::read(&zip).unwrap();
    save(&load(&zip).unwrap().project, &zip).unwrap();
    assert!(fs::read(&zip).unwrap() == first, "saving again must not change the file");
    // The package is self-contained: it still opens after being moved alone.
    let moved = d.at("elsewhere");
    fs::create_dir(&moved).unwrap();
    fs::rename(&zip, moved.join("renamed.zip")).unwrap();
    assert_eq!(load(&moved.join("renamed.zip")).unwrap().project, p);
}

#[test]
fn stored_samples_are_named_by_their_checksum_and_shared() {
    let d = Dir::new("checksum");
    let mut p = full();
    let twin = Asset { id: AssetId(p.fresh()), ..p.assets[0].clone() };
    p.assets.push(twin);
    save_folder(&p, &d.at("a.json")).unwrap();
    let files: Vec<_> = fs::read_dir(d.at("assets")).unwrap().map(|e| e.unwrap().path()).collect();
    assert_eq!(files.len(), 2);
    for f in files {
        assert_eq!(sha256_hex(&fs::read(&f).unwrap()), f.file_stem().unwrap().to_str().unwrap());
        // Any audio program can read them, including our own importer.
        let a = import_sample(&f).unwrap();
        assert!(p.assets.iter().any(|b| b.data == a.data));
    }
    save(&p, &d.at("a.pulsefern")).unwrap();
    let q = load(&d.at("a.pulsefern")).unwrap().project;
    assert_eq!(q, p);
}

#[test]
fn a_stale_hash_is_corrected_when_saving() {
    let d = Dir::new("stale-hash");
    let mut p = full();
    p.assets[0].hash = "0".repeat(64);
    save(&p, &d.at("a")).unwrap();
    let l = load(&d.at("a")).unwrap();
    assert!(l.missing.is_empty());
    assert_eq!(l.project.assets[0].data, p.assets[0].data);
}

#[test]
fn missing_and_altered_samples_leave_the_rest_usable() {
    let d = Dir::new("missing");
    let p = full();
    let path = d.at("a.json");
    save_folder(&p, &path).unwrap();
    let file = |i: usize| d.at("assets").join(format!("{}.wav", p.assets[i].hash));
    fs::remove_file(file(0)).unwrap();
    let mut bytes = fs::read(file(1)).unwrap();
    bytes[1000] ^= 1;
    fs::write(file(1), &bytes).unwrap();
    let l = load(&path).unwrap();
    assert_eq!(l.missing, [p.assets[0].id, p.assets[1].id]);
    assert!(l.warnings[0].contains("\"hit 0\" is missing") && l.warnings[1].contains("\"hit 1\" has been altered"));
    sound(&l.project);
    // Saving and reopening keeps the references, so relinking stays possible.
    save(&l.project, &d.at("b")).unwrap();
    assert_eq!(load(&d.at("b")).unwrap().missing, l.missing);

    bytes[1000] ^= 1;
    let longer = [&bytes[..], b"\0"].concat();
    for (file_now, why) in [(&bytes[..30], "ends too early"), (&bytes[..5_000], "ends too early"), (&longer, "altered")]
    {
        fs::write(file(1), file_now).unwrap();
        assert!(load(&path).unwrap().warnings[1].contains(why));
    }
}

#[test]
fn files_of_other_kinds_are_refused_politely() {
    let d = Dir::new("foreign");
    refused(load(&d.at("nothing")), "does not exist");
    refused(load(&d.0), "not a Pulsefern file");
    for other in [&b""[..], b"hello", b"{\"name\": \"other\"}", b"\x89PNG\r\n\x1a\n", b"[1,2]", b"{} "] {
        refused(load_bytes(&d, other), "\"input.pulsefern\" is not a Pulsefern file");
    }
    refused(load_bytes(&d, &package(&[("word/document.xml", b"x")])), "not a Pulsefern file");
    refused(load_bytes(&d, b"{\"schema\": 1, "), "damaged");
    let next = format!("{{\"schema\": {}, \"new\": []}}", SCHEMA_VERSION + 1);
    refused(load_bytes(&d, &package(&[("manifest.json", next.as_bytes())])), "newer version");
    let deep = "[".repeat(1 << 20);
    refused(load_bytes(&d, format!("{{\"schema\": 1, \"x\": {deep}").as_bytes()), "damaged");
}

fn manifest(edit: impl FnOnce(&mut serde_json::Value)) -> Vec<u8> {
    let mut v = serde_json::to_value(full()).unwrap();
    edit(&mut v);
    serde_json::to_vec(&v).unwrap()
}

#[test]
fn paths_that_leave_the_package_are_refused() {
    let d = Dir::new("traversal");
    let good = manifest(|_| ());
    for name in ["../evil", "assets/../../evil", "/etc/passwd", "C:\\evil", "assets\\..\\evil", "\\\\host\\x"] {
        // The archive writer normalises names, so plant the bad one afterwards.
        let stand_in = "#".repeat(name.len());
        let mut z = package(&[("manifest.json", &good), (&stand_in, b"x")]);
        let places: Vec<_> = (0..z.len() - name.len()).filter(|i| z[*i..].starts_with(stand_in.as_bytes())).collect();
        assert_eq!(places.len(), 2, "local header and directory");
        for i in places {
            z[i..i + name.len()].copy_from_slice(name.as_bytes());
        }
        refused(load_bytes(&d, &z), "unsafe location");
    }
    for hash in ["../../../../etc/passwd", "", "A", &"A".repeat(64), &format!("../{}", "0".repeat(61))] {
        refused(load_bytes(&d, &manifest(|v| v["assets"][0]["hash"] = (*hash).into())), "unsafe location");
    }
}

#[test]
fn oversized_files_are_refused_while_reading() {
    let d = Dir::new("oversized");
    let path = d.at("huge");
    fs::File::create(&path).unwrap().set_len(MAX_FILE_BYTES + 1).unwrap();
    refused(load(&path), "Too large");
    assert!(import_sample(&path).unwrap_err().to_string().contains("Too large"));

    // 65 MB of blanks shrink to almost nothing; the declared size is not used.
    let mut z = package(&[("manifest.json", &vec![b' '; MAX_MANIFEST_BYTES as usize + 1])]);
    assert!(z.len() < 1 << 20);
    refused(load_bytes(&d, &z), "Too large");
    let real = (MAX_MANIFEST_BYTES as u32 + 1).to_le_bytes();
    for i in 0..z.len() - 4 {
        if z[i..].starts_with(&real) {
            z[i..i + 4].copy_from_slice(&100u32.to_le_bytes());
        }
    }
    assert!(load_bytes(&d, &z).is_err());

    let many: Vec<String> = (0..600).map(|i| format!("f{i}")).collect();
    let many: Vec<(&str, &[u8])> = many.iter().map(|n| (n.as_str(), &b""[..])).collect();
    refused(load_bytes(&d, &package(&many)), "600 files");

    // An end record claiming four billion entries through ZIP64.
    let mut z = package(&[("manifest.json", b"{}")]);
    let end = z.split_off(z.len() - 22);
    z.extend(b"PK\x06\x07\0\0\0\0\0\0\0\0\0\0\0\0\x01\0\0\0");
    z.extend(end);
    refused(load_bytes(&d, &z), "ZIP64");
}

#[test]
fn a_sample_bomb_is_left_out() {
    let d = Dir::new("bomb");
    let silence = SampleData { rate: 48_000, frames: vec![[0.0; 2]; 12_000_000] };
    let mut p = Project::empty();
    let id = AssetId(p.fresh());
    p.assets.push(Asset { id, ..make_asset("bomb", "", silence) });
    save_folder(&p, &d.at("a.json")).unwrap();
    let name = format!("assets/{}.wav", p.assets[0].hash);
    let z = package(&[("manifest.json", &fs::read(d.at("a.json")).unwrap()), (&name, &fs::read(d.at(&name)).unwrap())]);
    assert!(z.len() < 200_000);
    let l = load_bytes(&d, &z).unwrap();
    assert_eq!(l.missing, [id]);
    assert!(l.warnings[0].contains("does not fit"), "{}", l.warnings[0]);
}

#[test]
fn inconsistent_projects_are_neither_loaded_nor_saved() {
    let d = Dir::new("inconsistent");
    let bad: [fn(&mut serde_json::Value); 7] = [
        |v| v["next_id"] = 3.into(),
        |v| v["next_id"] = u64::MAX.into(),
        |v| v["tracks"][0]["patterns"][0]["steps"] = 0.into(),
        |v| v["tracks"][3]["instrument"]["sample"] = 9999.into(),
        |v| v["master"]["strip"] = serde_json::json!([0.0]),
        |v| v["master"]["strip"][0] = 1e39.into(),
        |v| v["tracks"][1]["color"] = "red".into(),
    ];
    for f in bad {
        refused(load_bytes(&d, &manifest(f)), "damaged");
    }
    let mut p = full();
    let path = d.at("keep");
    save(&p, &path).unwrap();
    let good = fs::read(&path).unwrap();
    p.tracks[0].strip[0] = f32::NAN;
    assert!(matches!(save(&p, &path), Err(ProjectError::Invalid(_))));
    p.tracks[0].strip[0] = 0.0;
    p.tracks[1].instrument.params[4] = f32::NAN;
    assert!(matches!(save(&p, &path), Err(ProjectError::Invalid(_))));
    assert!(fs::read(&path).unwrap() == good, "a refused save must keep the old file");
}

#[test]
fn absurd_values_are_tamed() {
    let d = Dir::new("tame");
    let l = load_bytes(
        &d,
        &manifest(|v| {
            v["master"]["strip"][0] = 1e30.into();
            v["tracks"][1]["patterns"][0]["notes"][0]["locks"][0]["value"] = (-1e30).into();
            v["tracks"][1]["patterns"][0]["automation"][0]["points"][1]["value"] = 50.into();
            v["tracks"][2]["name"] = "x".repeat(10_000).into();
        }),
    )
    .unwrap();
    assert!(l.warnings[0].starts_with("4 out-of-range"), "{}", l.warnings[0]);
    let p = l.project;
    assert_eq!(p.master.strip[0], STRIP[0].max);
    let q = &p.tracks[1].patterns[0];
    assert_eq!((q.notes[0].locks[0].value, q.automation[0].points[1].value), (0.0, 1.0));
    assert_eq!(p.tracks[2].name.len(), 256);
}

/// Anything may be refused, but nothing may panic, and whatever is accepted
/// must also play.
#[test]
fn random_damage_never_panics() {
    let d = Dir::new("damage");
    let p = full();
    save(&p, &d.at("a")).unwrap();
    let zip = fs::read(d.at("a")).unwrap();
    let json = manifest(|v| v["assets"] = serde_json::json!([]));
    let json = String::from_utf8(json).unwrap().replace(&format!("\"sample\":{}", p.assets[0].id.0), "\"sample\":null");
    let json = json.replace(&format!("\"sample\":{}", p.assets[1].id.0), "\"sample\":null").into_bytes();
    assert!(load_bytes(&d, &json).is_ok());
    let mut rng = Rng::new(3);
    let mut accepted = 0;
    for i in 0..600 {
        let mut b = if i % 5 == 0 { zip.clone() } else { json.clone() };
        if i % 7 == 0 {
            b.truncate(rng.below(b.len()));
        }
        for _ in 0..=rng.below(2) {
            // Mostly digits: those reach past the parser into the numbers.
            let digits: Vec<usize> = (0..b.len()).filter(|i| i % 5 > 0 && b[*i].is_ascii_digit()).collect();
            if i % 5 != 0 && !digits.is_empty() {
                b[digits[rng.below(digits.len())]] = b'0' + rng.below(10) as u8;
            } else if !b.is_empty() {
                let at = if i % 2 == 0 { b.len() - 1 - rng.below(b.len().min(400)) } else { rng.below(b.len()) };
                b[at] = rng.next_u64() as u8;
            }
        }
        if let Ok(l) = load_bytes(&d, &b) {
            accepted += 1;
            l.project.validate().unwrap();
            let (mut e, _r) = Engine::new(&l.project, 48_000);
            e.handle(pf_engine::Command::Play { tick: 0, count_in: 0 });
            let mut out = [0.0; 1024];
            for _ in 0..8 {
                e.process(&mut out);
            }
            assert!(out.iter().all(|x| x.is_finite()));
        }
    }
    assert!(accepted > 100, "only {accepted} inputs got past the parser");
}

#[test]
fn autosave_never_touches_the_real_file() {
    let d = Dir::new("autosave");
    let user = UserDir(d.at("user"));
    assert_eq!(user.pending_recovery(), None);
    user.clear_recovery();
    let song = d.at("song.pulsefern");
    let mut p = full();
    save(&p, &song).unwrap();
    let saved = fs::read(&song).unwrap();
    p.name = "unsaved work".into();
    let copy = user.autosave(&p).unwrap();
    // A crash in the middle of the next autosave leaves only a stray file.
    fs::write(copy.with_file_name(".autosave.pulsefern.1-0.tmp"), &saved[..500]).unwrap();
    assert_eq!(user.pending_recovery().as_deref(), Some(&*copy));
    assert_eq!(load(&copy).unwrap().project, p);
    assert!(fs::read(&song).unwrap() == saved);
    user.clear_recovery();
    assert_eq!(user.pending_recovery(), None);
}

#[cfg(unix)]
#[test]
fn saving_through_a_link_keeps_the_link() {
    let d = Dir::new("link");
    let (real, link) = (d.at("real"), d.at("link"));
    save(&Project::empty(), &real).unwrap();
    std::os::unix::fs::symlink(&real, &link).unwrap();
    let p = full();
    save(&p, &link).unwrap();
    assert!(fs::symlink_metadata(&link).unwrap().is_symlink());
    assert_eq!(load(&real).unwrap().project, p);
    assert!(save(&p, Path::new("/nonexistent/dir/x")).unwrap_err().to_string().contains("does not exist"));
}
