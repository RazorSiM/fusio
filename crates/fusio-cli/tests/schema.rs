//! `fusio schema` prints and writes the JSON Schemas.

use std::path::Path;
use std::process::{Command, Output};

use serde_json::{Value, json};

fn fusio(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_fusio"))
        .args(args)
        .output()
        .expect("fusio runs")
}

fn stdout_json(args: &[&str]) -> Value {
    let out = fusio(args);
    assert_eq!(out.status.code(), Some(0), "{args:?}");
    assert!(out.stderr.is_empty(), "{args:?}");
    serde_json::from_slice(&out.stdout).unwrap()
}

#[test]
fn a_schema_is_json_with_and_without_the_flag() {
    let kit = stdout_json(&["schema", "kit", "--json"]);
    assert_eq!(kit["title"], "Fusio kit");
    assert_eq!(stdout_json(&["schema", "kit"]), kit);
    let validator = jsonschema::draft202012::new(&kit).unwrap();
    let key = json!({"x": 0, "y": 0, "row": "R1", "style": "alpha", "legend": "Esc"});
    assert!(validator.is_valid(&json!({"schema_version": 1, "name": "Base", "keys": [key]})));
    assert!(!validator.is_valid(&json!({"schema_version": 2, "name": "Base", "keys": []})));
}

#[test]
fn without_a_name_all_five_come_by_name() {
    let all = stdout_json(&["schema", "--json"]);
    let names: Vec<_> = all.as_object().unwrap().keys().collect();
    assert_eq!(names, ["keyset", "kit", "layout", "locale", "manifest"]);
    assert_eq!(all["layout"], stdout_json(&["schema", "layout"]));
    assert_eq!(all["locale"], stdout_json(&["schema", "locale"]));
}

#[test]
fn write_makes_the_files_it_names() {
    let folder = tempfile::tempdir().unwrap();
    let target = folder.path().join("new/schema");
    let target = target.to_str().unwrap();
    let one = stdout_json(&["schema", "kit", "--write", target, "--json"]);
    assert_eq!(one["written"].as_array().unwrap().len(), 1);

    let all = stdout_json(&["schema", "--write", target, "--json"]);
    let written = all["written"].as_array().unwrap();
    assert_eq!(written.len(), 5);
    for path in written {
        let path = Path::new(path.as_str().unwrap());
        let name = path.file_name().unwrap().to_str().unwrap();
        let name = name.strip_suffix(".schema.json").unwrap();
        let schema: Value = serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
        assert_eq!(schema, stdout_json(&["schema", name]));
    }
}

#[test]
fn a_folder_that_cannot_be_made_is_an_io_error() {
    let file = tempfile::NamedTempFile::new().unwrap();
    let out = fusio(&["schema", "--write", file.path().to_str().unwrap(), "--json"]);
    assert_eq!(out.status.code(), Some(1));
    let report: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(report["errors"][0]["code"], "io");
}
