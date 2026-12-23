//! `fusio import kle` writes a kit or a layout that Fusio reads, says what it had to guess, and
//! writes nothing if something in the file cannot be a cap.

use std::fs;
use std::path::Path;
use std::process::{Command, Output};

use fusio_core::ValidationError;
use fusio_core::schema::{self, KitFile, LayoutFile};
use serde_json::{Value, json};

const BOARD: &str = r##"[
    {"name": "Mini"},
    [{"c": "#d8835f"}, "Esc", {"c": "#e6dfd1"}, "Q", "W", "Macro"],
    [{"c": "#3e6870", "t": "#e6dfd1", "w": 1.25}, "Ctrl", {"c": "#e6dfd1", "w": 2.75}, "Space"]
]"##;

fn import(folder: &Path, text: &str, more: &[&str]) -> Output {
    let file = folder.join("board.json");
    fs::write(&file, text).unwrap();
    Command::new(env!("CARGO_BIN_EXE_fusio"))
        .args(["import", "kle"])
        .arg(file)
        .args(more)
        .arg("-o")
        .arg(folder.join("kits/mini.json"))
        .output()
        .expect("fusio runs")
}

fn json(out: &Output) -> Value {
    serde_json::from_slice(&out.stdout).expect("JSON on stdout")
}

fn error_codes(out: &Output) -> Vec<String> {
    let report = json(out);
    assert_eq!(report["ok"], false);
    let errors = report["errors"].as_array().unwrap().iter();
    errors
        .map(|error| error["code"].as_str().unwrap().to_owned())
        .collect()
}

#[test]
fn a_kit_comes_with_the_colours_that_make_it_a_valid_keyset() {
    let folder = tempfile::tempdir().unwrap();
    let out = import(folder.path(), BOARD, &["--as", "kit", "--json"]);
    assert_eq!(out.status.code(), Some(0));
    let report = json(&out);
    assert_eq!(
        (&report["as"], &report["name"], &report["keys"]),
        (&json!("kit"), &json!("Mini"), &json!(6))
    );
    assert_eq!(
        report["styles"],
        json!([
            {"name": "alpha", "cap": "#E6DFD1", "legend": "#000000", "keys": 4},
            {"name": "mod", "cap": "#3E6870", "legend": "#E6DFD1", "keys": 1},
            {"name": "accent", "cap": "#D8835F", "legend": "#000000", "keys": 1},
        ])
    );
    let notes: Vec<(&Value, &Value)> = report["notes"]
        .as_array()
        .unwrap()
        .iter()
        .map(|note| (&note["code"], &note["path"]))
        .collect();
    let expected = [json!("rows-inferred"), json!("literal-label")];
    assert_eq!(
        notes,
        [(&expected[0], &json!("")), (&expected[1], &json!("[1][5]"))]
    );

    let mut keyset = report["keyset"].clone();
    keyset["schema_version"] = json!(1);
    keyset["name"] = json!("Test");
    keyset["kits"] = json!([{"kit": "mini", "at": [0, 0]}]);
    fs::write(folder.path().join("keyset.json"), keyset.to_string()).unwrap();
    let valid = Command::new(env!("CARGO_BIN_EXE_fusio"))
        .args(["validate", "--json"])
        .arg(folder.path())
        .output()
        .unwrap();
    assert_eq!(json(&valid)["keys"], 6);
}

#[test]
fn the_text_has_the_same_colours_to_paste() {
    let folder = tempfile::tempdir().unwrap();
    let out = import(folder.path(), BOARD, &["--as", "kit"]);
    assert_eq!(out.status.code(), Some(0));
    let text = String::from_utf8(out.stdout).unwrap();
    assert!(text.contains("[literal-label]"), "{text}");
    let fields = &text[text.find("  \"palette\"").unwrap()..];
    let pasted: Value = serde_json::from_str(&format!("{{{fields}}}")).unwrap();
    assert_eq!(pasted["palette"]["alpha-cap"], "#E6DFD1");
    assert_eq!(pasted["styles"]["mod"]["legend"], "alpha-cap");
    let kit = fs::read_to_string(folder.path().join("kits/mini.json")).unwrap();
    let mut problems = ValidationError::new();
    let kit: KitFile = schema::read(&kit, "mini.json", &mut problems).unwrap();
    assert_eq!(kit.keys.len(), 6);
}

#[test]
fn a_layout_has_the_angle_and_a_kit_has_none() {
    for (more, angle) in [(&["--angle", "3.5"] as &[&str], 3.5_f64), (&[], 6.0)] {
        let folder = tempfile::tempdir().unwrap();
        let more = [&["--as", "layout", "--json"], more].concat();
        let out = import(folder.path(), BOARD, &more);
        assert_eq!(out.status.code(), Some(0));
        assert_eq!(json(&out)["typing_angle_deg"], angle);
        let text = fs::read_to_string(folder.path().join("kits/mini.json")).unwrap();
        let mut problems = ValidationError::new();
        let layout: LayoutFile = schema::read(&text, "mini.json", &mut problems).unwrap();
        assert_eq!(
            (layout.typing_angle_deg.to_bits(), layout.seats.len()),
            (angle.to_bits(), 6)
        );
    }
    let folder = tempfile::tempdir().unwrap();
    let on_kit = ["--as", "kit", "--angle", "6", "--json"];
    let out = import(folder.path(), BOARD, &on_kit);
    assert_eq!(out.status.code(), Some(2));
    assert_eq!(error_codes(&out), ["angle-on-kit"]);
    let out = import(folder.path(), BOARD, &["--as", "layout", "--angle", "NaN"]);
    assert_eq!(out.status.code(), Some(2));
    assert!(!folder.path().join("kits").exists());
}

#[test]
fn what_cannot_be_a_cap_is_in_one_report_and_nothing_is_written() {
    let bad = r#"[["Q", {"w": 0.5}, "W", {"w": "2"}, "E"], [{"w": 40}, "R"]]"#;
    for target in ["kit", "layout"] {
        let folder = tempfile::tempdir().unwrap();
        let out = import(folder.path(), bad, &["--as", target, "--json"]);
        assert_eq!(out.status.code(), Some(2));
        let codes = [
            "cap-size-not-allowed",
            "invalid-value",
            "cap-size-not-allowed",
        ];
        assert_eq!(error_codes(&out), codes);
        let errors = json(&out)["errors"].clone();
        assert_eq!(errors[0]["path"], "[0][2]");
        let file = folder.path().join("board.json").display().to_string();
        assert_eq!(errors[0]["file"], file);
        assert!(!folder.path().join("kits").exists());
    }
}

#[test]
fn files_that_are_there_stay_and_files_that_are_not_are_told() {
    let folder = tempfile::tempdir().unwrap();
    fs::create_dir(folder.path().join("kits")).unwrap();
    let mine = folder.path().join("kits/mini.json");
    fs::write(&mine, "mine").unwrap();
    let out = import(folder.path(), BOARD, &["--as", "kit", "--json"]);
    assert_eq!(
        (out.status.code(), error_codes(&out)),
        (Some(2), vec!["file-exists".to_owned()])
    );
    assert_eq!(fs::read_to_string(&mine).unwrap(), "mine");

    let out = Command::new(env!("CARGO_BIN_EXE_fusio"))
        .args(["import", "kle", "--json", "--as", "kit", "-o", "x.json"])
        .arg(folder.path().join("nothing.json"))
        .output()
        .unwrap();
    assert_eq!(
        (out.status.code(), error_codes(&out)),
        (Some(2), vec!["missing-file".to_owned()])
    );
}
