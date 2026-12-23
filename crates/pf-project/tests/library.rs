//! User presets and reusable patterns.
mod common;
use common::*;
use pf_model::*;
use pf_project::*;
use std::fs;

#[test]
fn presets_round_trip_by_kind() {
    let d = Dir::new("presets");
    let user = UserDir(d.0.clone());
    assert!(user.list_presets(InstrumentKind::Bass).is_empty());
    let mut i = Instrument::new(InstrumentKind::Bass);
    i.set_param(synth::CUTOFF as u16, 432.1);
    let path = user.save_preset("Rubber / Bass", &i, &[]).unwrap();
    user.save_preset("another", &i, &[]).unwrap();
    user.save_preset("another", &Instrument::new(InstrumentKind::Poly), &[]).unwrap();
    fs::write(path.with_file_name("junk.json"), "{").unwrap();
    let list = user.list_presets(InstrumentKind::Bass);
    assert_eq!(list.iter().map(|e| &*e.name).collect::<Vec<_>>(), ["another", "Rubber / Bass"]);
    assert_eq!(list[1].path, path);
    let mut p = Project::empty();
    let got = load_preset(&path).unwrap().install(&mut p).unwrap();
    assert_eq!(got, Instrument { preset: "Rubber / Bass".into(), ..i.clone() });
    // Saving under the same name replaces the preset.
    i.set_param(synth::CUTOFF as u16, 99.0);
    assert_eq!(user.save_preset("Rubber / Bass", &i, &[]).unwrap(), path);
    assert_eq!(load_preset(&path).unwrap().install(&mut p).unwrap().params, i.params);
}

#[test]
fn presets_carry_their_samples() {
    let d = Dir::new("sample-presets");
    let user = UserDir(d.0.clone());
    let p = full();
    for t in [0, 3] {
        let i = &p.tracks[t].instrument;
        assert!(matches!(user.save_preset("kit", i, &[]), Err(ProjectError::NeedsSample(_))));
        let path = user.save_preset("kit", i, &p.assets).unwrap();
        let preset = load_preset(&path).unwrap();
        assert!(preset.warnings.is_empty());
        let mut q = Project::empty();
        q.fresh();
        for _ in 0..2 {
            let i = preset.install(&mut q).unwrap();
            assert_eq!(q.assets.len(), 1, "installing twice reuses the sample");
            let id = i.assets().next().unwrap();
            let original = p.asset(p.tracks[t].instrument.assets().next().unwrap()).unwrap();
            assert_eq!(q.asset(id).unwrap().data, original.data);
            q.add_track("t", i).unwrap();
            q.validate().unwrap();
        }
        fs::remove_dir_all(path.with_file_name("assets")).unwrap();
        assert!(load_preset(&path).unwrap().warnings[0].contains("missing"));
    }
}

#[test]
fn broken_presets_are_refused() {
    let d = Dir::new("bad-presets");
    let user = UserDir(d.0.clone());
    let p = full();
    let path = user.save_preset("kit", &p.tracks[0].instrument, &p.assets).unwrap();
    let good: serde_json::Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    type Edit = fn(&mut serde_json::Value);
    let bad: [(&str, Edit); 6] = [
        ("newer", |v| v["version"] = 9.into()),
        ("not a Pulsefern", |v| v["format"] = "pulsefern-pattern".into()),
        ("damaged", |v| v["samples"] = serde_json::json!([])),
        ("damaged", |v| v["instrument"]["lanes"] = serde_json::json!([])),
        ("damaged", |v| v["instrument"]["kind"] = "Harp".into()),
        ("unsafe", |v| v["samples"][0]["hash"] = "../../secret".into()),
    ];
    for (why, f) in bad {
        let mut v = good.clone();
        f(&mut v);
        fs::write(&path, v.to_string()).unwrap();
        let e = load_preset(&path).unwrap_err().to_string();
        assert!(e.contains(why), "{e}");
    }
}

#[test]
fn patterns_move_between_projects_with_fresh_ids() {
    let d = Dir::new("patterns");
    let user = UserDir(d.0.clone());
    let p = full();
    let (bass, poly) = (&p.tracks[1], &p.tracks[2]);
    let src = &bass.patterns[0];
    let path = user.save_pattern("Riff", bass, src.id).unwrap();
    assert_eq!(user.list_patterns(), [LibraryEntry { name: "Riff".into(), path: path.clone() }]);

    let mut q = p.clone();
    let got = import_pattern(&path, &mut q, bass.id).unwrap();
    assert_eq!(got.dropped, 0);
    q.validate().unwrap();
    let new = q.track(bass.id).unwrap().pattern(got.id).unwrap();
    assert_eq!((&*new.name, new.steps, &new.automation), ("Riff", src.steps, &src.automation));
    let bare = |p: &Pattern| p.notes.iter().map(|n| Note { id: NoteId(0), ..n.clone() }).collect::<Vec<_>>();
    assert_eq!(bare(new), bare(src));
    assert!(new.notes.iter().all(|n| src.note(n.id).is_none()));
    assert_eq!(q.track(bass.id).unwrap().patterns.len(), 3);

    // The poly track shares the synth parameters but has other effects.
    let got = import_pattern(&path, &mut q, poly.id).unwrap();
    assert_eq!(got.dropped, src.notes.len());
    // The sampler has neither in common; only the pan automation fits.
    let got = import_pattern(&path, &mut q, p.tracks[3].id).unwrap();
    assert_eq!(got.dropped, src.notes.len() * 2);

    let before = q.clone();
    let e = import_pattern(&path, &mut q, p.tracks[0].id).unwrap_err();
    assert!(e.to_string().contains("melodic pattern"), "{e}");
    let mut v: serde_json::Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    v["pattern"]["notes"][0]["vel"] = 0.into();
    fs::write(&path, v.to_string()).unwrap();
    assert!(import_pattern(&path, &mut q, bass.id).unwrap_err().to_string().contains("damaged"));
    assert_eq!(q, before, "a failed import must not change the project");

    export_pattern(bass, src.id, &d.at("own name.json")).unwrap();
    import_pattern(&d.at("own name.json"), &mut q, bass.id).unwrap();
    assert_eq!(q.track(bass.id).unwrap().patterns.last().unwrap().name, src.name);
}
