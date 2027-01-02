use std::fs;
use std::process::Command;

use serde_json::Value;

fn fusio(args: &[&str]) -> (bool, i32, Value, String) {
    let output = Command::new(env!("CARGO_BIN_EXE_fusio"))
        .args(args)
        .output()
        .expect("run fusio binary");
    let code = output.status.code().unwrap_or(-1);
    let stdout = String::from_utf8_lossy(&output.stdout).into_owned();
    let stderr = String::from_utf8_lossy(&output.stderr).into_owned();
    let json = serde_json::from_str(&stdout).unwrap_or(Value::Null);
    (output.status.success(), code, json, stderr)
}

#[test]
fn standalone_multi_board_build_outputs_valid_json() {
    let dir = tempfile::tempdir().unwrap();
    let out = dir.path().join("core.json");
    let out_s = out.to_string_lossy().into_owned();

    let (ok, code, json, stderr) = fusio(&[
        "kit",
        "build",
        "--board",
        "60-ansi,tkl-ansi,60-split-7u",
        "-o",
        &out_s,
        "--json",
    ]);
    assert!(ok, "code={code} stderr={stderr} json={json}");
    assert_eq!(code, 0);
    assert!(out.exists());
    assert_eq!(json["added_to_keyset"], false);
    assert_eq!(json["duplicates_skipped"], 0);
    assert_eq!(
        json["targets"],
        serde_json::json!(["60-ansi", "tkl-ansi", "60-split-7u"])
    );
    assert!(json["category_counts"]["alphas"].as_u64().unwrap() > 40);
    assert!(json["category_counts"]["spacebars"].as_u64().unwrap() >= 3);
}

#[test]
fn project_incremental_dedupe_no_dedupe_and_place() {
    let dir = tempfile::tempdir().unwrap();
    let proj = dir.path().join("proj");
    let proj_s = proj.to_string_lossy().into_owned();

    let (ok, _, _, stderr) = fusio(&["init", &proj_s, "--template", "minimal"]);
    assert!(ok, "{stderr}");

    // Build TKL extras on top of minimal HHKB base, registering placement.
    let (ok, code, json, stderr) = fusio(&[
        "kit",
        "build",
        "--board",
        "tkl-ansi",
        "--project",
        &proj_s,
        "--id",
        "tkl-extra",
        "--place",
        "--json",
    ]);
    assert!(ok, "code={code} stderr={stderr} json={json}");
    assert_eq!(json["id"], "tkl-extra");
    assert_eq!(json["added_to_keyset"], true);
    assert!(json["duplicates_skipped"].as_u64().unwrap() > 40);
    assert_eq!(json["placements_added"], serde_json::json!(["tkl-ansi"]));

    // Project validates and covers tkl-ansi as designed.
    let (ok, _, _, stderr) = fusio(&["validate", &proj_s]);
    assert!(ok, "validate: {stderr}");

    let (ok, code, cov, stderr) = fusio(&[
        "coverage",
        &proj_s,
        "--layout",
        "example:tkl-ansi",
        "--json",
    ]);
    assert!(ok, "coverage code={code} stderr={stderr}");
    assert_eq!(cov["reports"][0]["totals"]["missing"], 0);
    assert_eq!(cov["reports"][0]["totals"]["wrong_row"], 0);
    assert_eq!(
        cov["reports"][0]["totals"]["as_designed"],
        cov["reports"][0]["totals"]["seats"]
    );

    // Running again with dedupe reports already-covered (exit code 2).
    let (ok, code, json, _) = fusio(&[
        "kit",
        "build",
        "--board",
        "tkl-ansi",
        "--project",
        &proj_s,
        "--id",
        "tkl-again",
        "--json",
    ]);
    assert!(!ok);
    assert_eq!(code, 2);
    assert_eq!(json["errors"][0]["code"], "already-covered");

    // With --no-dedupe it writes the full kit.
    let (ok, code, json, stderr) = fusio(&[
        "kit",
        "build",
        "--board",
        "tkl-ansi",
        "--project",
        &proj_s,
        "--id",
        "tkl-dup",
        "--name",
        "TKL Duplicate",
        "--no-dedupe",
        "--json",
    ]);
    assert!(ok, "code={code} stderr={stderr} json={json}");
    assert_eq!(json["keys"], 87);
    assert_eq!(json["duplicates_skipped"], 0);
}

#[test]
fn category_filter_style_override_and_empty_kit_error() {
    let dir = tempfile::tempdir().unwrap();
    let proj = dir.path().join("proj");
    let proj_s = proj.to_string_lossy().into_owned();
    let (ok, _, _, stderr) = fusio(&["init", &proj_s, "--template", "minimal"]);
    assert!(ok, "{stderr}");

    // 60-split-7u spacebars with forced accent style.
    let (ok, code, json, stderr) = fusio(&[
        "kit",
        "build",
        "--board",
        "60-split-7u",
        "--only",
        "spacebars",
        "--style",
        "accent",
        "--no-dedupe",
        "--project",
        &proj_s,
        "--id",
        "accent-bars",
        "--json",
    ]);
    assert!(ok, "code={code} stderr={stderr} json={json}");
    assert_eq!(json["styles"], serde_json::json!(["accent"]));
    assert_eq!(json["category_counts"]["spacebars"], 2);

    // Asking for numpad from 60-ansi yields empty-kit (exit code 2).
    let (ok, code, json, _) = fusio(&[
        "kit",
        "build",
        "--board",
        "60-ansi",
        "--only",
        "numpad",
        "--project",
        &proj_s,
        "--id",
        "no-numpad",
        "--json",
    ]);
    assert!(!ok);
    assert_eq!(code, 2);
    assert_eq!(json["errors"][0]["code"], "empty-kit");
}

#[test]
fn iso_locale_build_and_place_covers_localized_board() {
    let dir = tempfile::tempdir().unwrap();
    let proj = dir.path().join("proj");
    let proj_s = proj.to_string_lossy().into_owned();
    let (ok, _, _, stderr) = fusio(&["init", &proj_s, "--template", "tkl"]);
    assert!(ok, "{stderr}");

    let (ok, code, json, stderr) = fusio(&[
        "kit",
        "build",
        "--board",
        "tkl-iso",
        "--locale",
        "de",
        "--project",
        &proj_s,
        "--id",
        "de-iso",
        "--place",
        "--json",
    ]);
    assert!(ok, "code={code} stderr={stderr} json={json}");
    assert_eq!(json["locales"], serde_json::json!(["de"]));
    assert_eq!(json["placements_added"], serde_json::json!(["tkl-iso-de"]));

    let (ok, _, _, stderr) = fusio(&["validate", &proj_s]);
    assert!(ok, "validate: {stderr}");

    let (ok, code, cov, stderr) = fusio(&[
        "coverage",
        &proj_s,
        "--layout",
        "example:tkl-iso",
        "--locale",
        "de",
        "--json",
    ]);
    assert!(ok, "coverage code={code} stderr={stderr}");
    assert_eq!(cov["reports"][0]["totals"]["missing"], 0);
    assert_eq!(cov["reports"][0]["totals"]["wrong_row"], 0);
    assert_eq!(
        cov["reports"][0]["totals"]["as_designed"],
        cov["reports"][0]["totals"]["seats"]
    );
}

#[test]
fn custom_layout_file_and_missing_targets_error() {
    let dir = tempfile::tempdir().unwrap();
    let out = dir.path().join("custom.json");
    let out_s = out.to_string_lossy().into_owned();

    // Missing both --board and --layout returns exit code 2 (no-targets).
    let (ok, code, json, _) = fusio(&["kit", "build", "-o", &out_s, "--json"]);
    assert!(!ok);
    assert_eq!(code, 2);
    assert_eq!(json["errors"][0]["code"], "no-targets");

    // Write a minimal custom layout file and build from it.
    let layout_path = dir.path().join("mini.json");
    let layout_json = serde_json::json!({
        "schema_version": 1,
        "name": "Mini Pad",
        "seats": [
            { "x": 0.0, "y": 0.0, "w": 1.0, "row": "R3", "accepted_legends": ["A"] },
            { "x": 1.0, "y": 0.0, "w": 1.0, "row": "R3", "accepted_legends": ["B"] },
            { "x": 2.0, "y": 0.0, "w": 2.0, "row": "R4", "accepted_legends": ["Space"] }
        ]
    });
    fs::write(&layout_path, layout_json.to_string()).unwrap();
    let layout_s = layout_path.to_string_lossy().into_owned();

    let (ok, code, json, stderr) = fusio(&[
        "kit", "build", "--layout", &layout_s, "-o", &out_s, "--json",
    ]);
    assert!(ok, "code={code} stderr={stderr} json={json}");
    assert_eq!(json["keys"], 3);
    assert_eq!(json["category_counts"]["alphas"], 2);
    assert_eq!(json["category_counts"]["spacebars"], 1);
}

#[test]
fn place_normalizes_inside_project_paths() {
    let dir = tempfile::tempdir().unwrap();
    let proj = dir.path().join("proj");
    let proj_s = proj.to_string_lossy().into_owned();
    let (ok, _, _, stderr) = fusio(&["init", &proj_s, "--template", "tkl"]);
    assert!(ok, "{stderr}");

    // Inside-project custom locale (passed as absolute path) is normalized to portable relative path.
    fs::create_dir_all(proj.join("locales")).unwrap();
    let inside_locale = proj.join("locales/ro.json");
    let locale_json = serde_json::json!({
        "schema_version": 1,
        "name": "Romanian",
        "base": "iso",
        "keys": { "[": "text:ă" }
    });
    fs::write(&inside_locale, locale_json.to_string()).unwrap();
    let inside_locale_s = inside_locale.to_string_lossy().into_owned();

    let (ok, code, json, stderr) = fusio(&[
        "kit",
        "build",
        "--board",
        "tkl-iso",
        "--locale-file",
        &inside_locale_s,
        "--project",
        &proj_s,
        "--id",
        "ro-iso",
        "--place",
        "--json",
    ]);
    assert!(ok, "code={code} stderr={stderr} json={json}");
    let keyset_val: Value =
        serde_json::from_str(&fs::read_to_string(proj.join("keyset.json")).unwrap()).unwrap();
    assert_eq!(
        keyset_val["placements"]["tkl-iso-ro"]["locale"],
        "locales/ro.json"
    );
    let (ok, code, val_json, stderr) = fusio(&["validate", &proj_s, "--json"]);
    assert!(ok, "validate code={code} stderr={stderr} json={val_json}");

    // Inside-project custom layout (passed as relative path) is normalized and validates cleanly.
    fs::create_dir_all(proj.join("layouts")).unwrap();
    let layout_json = serde_json::json!({
        "schema_version": 1,
        "name": "Mini Pad",
        "seats": [
            { "x": 0.0, "y": 0.0, "w": 1.0, "row": "R3", "accepted_legends": ["F13"] },
            { "x": 1.0, "y": 0.0, "w": 1.0, "row": "R3", "accepted_legends": ["F14"] }
        ]
    });
    fs::write(proj.join("layouts/mini.json"), layout_json.to_string()).unwrap();
    let (ok, code, json, stderr) = fusio(&[
        "kit",
        "build",
        "--layout",
        "layouts/mini.json",
        "--project",
        &proj_s,
        "--id",
        "mini-kit",
        "--place",
        "--json",
    ]);
    assert!(ok, "code={code} stderr={stderr} json={json}");
    let keyset_val: Value =
        serde_json::from_str(&fs::read_to_string(proj.join("keyset.json")).unwrap()).unwrap();
    assert_eq!(
        keyset_val["placements"]["mini"]["layout"],
        "layouts/mini.json"
    );
    let (ok, code, val_json, stderr) = fusio(&["validate", &proj_s, "--json"]);
    assert!(ok, "validate code={code} stderr={stderr} json={val_json}");
}

#[test]
fn place_rejects_external_paths_atomically() {
    let dir = tempfile::tempdir().unwrap();
    let outside = tempfile::tempdir().unwrap();
    let proj = dir.path().join("proj");
    let proj_s = proj.to_string_lossy().into_owned();
    let (ok, _, _, stderr) = fusio(&["init", &proj_s, "--template", "tkl"]);
    assert!(ok, "{stderr}");

    let layout_json = serde_json::json!({
        "schema_version": 1,
        "name": "Mini Pad",
        "seats": [
            { "x": 0.0, "y": 0.0, "w": 1.0, "row": "R3", "accepted_legends": ["F13"] },
            { "x": 1.0, "y": 0.0, "w": 1.0, "row": "R3", "accepted_legends": ["F14"] }
        ]
    });
    let locale_json = serde_json::json!({
        "schema_version": 1,
        "name": "Romanian",
        "base": "iso",
        "keys": { "[": "text:ă" }
    });

    // External --layout with --place fails with path-outside-project and leaves no orphan kit file.
    let ext_layout = outside.path().join("ext.json");
    fs::write(&ext_layout, layout_json.to_string()).unwrap();
    let ext_layout_s = ext_layout.to_string_lossy().into_owned();
    let (ok, code, json, _) = fusio(&[
        "kit",
        "build",
        "--layout",
        &ext_layout_s,
        "--project",
        &proj_s,
        "--id",
        "orphan-layout",
        "--place",
        "--json",
    ]);
    assert!(!ok);
    assert_eq!(code, 2);
    assert_eq!(json["errors"][0]["code"], "path-outside-project");
    assert!(!proj.join("kits/orphan-layout.json").exists());

    // External --locale-file with --board tkl-iso --place fails atomically with path-outside-project.
    let ext_locale = outside.path().join("ext-locale.json");
    fs::write(&ext_locale, locale_json.to_string()).unwrap();
    let ext_locale_s = ext_locale.to_string_lossy().into_owned();
    let (ok, code, json, _) = fusio(&[
        "kit",
        "build",
        "--board",
        "tkl-iso",
        "--locale-file",
        &ext_locale_s,
        "--project",
        &proj_s,
        "--id",
        "orphan-locale",
        "--place",
        "--json",
    ]);
    assert!(!ok);
    assert_eq!(code, 2);
    assert_eq!(json["errors"][0]["code"], "path-outside-project");
    assert!(!proj.join("kits/orphan-locale.json").exists());
}
