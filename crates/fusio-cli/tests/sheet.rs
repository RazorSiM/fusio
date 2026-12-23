//! `fusio sheet` puts the labels of a built project over its renders.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use serde_json::{Value, json};
use tempfile::TempDir;

/// A grey picture of 4 x 3 px, as a 16-bit RGB PNG.
const RENDER: [u8; 72] = [
    0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 0x00, 0x00, 0x00, 0x0D, 0x49, 0x48, 0x44, 0x52,
    0x00, 0x00, 0x00, 0x04, 0x00, 0x00, 0x00, 0x03, 0x10, 0x02, 0x00, 0x00, 0x00, 0x6B, 0x06, 0xE5,
    0xD2, 0x00, 0x00, 0x00, 0x0F, 0x49, 0x44, 0x41, 0x54, 0x78, 0xDA, 0x63, 0x70, 0xC0, 0x01, 0x18,
    0x48, 0x96, 0x00, 0x00, 0xA3, 0x69, 0x12, 0x01, 0x2E, 0x3F, 0xD1, 0x7B, 0x00, 0x00, 0x00, 0x00,
    0x49, 0x45, 0x4E, 0x44, 0xAE, 0x42, 0x60, 0x82,
];

fn fusio(args: &[&str], project: &Path) -> Output {
    let mut command = Command::new(env!("CARGO_BIN_EXE_fusio"));
    command.args(args).arg(project);
    command.output().expect("fusio runs")
}

fn report(out: &Output) -> Value {
    serde_json::from_slice(&out.stdout).expect("JSON on stdout")
}

/// A project called Demo with a small picture of its one kit, which is not built yet.
fn project() -> (TempDir, PathBuf) {
    let folder = tempfile::tempdir().unwrap();
    let project = folder.path().join("demo");
    let out = fusio(&["init"], &project);
    assert_eq!(out.status.code(), Some(0), "{out:?}");
    let file = project.join("keyset.json");
    let mut keyset: Value = serde_json::from_slice(&fs::read(&file).unwrap()).unwrap();
    keyset["size"] = json!([400, 300]);
    fs::write(&file, keyset.to_string()).unwrap();
    (folder, project)
}

fn build(project: &Path) {
    let folder = project.join("build");
    let out = fusio(
        &["export", "--target", "kits", "-o", folder.to_str().unwrap()],
        project,
    );
    assert_eq!(out.status.code(), Some(0), "{out:?}");
}

#[test]
fn a_render_becomes_a_kit_sheet() {
    let (_folder, project) = project();
    build(&project);
    let renders = project.join("renders");
    fs::create_dir(&renders).unwrap();
    fs::write(renders.join("demo_HHKB_final.png"), RENDER).unwrap();

    let out = fusio(&["sheet", "--json"], &project);
    assert_eq!(out.status.code(), Some(0), "{out:?}");
    let file = |name: &str| renders.join(name);
    let pictures = [file("overlay_HHKB.png"), file("demo_HHKB_kit.png")];
    let overlay = file("overlay_HHKB.svg");
    let written = [&overlay, &pictures[0], &pictures[1]];
    assert_eq!(
        report(&out),
        json!({ "written": written, "kept": [], "set_aside": [] })
    );
    assert!(written.iter().all(|file| file.is_file()));

    let labels = fs::read_to_string(&overlay).unwrap();
    fs::write(&overlay, labels.replace("R1", "Row 1")).unwrap();
    let out = fusio(&["sheet", "--camera", "HHKB"], &project);
    assert_eq!(out.status.code(), Some(0), "{out:?}");
    let text = String::from_utf8(out.stdout).unwrap();
    let kept = format!("Kept {} ", overlay.display());
    assert!(text.starts_with(&kept), "{text}");
    let wrote = format!("\nWrote {}\n", pictures[1].display());
    assert!(text.ends_with(&wrote), "{text}");
}

#[test]
fn what_has_to_be_done_first_is_said() {
    let (_folder, project) = project();
    let refused = |args: &[&str], code: &str, says: &str| {
        let out = fusio(args, &project);
        assert_eq!(out.status.code(), Some(2), "{out:?}");
        let report = report(&out);
        assert_eq!(report["ok"], false);
        assert_eq!(report["errors"][0]["code"], code);
        let message = report["errors"][0]["message"].as_str().unwrap();
        assert!(message.contains(says), "{message}");
    };
    refused(
        &["sheet", "--json"],
        "missing-build",
        "`fusio blender build ",
    );
    build(&project);
    let render = "--camera HHKB --preset final`";
    refused(&["sheet", "--json"], "missing-render", render);
    let misspelt = ["sheet", "--json", "--camera", "HKHB"];
    refused(&misspelt, "unknown-camera", "did you mean 'HHKB'?");
}
