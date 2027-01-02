//! `fusio preview` writes a picture of each kit and keyboard, and says which.

use std::fs;
use std::path::Path;
use std::process::{Command, Output};

use serde_json::{Value, json};
use tempfile::TempDir;

/// Run in a folder.
fn fusio(folder: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_fusio"))
        .current_dir(folder)
        .args(args)
        .output()
        .expect("fusio runs")
}

/// A folder with the project `keys` in it.
fn init(template: &str) -> TempDir {
    let folder = tempfile::tempdir().unwrap();
    let out = fusio(folder.path(), &["init", "keys", "--template", template]);
    assert_eq!(out.status.code(), Some(0));
    folder
}

/// The exit code and the JSON of `fusio preview keys -o out --json` with more arguments.
fn preview(folder: &Path, more: &[&str]) -> (Option<i32>, Value) {
    let mut args = vec!["preview", "keys", "-o", "out", "--json"];
    args.extend(more);
    let out = fusio(folder, &args);
    let report = serde_json::from_slice(&out.stdout).expect("JSON on stdout");
    (out.status.code(), report)
}

/// The names of the files in the folder `out`.
fn written(folder: &Path) -> Vec<String> {
    let files = fs::read_dir(folder.join("out")).unwrap();
    let names = files.map(|file| file.unwrap().file_name().into_string().unwrap());
    let mut names: Vec<String> = names.collect();
    names.sort();
    names
}

#[test]
fn every_kit_and_the_whole_sheet_have_two_files() {
    let folder = init("tkl");
    let (exit, report) = preview(folder.path(), &[]);
    assert_eq!(exit, Some(0));
    let files = [
        "kit_base.png",
        "kit_base.svg",
        "kit_numpad.png",
        "kit_numpad.svg",
        "kits.png",
        "kits.svg",
    ];
    assert_eq!(written(folder.path()), files);

    let previews = report["previews"].as_array().unwrap();
    let kits: Vec<_> = previews.iter().map(|preview| &preview["kits"]).collect();
    assert_eq!(
        kits,
        [
            &json!(["base"]),
            &json!(["numpad"]),
            &json!(["base", "numpad"])
        ]
    );
    for preview in previews {
        for kind in ["svg", "png"] {
            let bytes = fs::read(folder.path().join(preview[kind].as_str().unwrap())).unwrap();
            assert_eq!(preview["bytes"][kind], json!(bytes.len()));
        }
    }
}

#[test]
fn the_summary_names_the_files() {
    let folder = init("minimal");
    let out = fusio(folder.path(), &["preview", "keys", "-o", "out"]);
    assert_eq!(out.status.code(), Some(0));
    assert!(out.stderr.is_empty(), "nothing went wrong");
    let text = String::from_utf8(out.stdout).unwrap();
    let png = Path::new("out").join("kit_base.png");
    assert!(text.starts_with(&png.display().to_string()), "{text}");
}

#[test]
fn one_kit_alone() {
    let folder = init("tkl");
    let (exit, report) = preview(folder.path(), &["--kit", "numpad"]);
    assert_eq!(exit, Some(0));
    assert_eq!(report["previews"].as_array().unwrap().len(), 1);
    assert_eq!(written(folder.path()), ["kit_numpad.png", "kit_numpad.svg"]);
}

#[test]
fn an_unknown_kit_is_a_problem_that_names_the_others() {
    let folder = init("tkl");
    let (exit, report) = preview(folder.path(), &["--kit", "numpda"]);
    assert_eq!(exit, Some(2));
    let error = &report["errors"][0];
    assert_eq!(error["code"], "unknown-kit");
    let message = error["message"].as_str().unwrap();
    assert!(message.contains("did you mean 'numpad'?"), "{message}");
    assert!(!folder.path().join("out").exists());
}

/// A project with two placements on the example board, one of them without gaps.
fn with_placements() -> TempDir {
    let folder = init("tkl");
    let file = folder.path().join("keys/keyset.json");
    let mut keyset: Value = serde_json::from_str(&fs::read_to_string(&file).unwrap()).unwrap();
    keyset["placements"] = json!({
        "bare": {"layout": "example:tkl-iso", "kits": ["base"]},
        "desk": {"layout": "example:tkl-iso", "kits": ["base"], "fill": "mod"},
    });
    fs::write(&file, keyset.to_string()).unwrap();
    folder
}

/// What the previews are of: their placement, layout and how many seats lack a cap.
fn keyboards(report: &Value) -> Vec<(Value, Value, Value)> {
    let previews = report["previews"].as_array().unwrap().iter();
    let boards = previews.filter(|preview| !preview["layout"].is_null());
    let field = |preview: &Value| {
        (
            preview["placement"].clone(),
            preview["layout"].clone(),
            preview["totals"]["missing"].clone(),
        )
    };
    boards.map(field).collect()
}

#[test]
fn every_placement_is_a_keyboard() {
    let folder = with_placements();
    let (exit, report) = preview(folder.path(), &[]);
    assert_eq!(exit, Some(0), "a seat without a cap is no error");
    let expected = [
        (json!("bare"), json!("TKL ISO"), json!(3)),
        (json!("desk"), json!("TKL ISO"), json!(0)),
    ];
    assert_eq!(keyboards(&report), expected);
    assert_eq!(report["previews"].as_array().unwrap().len(), 5);
    let files = written(folder.path());
    for name in ["layout_desk.svg", "layout_bare.png"] {
        assert!(files.contains(&name.to_owned()), "{files:?}");
    }

    let out = fusio(folder.path(), &["preview", "keys", "-o", "out"]);
    let text = String::from_utf8(out.stdout).unwrap();
    for line in [
        "  TKL ISO: all 88 seats have a cap, 1 of them with another legend than the keyboard has, 1 of them sculpted for another row, 3 of them in no kit and made up by the placement\n",
        "  TKL ISO: 85 of 88 seats have a cap, 1 of them with another legend than the keyboard has, 1 of them sculpted for another row\n",
    ] {
        assert!(text.contains(line), "{text}");
    }
}

#[test]
fn a_cap_with_another_legend_is_counted() {
    let folder = with_placements();
    let seat = |x: u32, legends: &[&str]| json!({"x": x, "y": 0, "row": "R1", "accepted_legends": legends});
    let seats = [seat(0, &["Esc"]), seat(1, &["Lower", "F1"])];
    let board = json!({"schema_version": 1, "name": "Own", "seats": seats});
    std::fs::write(folder.path().join("own.json"), board.to_string()).unwrap();
    let out = fusio(
        folder.path(),
        &["preview", "keys", "-o", "out", "--layout", "own.json"],
    );
    let text = String::from_utf8(out.stdout).unwrap();
    let line =
        "  Own: all 2 seats have a cap, 1 of them with another legend than the keyboard has\n";
    assert!(text.contains(line), "{text}");
}

#[test]
fn a_keyboard_alone_by_its_placement_or_its_layout() {
    let folder = with_placements();
    let named = |layout: &str| {
        let (exit, report) = preview(folder.path(), &["--layout", layout]);
        assert_eq!(exit, Some(0), "{layout}");
        assert_eq!(
            report["previews"].as_array().unwrap().len(),
            keyboards(&report).len()
        );
        keyboards(&report)
            .into_iter()
            .map(|(placement, ..)| placement)
            .collect::<Vec<_>>()
    };
    assert_eq!(named("bare"), [json!("bare")]);
    assert_eq!(named("example:tkl-iso"), [json!("bare"), json!("desk")]);

    // No placement is on this one, so all kits can give it caps.
    let own = json!({"schema_version": 1, "name": "Two Keys", "seats": [
        {"x": 0, "y": 0, "row": "R1", "accepted_legends": ["Num Lock"]},
        {"x": 1, "y": 0, "row": "R1", "accepted_legends": ["Esc"]},
    ]});
    fs::write(folder.path().join("two.json"), own.to_string()).unwrap();
    let (exit, report) = preview(folder.path(), &["--layout", "two.json"]);
    assert_eq!(exit, Some(0));
    assert_eq!(report["previews"][0]["kits"], json!(["base", "numpad"]));
    assert_eq!(report["previews"][0]["totals"]["missing"], 0);
    assert!(written(folder.path()).contains(&"layout_two-keys.png".to_owned()));
}

#[test]
fn an_unknown_layout_is_a_problem_that_names_what_there_is() {
    let folder = with_placements();
    let (exit, report) = preview(folder.path(), &["--layout", "dekc"]);
    assert_eq!(exit, Some(2));
    assert_eq!(report["errors"][0]["code"], "unknown-layout");
    let message = report["errors"][0]["message"].as_str().unwrap();
    for known in ["example:hhkb-7u", "bare, desk"] {
        assert!(message.contains(known), "{message}");
    }
    let (exit, report) = preview(folder.path(), &["--layout", "none.json"]);
    assert_eq!(
        (exit, &report["errors"][0]["code"]),
        (Some(2), &json!("missing-file"))
    );
}

/// All files written under `out`, as relative paths with forward slashes.
fn written_tree(folder: &Path) -> Vec<String> {
    fn walk(root: &Path, dir: &Path, out: &mut Vec<String>) {
        for entry in fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                walk(root, &path, out);
            } else {
                let rel = path.strip_prefix(root).unwrap();
                let rel = rel
                    .components()
                    .map(|c| c.as_os_str().to_string_lossy())
                    .collect::<Vec<_>>()
                    .join("/");
                out.push(rel);
            }
        }
    }
    let root = folder.join("out");
    let mut out = Vec::new();
    if root.exists() {
        walk(&root, &root, &mut out);
    }
    out.sort();
    out
}

/// A minimal project with two named colourways.
fn with_colourways() -> TempDir {
    let folder = init("minimal");
    let file = folder.path().join("keys/keyset.json");
    let mut keyset: Value = serde_json::from_str(&fs::read_to_string(&file).unwrap()).unwrap();
    keyset["colourways"] = json!({
        "night": {
            "palette": {
                "Charcoal": "#2B3038",
                "Midnight": "#1D2127",
                "Cream": "#E6E1D6",
                "Amber": "#E8963A",
            },
            "styles": {
                "alpha": {"cap": "Charcoal", "legend": "Cream"},
                "mod": {"cap": "Midnight", "legend": "Cream"},
                "accent": {"cap": "Amber", "legend": "Midnight"},
            },
            "backdrop": "#14171B",
        },
        "forest": {
            "palette": {"Lagoon": "#354F3E", "Clay": "#C98B32"},
        },
    });
    fs::write(&file, keyset.to_string()).unwrap();
    folder
}

#[test]
fn colourways_draw_each_into_its_subfolder_and_a_comparison_at_root() {
    let folder = with_colourways();
    let (exit, report) = preview(folder.path(), &[]);
    assert_eq!(exit, Some(0));
    assert_eq!(
        written_tree(folder.path()),
        [
            "compare_kit_base.png",
            "compare_kit_base.svg",
            "default/kit_base.png",
            "default/kit_base.svg",
            "forest/kit_base.png",
            "forest/kit_base.svg",
            "night/kit_base.png",
            "night/kit_base.svg",
        ]
    );
    let previews = report["previews"].as_array().unwrap();
    assert_eq!(previews.len(), 4);
    assert_eq!(previews[0]["colourway"], json!("default"));
    assert_eq!(previews[1]["colourway"], json!("forest"));
    assert_eq!(previews[2]["colourway"], json!("night"));
    assert_eq!(
        previews[3]["colourways"],
        json!(["default", "forest", "night"])
    );
    // Individual previews differ across colourways.
    let default_svg = fs::read_to_string(folder.path().join("out/default/kit_base.svg")).unwrap();
    let night_svg = fs::read_to_string(folder.path().join("out/night/kit_base.svg")).unwrap();
    assert_ne!(default_svg, night_svg);
}

#[test]
fn colourway_and_compare_flags_filter_what_is_written() {
    let folder = with_colourways();

    // One colourway: only its subfolder, no comparison sheet.
    let (exit, report) = preview(folder.path(), &["--colourway", "night"]);
    assert_eq!(exit, Some(0));
    assert_eq!(report["previews"].as_array().unwrap().len(), 1);
    assert_eq!(report["previews"][0]["colourway"], json!("night"));
    assert_eq!(
        written_tree(folder.path()),
        ["night/kit_base.png", "night/kit_base.svg"]
    );

    // Compare only, with two specific colourways (and a repeated name deduplicated).
    fs::remove_dir_all(folder.path().join("out")).unwrap();
    let (exit, report) = preview(
        folder.path(),
        &[
            "--compare",
            "--colourway",
            "default",
            "--colourway",
            "forest",
            "--colourway",
            "default",
        ],
    );
    assert_eq!(exit, Some(0));
    assert_eq!(report["previews"].as_array().unwrap().len(), 1);
    assert_eq!(
        report["previews"][0]["colourways"],
        json!(["default", "forest"])
    );
    assert_eq!(
        written_tree(folder.path()),
        ["compare_kit_base.png", "compare_kit_base.svg"]
    );

    // Compare works with --layout too.
    fs::remove_dir_all(folder.path().join("out")).unwrap();
    let (exit, report) = preview(folder.path(), &["--compare", "--layout", "example:hhkb-7u"]);
    assert_eq!(exit, Some(0));
    assert_eq!(
        written_tree(folder.path()),
        ["compare_layout_hhkb-7u.png", "compare_layout_hhkb-7u.svg"]
    );
    assert_eq!(report["previews"][0]["layout"], json!("HHKB 7u"));
    assert_eq!(
        report["previews"][0]["colourways"],
        json!(["default", "forest", "night"])
    );
}

#[test]
fn bad_colourway_and_compare_arguments_are_validation_errors() {
    let folder = with_colourways();

    // Unknown colourway suggests a close name.
    let (exit, report) = preview(folder.path(), &["--colourway", "nigt"]);
    assert_eq!(exit, Some(2));
    assert_eq!(report["errors"][0]["code"], "unknown-colourway");
    let message = report["errors"][0]["message"].as_str().unwrap();
    assert!(message.contains("did you mean 'night'?"), "{message}");
    assert!(!folder.path().join("out").exists());

    // --compare with only one colourway fails.
    let (exit, report) = preview(folder.path(), &["--compare", "--colourway", "night"]);
    assert_eq!(exit, Some(2));
    assert_eq!(report["errors"][0]["code"], "not-enough-colourways");

    // --compare on a keyset without any colourways fails.
    let plain = init("minimal");
    let (exit, report) = preview(plain.path(), &["--compare"]);
    assert_eq!(exit, Some(2));
    assert_eq!(report["errors"][0]["code"], "not-enough-colourways");
}
