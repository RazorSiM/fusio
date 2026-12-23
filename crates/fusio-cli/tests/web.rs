//! `fusio web` writes the final kit sheets of a built project as WebP and AVIF.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use serde_json::{Value, json};
use tempfile::TempDir;

fn fusio(args: &[&str], project: &Path) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_fusio"));
    command.args(args).arg(project);
    command
}

fn run(mut command: Command, code: i32) -> Output {
    let out = command.output().expect("fusio runs");
    assert_eq!(out.status.code(), Some(code), "{out:?}");
    out
}

fn report(out: &Output) -> Value {
    serde_json::from_slice(&out.stdout).expect("JSON on stdout")
}

/// A project called Demo, built, without any pictures.
fn project() -> (TempDir, PathBuf) {
    let folder = tempfile::tempdir().unwrap();
    let project = folder.path().join("demo");
    run(fusio(&["init"], &project), 0);
    let build = project.join("build");
    let export = ["export", "--target", "kits", "-o", build.to_str().unwrap()];
    run(fusio(&export, &project), 0);
    (folder, project)
}

/// Any picture does for a kit sheet here, and the build has one.
fn add_sheet(project: &Path) {
    fs::create_dir(project.join("renders")).unwrap();
    let sheet = project.join("renders/demo_HHKB_kit.png");
    fs::copy(project.join("build/legends.png"), sheet).unwrap();
}

#[test]
fn a_final_sheet_is_written_in_both_formats_once() {
    if Command::new("avifenc").arg("--version").output().is_err() {
        eprintln!("skipped: avifenc is not installed");
        return;
    }
    let (_folder, project) = project();
    add_sheet(&project);
    let files = ["webp", "avif"].map(|ending| {
        let web = project.join("renders/web/demo_HHKB");
        web.with_extension(ending)
    });
    let out = run(fusio(&["web", "--json"], &project), 0);
    assert_eq!(report(&out), json!({ "written": files, "skipped": [] }));
    let out = run(fusio(&["web", "--camera", "HHKB", "--json"], &project), 0);
    assert_eq!(report(&out), json!({ "written": [], "skipped": files }));
    let out = run(fusio(&["web"], &project), 0);
    let text = String::from_utf8(out.stdout).unwrap();
    for file in files {
        assert!(
            text.contains(&format!("Skipped {}: ", file.display())),
            "{text}"
        );
    }
}

#[test]
fn without_avifenc_the_webp_is_written_and_the_error_says_how_to_get_it() {
    let (folder, project) = project();
    add_sheet(&project);
    let mut command = fusio(&["web", "--json"], &project);
    command.env("PATH", folder.path());
    let out = run(command, 1);
    let message = report(&out)["errors"][0]["message"].to_string();
    assert!(message.contains("`avifenc` is not installed"), "{message}");
    assert!(message.contains("libavif"), "{message}");
    let web = fs::read_dir(project.join("renders/web")).unwrap();
    let names: Vec<_> = web.map(|file| file.unwrap().file_name()).collect();
    assert_eq!(names, ["demo_HHKB.webp"]);
}

#[test]
fn a_final_sheet_has_to_be_there() {
    let (_folder, project) = project();
    let out = run(fusio(&["web", "--json"], &project), 2);
    let error = &report(&out)["errors"][0];
    assert_eq!(error["code"], "missing-sheet");
    let message = error["message"].as_str().unwrap();
    assert!(
        message.contains("--preset final` and then `fusio sheet "),
        "{message}"
    );
    let out = run(fusio(&["web", "--camera", "Base", "--json"], &project), 2);
    assert_eq!(report(&out)["errors"][0]["code"], "unknown-camera");
}
