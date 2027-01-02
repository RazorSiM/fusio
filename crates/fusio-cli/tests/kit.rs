//! `fusio kit scaffold` writes a ready-made kit, and never over a file that is there.

use std::fs;
use std::path::Path;
use std::process::{Command, Output};

use fusio_core::ValidationError;
use fusio_core::kit::templates::KitPreset;
use fusio_core::schema::{self, KitFile};
use serde_json::{Value, json};

fn scaffold(preset: &str, out: &Path) -> Output {
    Command::new(env!("CARGO_BIN_EXE_fusio"))
        .args(["kit", "scaffold", preset, "--json", "-o"])
        .arg(out)
        .output()
        .expect("fusio runs")
}

#[test]
fn it_writes_every_preset() {
    let folder = tempfile::tempdir().unwrap();
    let presets = [
        "base",
        "hhkb",
        "numpad",
        "iso",
        "spacebars",
        "40s",
        "ergo",
        "extensions",
    ];
    for preset in presets {
        let file = folder.path().join(preset).join("kit.json");
        let out = scaffold(preset, &file);
        assert_eq!(out.status.code(), Some(0), "{preset}");
        let mut problems = ValidationError::new();
        let text = fs::read_to_string(&file).unwrap();
        let kit: KitFile = schema::read(&text, "kit.json", &mut problems).unwrap();
        assert_eq!(kit, preset.parse::<KitPreset>().unwrap().kit());

        let report: Value = serde_json::from_slice(&out.stdout).unwrap();
        assert_eq!(report["keys"], kit.keys.len());
        let styles: &[&str] = match preset {
            "spacebars" => &["alpha", "mod"],
            "extensions" => &["accent", "mod"],
            _ => &["accent", "alpha", "mod"],
        };
        assert_eq!(report["styles"], json!(styles));
    }
    assert_eq!(KitPreset::ALL.len(), presets.len());
}

#[test]
fn a_file_that_is_there_is_left_alone() {
    let folder = tempfile::tempdir().unwrap();
    let file = folder.path().join("mine.json");
    fs::write(&file, "mine").unwrap();
    let out = scaffold("numpad", &file);
    assert_eq!(out.status.code(), Some(2));
    let report: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(report["errors"][0]["code"], "file-exists");
    assert_eq!(fs::read_to_string(&file).unwrap(), "mine");
}
