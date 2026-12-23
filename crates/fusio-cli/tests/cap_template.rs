//! `fusio cap template` writes a file to draw in, and never over one that is there.

use std::fs;
use std::path::Path;
use std::process::{Command, Output};

use serde_json::{Value, json};

fn template(spec: &str, out: &Path, more: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_fusio"))
        .args(["cap", "template", spec, "-o"])
        .arg(out)
        .args(more)
        .output()
        .expect("fusio runs")
}

fn json(out: &Output) -> Value {
    serde_json::from_slice(&out.stdout).expect("JSON on stdout")
}

#[test]
fn it_writes_the_printed_top_and_says_its_size() {
    let folder = tempfile::tempdir().unwrap();
    let file = folder.path().join("enter.svg");
    let out = template("CHE r3 1.5x2u ISO", &file, &["--json"]);
    assert_eq!(out.status.code(), Some(0));
    let svg = fs::read_to_string(&file).unwrap();
    let report = json(&out);
    assert_eq!(report["file"], json!(file));
    assert_eq!(report["cap"], "cherry R3 1.5x2u iso");
    for (size, side) in report["top_size_mm"]
        .as_array()
        .unwrap()
        .iter()
        .zip(["width", "height"])
    {
        let written = format!(r#"{side}="{:.4}mm""#, size.as_f64().unwrap());
        assert!(svg.contains(&written), "{written}");
    }

    let out = template("cherry R3 1u bar", &folder.path().join("f.svg"), &[]);
    let text = String::from_utf8(out.stdout).unwrap();
    assert!(text.contains("cherry R3 1u bar, 11.4"), "{text}");
}

#[test]
fn a_file_that_is_there_is_left_alone() {
    let folder = tempfile::tempdir().unwrap();
    let file = folder.path().join("mine.svg");
    fs::write(&file, "a drawing").unwrap();
    let out = template("cherry R1 1u", &file, &["--json"]);
    assert_eq!(out.status.code(), Some(2));
    let errors = &json(&out)["errors"];
    assert_eq!(errors[0]["code"], "file-exists");
    assert_eq!(errors[0]["file"], json!(file));
    assert_eq!(fs::read_to_string(&file).unwrap(), "a drawing");
}

#[test]
fn a_place_that_cannot_be_written_to_is_a_failure_of_the_machine() {
    let folder = tempfile::tempdir().unwrap();
    let file = folder.path().join("a-file");
    fs::write(&file, "not a folder").unwrap();
    let out = template("cherry R1 1u", &file.join("art.svg"), &["--json"]);
    assert_eq!(out.status.code(), Some(1));
    assert_eq!(json(&out)["errors"][0]["code"], "io");
}
