//! CLI integration tests for ISO locales, bundles, `fusio kit iso`, `fusio init --iso`,
//! `fusio list locales`, and `--locale` on `coverage` and `preview`.

use std::fs;
use std::path::Path;
use std::process::{Command, Output};

use serde_json::Value;

fn run(dir: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_fusio"))
        .args(args)
        .current_dir(dir)
        .output()
        .unwrap()
}

fn json(output: &Output) -> Value {
    serde_json::from_slice(&output.stdout).unwrap_or_else(|e| {
        panic!(
            "invalid JSON ({e}):\nstdout: {}\nstderr: {}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        )
    })
}

#[test]
fn list_locales_prints_bundles_and_locales() {
    let dir = tempfile::tempdir().unwrap();
    let out = run(dir.path(), &["list", "locales", "--json"]);
    assert!(out.status.success());
    let body = json(&out);
    assert_eq!(body["registry"], "locales");
    let items = body["items"].as_array().unwrap();
    assert!(
        items
            .iter()
            .any(|i| i["name"] == "nordeuk" && i["kind"] == "bundle")
    );
    assert!(
        items
            .iter()
            .any(|i| i["name"] == "fr" && i["kind"] == "locale")
    );
    assert!(
        items
            .iter()
            .any(|i| i["name"] == "it" && i["kind"] == "locale")
    );
}

#[test]
fn kit_iso_nordeuk_adds_to_project_and_passes_bundle_coverage() {
    let dir = tempfile::tempdir().unwrap();
    let init = run(
        dir.path(),
        &["init", "my-set", "--template", "tkl", "--json"],
    );
    assert!(init.status.success());

    // Add NorDeUK directly into the project.
    let add = run(
        dir.path(),
        &["kit", "iso", "nordeuk", "--project", "my-set", "--json"],
    );
    assert!(
        add.status.success(),
        "{}",
        String::from_utf8_lossy(&add.stderr)
    );
    let body = json(&add);
    assert_eq!(body["id"], "nordeuk");
    assert_eq!(body["name"], "NorDeUK");
    assert_eq!(body["added_to_keyset"], true);
    assert!(body["keys"].as_u64().unwrap() > 25);

    // Project validates cleanly.
    let val = run(dir.path(), &["validate", "my-set", "--json"]);
    assert!(
        val.status.success(),
        "{}",
        String::from_utf8_lossy(&val.stderr)
    );

    // Coverage with --locale nordeuk verifies ALL 5 NorDeUK locales at once.
    let cov = run(
        dir.path(),
        &[
            "coverage",
            "my-set",
            "--layout",
            "example:tkl-iso",
            "--locale",
            "nordeuk",
            "--json",
        ],
    );
    assert!(
        cov.status.success(),
        "{}",
        String::from_utf8_lossy(&cov.stderr)
    );
    let cov_json = json(&cov);
    assert_eq!(cov_json["ok"], true);
    let reports = cov_json["reports"].as_array().unwrap();
    assert_eq!(reports.len(), 5);
    for report in reports {
        assert_eq!(report["ok"], true, "{report}");
        assert_eq!(report["totals"]["as_designed"], report["totals"]["seats"]);
    }

    // Adding NorDeUK a second time without --id fails cleanly with duplicate-kit (exit 2).
    let again = run(
        dir.path(),
        &["kit", "iso", "nordeuk", "--project", "my-set", "--json"],
    );
    assert_eq!(again.status.code(), Some(2));
}

#[test]
#[expect(
    clippy::too_many_lines,
    reason = "end-to-end test covering custom locale mix, custom JSON file, coverage and preview"
)]
fn kit_iso_custom_mix_and_custom_locale_file_and_preview() {
    let dir = tempfile::tempdir().unwrap();
    assert!(
        run(dir.path(), &["init", "euro-set", "--template", "tkl"])
            .status
            .success()
    );

    // Custom multi-region combination: UK + FR + IT.
    let mix = run(
        dir.path(),
        &[
            "kit",
            "iso",
            "uk",
            "fr",
            "it",
            "--project",
            "euro-set",
            "--name",
            "UK FR IT",
            "--id",
            "uk-fr-it",
            "--json",
        ],
    );
    assert!(
        mix.status.success(),
        "{}",
        String::from_utf8_lossy(&mix.stderr)
    );
    let mix_json = json(&mix);
    assert_eq!(mix_json["id"], "uk-fr-it");

    // Verify coverage on FR and IT and render a localized FR preview.
    for loc in ["uk", "fr", "it"] {
        let cov = run(
            dir.path(),
            &[
                "coverage",
                "euro-set",
                "--layout",
                "example:tkl-iso",
                "--locale",
                loc,
                "--json",
            ],
        );
        assert!(
            cov.status.success(),
            "{loc}: {}",
            String::from_utf8_lossy(&cov.stderr)
        );
    }

    let preview = run(
        dir.path(),
        &[
            "preview",
            "euro-set",
            "-o",
            "out-fr",
            "--layout",
            "example:tkl-iso",
            "--locale",
            "fr",
            "--json",
        ],
    );
    assert!(
        preview.status.success(),
        "{}",
        String::from_utf8_lossy(&preview.stderr)
    );
    let prev_json = json(&preview);
    let first = &prev_json["previews"][0];
    assert_eq!(first["totals"]["as_designed"], first["totals"]["seats"]);
    assert!(dir.path().join(first["png"].as_str().unwrap()).exists());

    // Custom locale JSON file ("whatever ISO really").
    let ro_path = dir.path().join("euro-set/locales/ro.json");
    fs::create_dir_all(ro_path.parent().unwrap()).unwrap();
    fs::write(
        &ro_path,
        r#"{
            "schema_version": 1,
            "name": "Romanian",
            "base": "iso",
            "keys": {
                "[": "text:Ă",
                "]": "text:Î",
                ";": "text:Ș",
                "'": "text:Ț",
                "ISO #": "text:Â",
                "ISO \\": "< >"
            }
        }"#,
    )
    .unwrap();
    let add_ro = run(
        dir.path(),
        &[
            "kit",
            "iso",
            "--locale-file",
            ro_path.to_str().unwrap(),
            "--project",
            "euro-set",
            "--json",
        ],
    );
    assert!(
        add_ro.status.success(),
        "{}",
        String::from_utf8_lossy(&add_ro.stderr)
    );
    let ro_json = json(&add_ro);
    // Physical ISO keys + < > were already supplied by uk-fr-it, so deduplication skips them!
    assert!(ro_json["duplicates_skipped"].as_u64().unwrap() >= 4);

    let cov_ro = run(
        dir.path(),
        &[
            "coverage",
            "euro-set",
            "--layout",
            "example:tkl-iso",
            "--locale",
            ro_path.to_str().unwrap(),
            "--json",
        ],
    );
    assert!(
        cov_ro.status.success(),
        "{}",
        String::from_utf8_lossy(&cov_ro.stderr)
    );
}

#[test]
fn init_with_iso_bootstraps_valid_localized_project() {
    let dir = tempfile::tempdir().unwrap();
    let out = run(
        dir.path(),
        &[
            "init",
            "de-set",
            "--template",
            "tkl",
            "--iso",
            "de",
            "--json",
        ],
    );
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let val = run(dir.path(), &["validate", "de-set", "--json"]);
    assert!(
        val.status.success(),
        "{}",
        String::from_utf8_lossy(&val.stderr)
    );
}

#[test]
fn init_default_minimal_template_with_iso_validates_cleanly() {
    let dir = tempfile::tempdir().unwrap();
    let out = run(dir.path(), &["init", "min-de", "--iso", "de", "--json"]);
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let val = run(dir.path(), &["validate", "min-de", "--json"]);
    assert!(
        val.status.success(),
        "{}",
        String::from_utf8_lossy(&val.stderr)
    );
    let keyset: Value =
        serde_json::from_str(&fs::read_to_string(dir.path().join("min-de/keyset.json")).unwrap())
            .unwrap();
    assert!(keyset.get("placements").is_none());
}

#[test]
fn kit_iso_json_contract_matches_documented_fields() {
    let dir = tempfile::tempdir().unwrap();
    assert!(
        run(dir.path(), &["init", "my-set", "--template", "tkl"])
            .status
            .success()
    );

    let expected_keys = vec![
        "added_to_keyset",
        "duplicates_skipped",
        "file",
        "full",
        "id",
        "iso_mods",
        "keys",
        "locales",
        "name",
        "styles",
    ];

    let proj_out = run(
        dir.path(),
        &[
            "kit",
            "iso",
            "de",
            "--project",
            "my-set",
            "--iso-mods",
            "both",
            "--json",
        ],
    );
    assert!(
        proj_out.status.success(),
        "{}",
        String::from_utf8_lossy(&proj_out.stderr)
    );
    let proj_json = json(&proj_out);
    let mut keys: Vec<&str> = proj_json
        .as_object()
        .unwrap()
        .keys()
        .map(String::as_str)
        .collect();
    keys.sort_unstable();
    assert_eq!(keys, expected_keys);
    assert_eq!(proj_json["id"], "de");
    assert_eq!(proj_json["full"], false);
    assert_eq!(proj_json["iso_mods"], "both");
    assert_eq!(proj_json["added_to_keyset"], true);

    let standalone_out = run(
        dir.path(),
        &[
            "kit",
            "iso",
            "fr",
            "--full",
            "--iso-mods",
            "none",
            "-o",
            "fr-full.json",
            "--json",
        ],
    );
    assert!(
        standalone_out.status.success(),
        "{}",
        String::from_utf8_lossy(&standalone_out.stderr)
    );
    let standalone_json = json(&standalone_out);
    let mut standalone_keys: Vec<&str> = standalone_json
        .as_object()
        .unwrap()
        .keys()
        .map(String::as_str)
        .collect();
    standalone_keys.sort_unstable();
    assert_eq!(standalone_keys, expected_keys);
    assert_eq!(standalone_json["id"], "fr-full");
    assert_eq!(standalone_json["full"], true);
    assert_eq!(standalone_json["iso_mods"], "none");
    assert_eq!(standalone_json["added_to_keyset"], false);
    assert_eq!(standalone_json["duplicates_skipped"], 0);
}

#[test]
fn preview_locale_override_on_localized_placement_avoids_double_localization_and_searches_all_kits()
{
    let dir = tempfile::tempdir().unwrap();
    assert!(
        run(
            dir.path(),
            &["init", "multi-iso", "--template", "tkl", "--iso", "de"],
        )
        .status
        .success()
    );

    // Give the `iso-de` placement a distinct case colour override so we can verify it is preserved.
    let keyset_path = dir.path().join("multi-iso/keyset.json");
    let mut keyset_json: Value =
        serde_json::from_str(&fs::read_to_string(&keyset_path).unwrap()).unwrap();
    keyset_json["placements"]["iso-de"]["case"] = serde_json::json!("#123456");
    fs::write(
        &keyset_path,
        serde_json::to_string_pretty(&keyset_json).unwrap(),
    )
    .unwrap();

    // Add an FR kit to the project (not listed in `iso-de`'s `kits`).
    let add_fr = run(
        dir.path(),
        &["kit", "iso", "fr", "--project", "multi-iso", "--json"],
    );
    assert!(
        add_fr.status.success(),
        "{}",
        String::from_utf8_lossy(&add_fr.stderr)
    );

    // Preview the localized `iso-de` placement overridden with `--locale fr`.
    let prev = run(
        dir.path(),
        &[
            "preview",
            "multi-iso",
            "-o",
            "out-fr",
            "--layout",
            "iso-de",
            "--locale",
            "fr",
            "--json",
        ],
    );
    assert!(
        prev.status.success(),
        "{}",
        String::from_utf8_lossy(&prev.stderr)
    );
    let body = json(&prev);
    let previews = body["previews"].as_array().unwrap();
    assert_eq!(previews.len(), 1);
    let first = &previews[0];
    assert_eq!(first["layout"], "TKL ISO (French AZERTY)");
    assert_eq!(first["totals"]["as_designed"], first["totals"]["seats"]);
    assert_eq!(first["totals"]["missing"], 0);
    let svg = fs::read_to_string(dir.path().join(first["svg"].as_str().unwrap())).unwrap();
    assert!(
        svg.to_ascii_lowercase().contains("#123456"),
        "expected placement case colour override to be preserved in SVG"
    );

    // Also preview by LayoutRef when a localized placement exists on that layout.
    let prev_ref = run(
        dir.path(),
        &[
            "preview",
            "multi-iso",
            "-o",
            "out-fr-ref",
            "--layout",
            "example:tkl-iso",
            "--locale",
            "fr",
            "--json",
        ],
    );
    assert!(
        prev_ref.status.success(),
        "{}",
        String::from_utf8_lossy(&prev_ref.stderr)
    );
    let ref_body = json(&prev_ref);
    let ref_first = &ref_body["previews"][0];
    assert_eq!(ref_first["layout"], "TKL ISO (French AZERTY)");
    assert_eq!(
        ref_first["totals"]["as_designed"],
        ref_first["totals"]["seats"]
    );
}

#[test]
fn kit_iso_rejects_unknown_custom_locale_legends_before_writing() {
    let dir = tempfile::tempdir().unwrap();
    assert!(
        run(dir.path(), &["init", "proj", "--template", "tkl"])
            .status
            .success()
    );

    let keyset_path = dir.path().join("proj/keyset.json");
    let before = fs::read_to_string(&keyset_path).unwrap();

    // Unknown legend rejected with --project without touching disk.
    let bad_locale = dir.path().join("bad.json");
    fs::write(
        &bad_locale,
        r#"{
            "schema_version": 1,
            "name": "Bad Locale",
            "keys": { "[": "NotARealLegend" }
        }"#,
    )
    .unwrap();
    let bad_proj = run(
        dir.path(),
        &[
            "kit",
            "iso",
            "--locale-file",
            bad_locale.to_str().unwrap(),
            "--project",
            "proj",
            "--json",
        ],
    );
    assert_eq!(bad_proj.status.code(), Some(2));
    let bad_json = json(&bad_proj);
    assert_eq!(bad_json["ok"], false);
    assert_eq!(bad_json["errors"][0]["code"], "unknown-legend");
    assert!(!dir.path().join("proj/kits/bad.json").exists());
    assert_eq!(fs::read_to_string(&keyset_path).unwrap(), before);

    // Unknown legend rejected in standalone -o mode without writing output file.
    let standalone_target = dir.path().join("out-bad.json");
    let bad_out = run(
        dir.path(),
        &[
            "kit",
            "iso",
            "--locale-file",
            bad_locale.to_str().unwrap(),
            "-o",
            standalone_target.to_str().unwrap(),
            "--json",
        ],
    );
    assert_eq!(bad_out.status.code(), Some(2));
    assert_eq!(json(&bad_out)["errors"][0]["code"], "unknown-legend");
    assert!(!standalone_target.exists());
}

#[test]
fn kit_iso_accepts_project_custom_legends_only_with_project() {
    let dir = tempfile::tempdir().unwrap();
    assert!(
        run(dir.path(), &["init", "proj", "--template", "tkl"])
            .status
            .success()
    );

    let keyset_path = dir.path().join("proj/keyset.json");
    let mut keyset_val: Value =
        serde_json::from_str(&fs::read_to_string(&keyset_path).unwrap()).unwrap();
    keyset_val["legends"] = serde_json::json!({
        "MyGlyph": { "text": "MG" }
    });
    fs::write(
        &keyset_path,
        serde_json::to_string_pretty(&keyset_val).unwrap(),
    )
    .unwrap();

    let custom_locale = dir.path().join("custom.json");
    fs::write(
        &custom_locale,
        r#"{
            "schema_version": 1,
            "name": "Custom Locale",
            "keys": { "[": "MyGlyph" }
        }"#,
    )
    .unwrap();

    // Standalone -o has no project legends, so `MyGlyph` is rejected without writing.
    let custom_standalone = run(
        dir.path(),
        &[
            "kit",
            "iso",
            "--locale-file",
            custom_locale.to_str().unwrap(),
            "-o",
            "out-custom.json",
            "--json",
        ],
    );
    assert_eq!(custom_standalone.status.code(), Some(2));
    assert!(!dir.path().join("out-custom.json").exists());

    // With --project, `MyGlyph` is recognized and the resulting project validates cleanly.
    let custom_proj = run(
        dir.path(),
        &[
            "kit",
            "iso",
            "--locale-file",
            custom_locale.to_str().unwrap(),
            "--project",
            "proj",
            "--json",
        ],
    );
    assert!(
        custom_proj.status.success(),
        "{}",
        String::from_utf8_lossy(&custom_proj.stderr)
    );
    let val = run(dir.path(), &["validate", "proj", "--json"]);
    assert!(
        val.status.success(),
        "{}",
        String::from_utf8_lossy(&val.stderr)
    );
}

#[test]
fn kit_iso_deduplicates_slugs_and_checks_ids_case_insensitively() {
    let dir = tempfile::tempdir().unwrap();
    assert!(
        run(dir.path(), &["init", "s1", "--template", "tkl"])
            .status
            .success()
    );
    assert!(
        run(dir.path(), &["init", "s2", "--template", "tkl"])
            .status
            .success()
    );

    // Repeated locale yields slug `uk`, not `uk-uk`.
    let dup_uk = run(
        dir.path(),
        &["kit", "iso", "uk", "uk", "--project", "s1", "--json"],
    );
    assert!(
        dup_uk.status.success(),
        "{}",
        String::from_utf8_lossy(&dup_uk.stderr)
    );
    let dup_uk_json = json(&dup_uk);
    assert_eq!(dup_uk_json["id"], "uk");
    assert_eq!(dup_uk_json["locales"], serde_json::json!(["uk"]));

    // Bundle + subset locale yields slug `nordeuk`, not `nordeuk-uk`.
    let bundle_sub = run(
        dir.path(),
        &["kit", "iso", "nordeuk", "uk", "--project", "s2", "--json"],
    );
    assert!(
        bundle_sub.status.success(),
        "{}",
        String::from_utf8_lossy(&bundle_sub.stderr)
    );
    assert_eq!(json(&bundle_sub)["id"], "nordeuk");

    // Case-insensitive duplicate kit IDs are rejected without touching disk.
    let keyset_path = dir.path().join("s1/keyset.json");
    let uk_kit_path = dir.path().join("s1/kits/uk.json");
    let base_kit_path = dir.path().join("s1/kits/base.json");
    let kits_dir = dir.path().join("s1/kits");
    let list_kit_files = || -> Vec<String> {
        let mut names: Vec<String> = fs::read_dir(&kits_dir)
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        names.sort();
        names
    };
    let before = fs::read_to_string(&keyset_path).unwrap();
    let uk_before = fs::read_to_string(&uk_kit_path).unwrap();
    let base_before = fs::read_to_string(&base_kit_path).unwrap();
    let kit_files_before = list_kit_files();
    for colliding_id in ["UK", "BASE"] {
        let out = run(
            dir.path(),
            &[
                "kit",
                "iso",
                "fr",
                "--project",
                "s1",
                "--id",
                colliding_id,
                "--json",
            ],
        );
        assert_eq!(out.status.code(), Some(2), "{colliding_id}");
        assert_eq!(json(&out)["errors"][0]["code"], "duplicate-kit");
        assert_eq!(list_kit_files(), kit_files_before, "{colliding_id}");
    }
    assert_eq!(fs::read_to_string(&keyset_path).unwrap(), before);
    assert_eq!(fs::read_to_string(&uk_kit_path).unwrap(), uk_before);
    assert_eq!(fs::read_to_string(&base_kit_path).unwrap(), base_before);
}

#[test]
fn kit_iso_validates_kit_name_in_project_before_writing() {
    let dir = tempfile::tempdir().unwrap();
    assert!(
        run(dir.path(), &["init", "named", "--template", "tkl"])
            .status
            .success()
    );
    let keyset_path = dir.path().join("named/keyset.json");
    let before = fs::read_to_string(&keyset_path).unwrap();

    for (bad_name, expected_code) in [
        ("   ", "bad-name"),
        ("DE/AT", "bad-name"),
        ("base", "duplicate-name"),
        ("overview", "duplicate-name"),
    ] {
        let out = run(
            dir.path(),
            &[
                "kit",
                "iso",
                "de",
                "--project",
                "named",
                "--name",
                bad_name,
                "--json",
            ],
        );
        assert_eq!(out.status.code(), Some(2), "name={bad_name:?}");
        assert_eq!(
            json(&out)["errors"][0]["code"],
            expected_code,
            "name={bad_name:?}"
        );
        assert!(!dir.path().join("named/kits/de.json").exists());
        assert_eq!(fs::read_to_string(&keyset_path).unwrap(), before);
    }
}

#[test]
fn relative_locale_paths_fall_back_to_project_folder_from_other_cwd() {
    let dir = tempfile::tempdir().unwrap();
    let project_parent = dir.path().join("projects");
    let other_cwd = dir.path().join("elsewhere");
    fs::create_dir_all(&project_parent).unwrap();
    fs::create_dir_all(&other_cwd).unwrap();

    assert!(
        run(&project_parent, &["init", "ro-set", "--template", "tkl"])
            .status
            .success()
    );
    let ro_file = project_parent.join("ro-set/locales/ro.json");
    fs::create_dir_all(ro_file.parent().unwrap()).unwrap();
    fs::write(
        &ro_file,
        r#"{
            "schema_version": 1,
            "name": "Romanian",
            "base": "iso",
            "keys": {
                "[": "key:Ă",
                "]": "key:Î",
                ";": "key:Ș",
                "'": "key:Ț",
                "ISO #": "key:Â",
                "ISO \\": "< >"
            }
        }"#,
    )
    .unwrap();

    let project_rel = "../projects/ro-set";

    // Run `kit iso` from `other_cwd` with project-relative `--locale-file locales/ro.json`.
    let add = run(
        &other_cwd,
        &[
            "kit",
            "iso",
            "--locale-file",
            "locales/ro.json",
            "--project",
            project_rel,
            "--json",
        ],
    );
    assert!(
        add.status.success(),
        "{}",
        String::from_utf8_lossy(&add.stderr)
    );

    // Run `coverage` from `other_cwd` with project-relative `--locale locales/ro.json`.
    let cov = run(
        &other_cwd,
        &[
            "coverage",
            project_rel,
            "--layout",
            "example:tkl-iso",
            "--locale",
            "locales/ro.json",
            "--json",
        ],
    );
    assert!(
        cov.status.success(),
        "{}",
        String::from_utf8_lossy(&cov.stderr)
    );
    assert_eq!(json(&cov)["ok"], true);

    // Run `preview` from `other_cwd` with project-relative `--locale locales/ro.json`.
    let prev = run(
        &other_cwd,
        &[
            "preview",
            project_rel,
            "-o",
            "out-ro",
            "--layout",
            "example:tkl-iso",
            "--locale",
            "locales/ro.json",
            "--json",
        ],
    );
    assert!(
        prev.status.success(),
        "{}",
        String::from_utf8_lossy(&prev.stderr)
    );
    let first = &json(&prev)["previews"][0];
    assert_eq!(first["layout"], "TKL ISO (Romanian)");
    assert_eq!(first["totals"]["as_designed"], first["totals"]["seats"]);
}

#[test]
fn uppercase_and_mixed_case_locales_work_across_kit_coverage_and_preview() {
    let dir = tempfile::tempdir().unwrap();
    assert!(
        run(dir.path(), &["init", "case-set", "--template", "tkl"])
            .status
            .success()
    );

    let add = run(
        dir.path(),
        &["kit", "iso", "DE", "--project", "case-set", "--json"],
    );
    assert!(
        add.status.success(),
        "{}",
        String::from_utf8_lossy(&add.stderr)
    );
    assert_eq!(json(&add)["id"], "de");

    let cov = run(
        dir.path(),
        &[
            "coverage",
            "case-set",
            "--layout",
            "example:tkl-iso",
            "--locale",
            "DE",
            "--json",
        ],
    );
    assert!(
        cov.status.success(),
        "{}",
        String::from_utf8_lossy(&cov.stderr)
    );
    assert_eq!(json(&cov)["ok"], true);

    let prev = run(
        dir.path(),
        &[
            "preview",
            "case-set",
            "-o",
            "out-de",
            "--layout",
            "example:tkl-iso",
            "--locale",
            "DE",
            "--json",
        ],
    );
    assert!(
        prev.status.success(),
        "{}",
        String::from_utf8_lossy(&prev.stderr)
    );
    let first = &json(&prev)["previews"][0];
    assert_eq!(first["layout"], "TKL ISO (German ISO)");
    assert_eq!(first["totals"]["as_designed"], first["totals"]["seats"]);

    // Mixed-case bundle works in `kit iso` and `coverage`.
    assert!(
        run(dir.path(), &["init", "bundle-set", "--template", "tkl"])
            .status
            .success()
    );
    let add_bundle = run(
        dir.path(),
        &["kit", "iso", "NorDeUK", "--project", "bundle-set", "--json"],
    );
    assert!(
        add_bundle.status.success(),
        "{}",
        String::from_utf8_lossy(&add_bundle.stderr)
    );
    let cov_bundle = run(
        dir.path(),
        &[
            "coverage",
            "bundle-set",
            "--layout",
            "example:tkl-iso",
            "--locale",
            "NorDeUK",
            "--json",
        ],
    );
    assert!(
        cov_bundle.status.success(),
        "{}",
        String::from_utf8_lossy(&cov_bundle.stderr)
    );
    assert_eq!(json(&cov_bundle)["reports"].as_array().unwrap().len(), 5);
}

#[test]
fn schema_help_mentions_all_five_schemas() {
    let dir = tempfile::tempdir().unwrap();
    let out = run(dir.path(), &["schema", "--help"]);
    assert!(out.status.success());
    let help = String::from_utf8_lossy(&out.stdout);
    assert!(help.contains("default: all five"), "{help}");
}
