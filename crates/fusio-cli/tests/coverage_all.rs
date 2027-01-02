//! `fusio coverage --all`: offline curated compatibility survey, `--kits`, and `--locale`.

use std::process::Command;

use fusio_core::layout::ExampleBoard;
use serde_json::Value;

fn fusio(args: &[&str]) -> std::process::Output {
    Command::new(env!("CARGO_BIN_EXE_fusio"))
        .args(args)
        .output()
        .unwrap()
}

#[test]
fn coverage_all_surveys_all_builtin_boards_offline() {
    let dir = tempfile::tempdir().unwrap();
    let project = dir.path().join("set");
    let init = fusio(&["init", project.to_str().unwrap(), "--template", "tkl"]);
    assert!(
        init.status.success(),
        "{}",
        String::from_utf8_lossy(&init.stderr)
    );

    let out = fusio(&["coverage", project.to_str().unwrap(), "--all", "--json"]);
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let json: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(json["source"], "curated");
    assert_eq!(
        json["survey"]["totals"]["keyboards"],
        ExampleBoard::ALL.len()
    );
    assert_eq!(json["survey"]["totals"]["unchecked"], 0);
    assert_eq!(json["kits"], serde_json::json!(["base", "numpad"]));

    let text_out = fusio(&["coverage", project.to_str().unwrap(), "--all"]);
    assert!(text_out.status.success());
    let text = String::from_utf8_lossy(&text_out.stdout);
    assert!(text.contains(&format!(
        "on {} built-in keyboards",
        ExampleBoard::ALL.len()
    )));
}

#[test]
fn coverage_all_supports_kits_scope_and_rejects_unknown_kit() {
    let dir = tempfile::tempdir().unwrap();
    let project = dir.path().join("set");
    assert!(
        fusio(&["init", project.to_str().unwrap(), "--template", "tkl"])
            .status
            .success()
    );

    let scoped = fusio(&[
        "coverage",
        project.to_str().unwrap(),
        "--all",
        "--kits",
        "base",
        "--json",
    ]);
    assert!(scoped.status.success());
    let json: Value = serde_json::from_slice(&scoped.stdout).unwrap();
    assert_eq!(json["kits"], serde_json::json!(["base"]));
    let full = json["survey"]["keyboards"]
        .as_array()
        .unwrap()
        .iter()
        .find(|b| b["name"] == "full-ansi")
        .unwrap();
    assert_eq!(full["status"], "missing");

    let bad = fusio(&[
        "coverage",
        project.to_str().unwrap(),
        "--all",
        "--kits",
        "nonexistent",
        "--json",
    ]);
    assert_eq!(bad.status.code(), Some(2));
    let err: Value = serde_json::from_slice(&bad.stdout).unwrap();
    assert_eq!(err["errors"][0]["code"], "unknown-kit");
}

#[test]
fn coverage_all_supports_locale_and_bundle() {
    let dir = tempfile::tempdir().unwrap();
    let project = dir.path().join("set");
    assert!(
        fusio(&["init", project.to_str().unwrap(), "--template", "tkl"])
            .status
            .success()
    );

    let de = fusio(&[
        "coverage",
        project.to_str().unwrap(),
        "--all",
        "--locale",
        "de",
        "--json",
    ]);
    assert!(
        de.status.success(),
        "{}",
        String::from_utf8_lossy(&de.stderr)
    );
    let json: Value = serde_json::from_slice(&de.stdout).unwrap();
    assert_eq!(json["locales"], serde_json::json!(["German ISO"]));
    assert!(
        json["survey"]["keyboards"]
            .as_array()
            .unwrap()
            .iter()
            .any(|b| b["name"] == "tkl-iso (German ISO)")
    );

    let bundle = fusio(&[
        "coverage",
        project.to_str().unwrap(),
        "--all",
        "--locale",
        "nordeuk",
        "--json",
    ]);
    assert!(bundle.status.success());
    let json: Value = serde_json::from_slice(&bundle.stdout).unwrap();
    let iso_count = ExampleBoard::ALL.iter().filter(|b| b.is_iso()).count();
    let ansi_count = ExampleBoard::ALL.len() - iso_count;
    assert_eq!(
        json["survey"]["totals"]["keyboards"],
        ansi_count + iso_count * 5
    );
}
