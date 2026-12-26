//! `fusio export` writes the same files every time, and says which.

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;
use std::process::{Command, Output};

use fusio_core::manifest::{Target, Underside, fingerprint};
use serde_json::{Value, json};
use tempfile::TempDir;

fn fusio(args: &[&str], folder: &Path) -> Output {
    Command::new(env!("CARGO_BIN_EXE_fusio"))
        .args(args)
        .current_dir(folder)
        .output()
        .expect("fusio runs")
}

fn json(out: &Output) -> Value {
    serde_json::from_slice(&out.stdout).expect("JSON on stdout")
}

/// A folder with the project `demo` in it.
fn project() -> TempDir {
    let folder = tempfile::tempdir().unwrap();
    let out = fusio(&["init", "demo", "--template", "tkl"], folder.path());
    assert_eq!(out.status.code(), Some(0));
    folder
}

fn files_in(folder: &Path) -> BTreeMap<String, Vec<u8>> {
    let entries = fs::read_dir(folder).unwrap().map(|entry| entry.unwrap());
    entries
        .map(|entry| {
            let name = entry.file_name().into_string().unwrap();
            (name, fs::read(entry.path()).unwrap())
        })
        .collect()
}

#[test]
fn it_writes_the_files_and_says_so() {
    let folder = project();
    let out = fusio(
        &["export", "demo", "-o", "new/build", "--json"],
        folder.path(),
    );
    assert_eq!(out.status.code(), Some(0));
    let written = files_in(&folder.path().join("new/build"));
    let report = json(&out);
    let size = |name: &str| json!({"file": name, "bytes": written[name].len()});
    assert_eq!(
        report,
        json!({
            "folder": "new/build",
            "name": "demo",
            "fingerprint": fingerprint(&folder.path().join("demo"), Target::Kits, Underside::Closed).unwrap(),
            "files": [size("legends.png"), size("caps.glb"), size("manifest.json")],
            "distinct_caps": 16,
            "legend_drawings": 100,
            "kit_sheet": {"caps": 104, "cameras": ["Base", "Numpad", "Overview"], "probes": 104},
            "placements": [],
        })
    );
    assert_eq!(written.len(), 3);
    let manifest: Value = serde_json::from_slice(&written["manifest.json"]).unwrap();
    assert_eq!(manifest["fingerprint"], report["fingerprint"]);

    let out = fusio(&["export", "demo", "-o", "again"], folder.path());
    let text = String::from_utf8(out.stdout).unwrap();
    let print = report["fingerprint"].as_str().unwrap();
    for part in [
        "104 caps",
        "16 different caps",
        "caps.glb",
        "Overview",
        print,
    ] {
        assert!(text.contains(part), "{text}");
    }
}

#[test]
fn the_same_project_gives_the_same_files() {
    let folder = project();
    let run = |project: &str, target: &str, out: &str| {
        let done = fusio(
            &["export", project, "--target", target, "-o", out],
            folder.path(),
        );
        assert_eq!(done.status.code(), Some(0));
        files_in(&folder.path().join(out))
    };
    let first = run("demo", "kits", "a");
    assert_eq!(run("demo", "kits", "a"), first, "over the last one");
    assert_eq!(run("demo", "all", "b"), first, "without placements");
    assert_eq!(run("demo/keyset.json", "kits", "c"), first);
    fs::rename(folder.path().join("demo"), folder.path().join("moved")).unwrap();
    assert_eq!(run("moved", "kits", "d"), first);
}

#[test]
fn it_touches_nothing_else_in_the_folder() {
    let folder = project();
    let build = folder.path().join("build");
    fs::create_dir(&build).unwrap();
    // Of an export that had more in it, and of a renderer.
    for name in ["case_desk.glb", "layout_desk.glb", "demo.blend"] {
        fs::write(build.join(name), name).unwrap();
    }
    fs::write(build.join("legends.png"), "old").unwrap();
    let out = fusio(&["export", "demo", "-o", "build"], folder.path());
    assert_eq!(out.status.code(), Some(0));
    let files = files_in(&build);
    for name in ["case_desk.glb", "layout_desk.glb", "demo.blend"] {
        assert_eq!(files[name], name.as_bytes());
    }
    assert!(files["legends.png"].starts_with(b"\x89PNG"));
    let manifest = String::from_utf8(files["manifest.json"].clone()).unwrap();
    assert!(!manifest.contains("desk"));
}

#[test]
fn a_project_with_problems_is_not_exported() {
    let folder = project();
    let kit = folder.path().join("demo/kits/base.json");
    let text = fs::read_to_string(&kit).unwrap();
    fs::write(&kit, text.replace("\"accent\"", "\"accnt\"")).unwrap();
    let out = fusio(&["export", "demo", "-o", "build", "--json"], folder.path());
    assert_eq!(out.status.code(), Some(2));
    let errors = json(&out)["errors"].clone();
    assert!(
        errors.as_array().unwrap().len() > 1,
        "all of them: {errors}"
    );
    assert_eq!(errors[0]["code"], "unknown-style");
    assert!(!folder.path().join("build").exists());

    let out = fusio(
        &["export", "nowhere", "-o", "build", "--json"],
        folder.path(),
    );
    assert_eq!(out.status.code(), Some(2));
    assert_eq!(json(&out)["errors"][0]["code"], "missing-file");
}

#[test]
fn it_exports_placements() {
    let folder = tempfile::tempdir().unwrap();
    let out = fusio(&["init", "demo", "--template", "minimal"], folder.path());
    assert_eq!(out.status.code(), Some(0));
    let export = |target: &str| {
        let args = ["export", "demo", "--target", target, "-o", target, "--json"];
        fusio(&args, folder.path())
    };
    let out = export("layout");
    assert_eq!(out.status.code(), Some(2), "there is none yet");
    assert_eq!(json(&out)["errors"][0]["code"], "no-placements");
    assert!(!folder.path().join("layout").exists());

    let file = folder.path().join("demo/keyset.json");
    let mut keyset: Value = serde_json::from_slice(&fs::read(&file).unwrap()).unwrap();
    keyset["placements"] = json!({"desk": {"layout": "example:hhkb-7u", "kits": ["base"]}});
    fs::write(&file, keyset.to_string()).unwrap();
    let placed = json!([{"name": "desk", "layout": "HHKB 7u", "caps": 60, "made_up": 0}]);
    let mut prints = Vec::new();
    for (target, caps, placements) in [
        ("kits", json!(60), json!([])),
        ("layout", Value::Null, placed.clone()),
        ("all", json!(60), placed),
    ] {
        let out = export(target);
        assert_eq!(out.status.code(), Some(0), "{target}");
        let report = json(&out);
        assert_eq!(report["kit_sheet"]["caps"], caps, "{target}");
        assert_eq!(report["placements"], placements, "{target}");
        let written = files_in(&folder.path().join(target));
        for name in ["case_desk.glb", "layout_desk.glb"] {
            assert_eq!(written.contains_key(name), target != "kits");
        }
        assert_eq!(written.len(), report["files"].as_array().unwrap().len());
        prints.push(report["fingerprint"].clone());
    }
    assert!(prints[0] != prints[1] && prints[1] != prints[2] && prints[0] != prints[2]);

    let out = fusio(&["export", "demo", "-o", "text"], folder.path());
    let text = String::from_utf8(out.stdout).unwrap();
    assert!(
        text.contains("Placement desk: 60 caps on HHKB 7u\n"),
        "{text}"
    );
}

#[test]
fn caps_can_have_their_undersides() {
    let folder = project();
    let run = |out: &str, more: &[&str]| {
        let args = [&["export", "demo", "-o", out, "--json"], more].concat();
        let done = fusio(&args, folder.path());
        assert_eq!(done.status.code(), Some(0));
        (json(&done), files_in(&folder.path().join(out)))
    };
    let (solid, plain) = run("plain", &[]);
    let (hollow, files) = run("hollow", &["--underside"]);
    assert_ne!(solid["fingerprint"], hollow["fingerprint"]);
    assert_eq!(solid["distinct_caps"], hollow["distinct_caps"]);
    assert_ne!(plain["caps.glb"], files["caps.glb"]);
    let insides = |files: &BTreeMap<String, Vec<u8>>| {
        let manifest: Value = serde_json::from_slice(&files["manifest.json"]).unwrap();
        let caps = manifest["kit_sheet"]["caps"].as_array().unwrap().clone();
        caps.iter()
            .filter(|cap| cap.get("underside_uv").is_some())
            .count()
    };
    assert_eq!(insides(&plain), 0);
    assert!(insides(&files) > 90);
}
