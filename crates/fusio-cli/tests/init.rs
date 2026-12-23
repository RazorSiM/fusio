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
    for (template, kits, keys) in [("minimal", 1, 60), ("tkl", 2, 104)] {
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
