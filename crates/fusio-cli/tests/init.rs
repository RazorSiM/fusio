//! `fusio init` makes a project that is valid, and never writes over anything.

use std::fs;
use std::path::Path;
use std::process::{Command, Output};

use serde_json::Value;

fn fusio(args: &[&str], path: &Path) -> Output {
    Command::new(env!("CARGO_BIN_EXE_fusio"))
        .args(args)
        .arg(path)
        .output()
        .expect("fusio runs")
}

fn json(out: &Output) -> Value {
    serde_json::from_slice(&out.stdout).expect("JSON on stdout")
}

#[test]
fn every_template_is_a_valid_project() {
    for (template, kits, keys) in [("minimal", 1, 60), ("tkl", 2, 146), ("complete", 7, 285)] {
        let parent = tempfile::tempdir().unwrap();
        let folder = parent.path().join("my-keyset");
        let out = fusio(&["init", "--template", template, "--json"], &folder);
        assert_eq!(out.status.code(), Some(0));
        let report = json(&out);
        assert_eq!(report["name"], "my-keyset");
        assert_eq!(report["files"].as_array().unwrap().len(), kits + 1);

        let out = fusio(&["validate", "--json"], &folder);
        assert_eq!(out.status.code(), Some(0));
        let report = json(&out);
        assert_eq!(report["kits"].as_array().unwrap().len(), kits);
        assert_eq!(report["keys"], keys);
    }
}

/// The setting is in the keyset, and the kits have the caps for it.
#[test]
fn the_row_at_the_bottom_can_be_chosen() {
    let parent = tempfile::tempdir().unwrap();
    let read = |file: &Path| -> Value {
        serde_json::from_str(&fs::read_to_string(file).unwrap()).unwrap()
    };
    let space = |kit: &Value| {
        let keys = kit["keys"].as_array().unwrap();
        let space = keys.iter().find(|key| key["legend"] == "Space");
        space.unwrap()["row"].clone()
    };
    let cases: [(&str, &[&str], Value, &str); 3] = [
        ("usual", &[], Value::Null, "R3"),
        ("same", &["--bottom-row", "R3"], Value::Null, "R3"),
        ("own", &["--bottom-row", "r4"], "R4".into(), "R4"),
    ];
    for (name, more, setting, row) in cases {
        let folder = parent.path().join(name);
        let args = |command: &[&'static str]| [command, &["--profile", "sa"], more].concat();
        assert_eq!(fusio(&args(&["init"]), &folder).status.code(), Some(0));
        assert_eq!(read(&folder.join("keyset.json"))["bottom_row"], setting);
        assert_eq!(space(&read(&folder.join("kits/base.json"))), row, "{name}");

        let kit = folder.join("kits/more.json");
        let args = args(&["kit", "scaffold", "hhkb"]);
        let out = fusio(&[&args[..], &["--out"]].concat(), &kit);
        assert_eq!(out.status.code(), Some(0));
        assert_eq!(space(&read(&kit)), row, "{name}");

        // Neither the bottom row nor any other is of another seat.
        let out = fusio(
            &["coverage", "--layout", "example:hhkb-7u", "--json"],
            &folder,
        );
        assert_eq!(json(&out)["reports"][0]["totals"]["wrong_row"], 0, "{name}");
    }
    let folder = parent.path().join("none");
    let out = fusio(
        &["init", "--profile", "sa", "--bottom-row", "R5", "--json"],
        &folder,
    );
    assert_eq!(out.status.code(), Some(2));
    assert_eq!(json(&out)["errors"][0]["code"], "row-not-in-profile");
    assert!(!folder.exists());
}

#[test]
fn it_says_what_to_do_next() {
    let parent = tempfile::tempdir().unwrap();
    let folder = parent.path().join("new");
    let out = fusio(&["init"], &folder);
    let text = String::from_utf8(out.stdout).unwrap();
    let next = format!("fusio validate {}", folder.display());
    assert!(text.contains(&next), "{text}");
}

#[test]
fn a_project_that_is_there_is_left_alone() {
    let folder = tempfile::tempdir().unwrap();
    fs::create_dir(folder.path().join("kits")).unwrap();
    let mine = folder.path().join("kits/base.json");
    fs::write(&mine, "mine").unwrap();
    let out = fusio(&["init", "--json"], folder.path());
    assert_eq!(out.status.code(), Some(2));
    let errors = &json(&out)["errors"];
    assert_eq!(errors.as_array().unwrap().len(), 1);
    assert_eq!(errors[0]["code"], "file-exists");
    assert_eq!(errors[0]["file"], mine.display().to_string());
    assert_eq!(fs::read_to_string(&mine).unwrap(), "mine");
    // Not half a project either.
    assert!(!folder.path().join("keyset.json").exists());
}

#[test]
fn complete_template_with_overlapping_or_redundant_iso_stays_valid() {
    for (template, iso, expected_kits, expect_iso_file) in [
        ("complete", "iso", 7, true),
        ("complete", "iso-addon", 7, true),
        ("complete", "de", 8, true),
        ("tkl", "iso", 3, true),
    ] {
        let parent = tempfile::tempdir().unwrap();
        let folder = parent.path().join("proj");
        let out = fusio(
            &["init", "--template", template, "--iso", iso, "--json"],
            &folder,
        );
        assert_eq!(
            out.status.code(),
            Some(0),
            "template={template} iso={iso} stdout={} stderr={}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr),
        );
        let report = json(&out);
        let files: Vec<&str> = report["files"]
            .as_array()
            .unwrap()
            .iter()
            .map(|v| v.as_str().unwrap())
            .collect();
        assert_eq!(
            files.contains(&"kits/iso.json"),
            expect_iso_file,
            "{template} {iso}: {files:?}"
        );
        if iso == "iso-addon" {
            assert!(
                !folder.join("kits/iso-addon.json").exists(),
                "0-key kits/iso-addon.json must not be emitted"
            );
        }

        let validated = fusio(&["validate", "--json"], &folder);
        assert_eq!(
            validated.status.code(),
            Some(0),
            "validate failed for template={template} iso={iso}: {}",
            String::from_utf8_lossy(&validated.stdout),
        );
        assert_eq!(
            json(&validated)["kits"].as_array().unwrap().len(),
            expected_kits,
            "{template} {iso}"
        );
    }
}
