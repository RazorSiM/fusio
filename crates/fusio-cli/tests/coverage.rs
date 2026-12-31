//! `fusio coverage` says which seats have no cap, in both forms and in its exit code.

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

fn coverage(folder: &Path, layout: &str) -> (Option<i32>, Value) {
    let out = fusio(folder, &["coverage", "keys", "--layout", layout, "--json"]);
    let report = serde_json::from_slice(&out.stdout).expect("JSON on stdout");
    (out.status.code(), report)
}

/// The exit code and the problems as `(file, code)`.
fn problems(folder: &Path, layout: &str) -> (Option<i32>, Vec<(String, String)>) {
    let (exit, report) = coverage(folder, layout);
    let errors = report["errors"].as_array().unwrap().iter();
    let field = |error: &Value, name: &str| error[name].as_str().unwrap().to_owned();
    let errors = errors.map(|error| (field(error, "file"), field(error, "code")));
    (exit, errors.collect())
}

/// Change a JSON file.
fn edit(file: &Path, change: impl FnOnce(&mut Value)) {
    let mut json = serde_json::from_str(&fs::read_to_string(file).unwrap()).unwrap();
    change(&mut json);
    fs::write(file, json.to_string()).unwrap();
}

#[test]
fn a_project_that_covers_the_board_is_ok() {
    let folder = init("minimal");
    let (exit, report) = coverage(folder.path(), "example:hhkb-7u");
    assert_eq!((exit, &report["ok"]), (Some(0), &json!(true)));
    let report = &report["reports"][0];
    assert_eq!(report["layout"], "HHKB 7u");
    assert_eq!(
        report["totals"],
        json!({"seats": 60, "as_designed": 60, "could_fit": 0, "wrong_row": 0, "filled": 0,
            "missing": 0})
    );
    let out = fusio(
        folder.path(),
        &["coverage", "keys", "--layout", "example:hhkb-7u"],
    );
    assert_eq!(out.status.code(), Some(0));
    assert_eq!(
        String::from_utf8(out.stdout).unwrap(),
        "HHKB 7u: all 60 seats as designed.\n\nCaps left over: 0 of 60 in base.\n"
    );
}

#[test]
fn missing_caps_are_a_whole_report_and_exit_code_2() {
    let folder = init("tkl");
    let (exit, report) = coverage(folder.path(), "example:hhkb-7u");
    assert_eq!((exit, &report["ok"]), (Some(2), &json!(false)));
    let report = &report["reports"][0];
    assert_eq!(report["seats"].as_array().unwrap().len(), 60);
    assert_eq!(report["totals"]["missing"], 9);
    assert_eq!(
        report["missing"][5],
        json!({"legend": "Win", "or": ["Super"], "cap": "cherry R4 1.5u", "count": 2,
            "seats": ["Win", "Win.2"]})
    );

    let out = fusio(
        folder.path(),
        &["coverage", "keys", "--layout", "example:hhkb-7u"],
    );
    assert_eq!(out.status.code(), Some(2));
    assert!(out.stderr.is_empty(), "it is a report, not an error");
    assert_eq!(
        String::from_utf8(out.stdout).unwrap(),
        "\
HHKB 7u: 50 of 60 seats as designed, 1 could fit, 9 missing.

Missing:
  1 x \\             cherry R1 1u
  1 x Backspace     cherry R2 1.5u
  1 x Shift         cherry R4 1.75u
  1 x Fn            cherry R4 1u
  2 x Alt           cherry R4 1u
  2 x Win or Super  cherry R4 1.5u
  1 x Space         cherry R4 7u convex

Could fit:
  1 x Caps Lock, the board has Ctrl  cherry R3 1.75u

Caps left over: 36 of 87 in base, 17 of 17 in numpad.
"
    );
}

#[test]
fn another_legend_is_ok_and_another_row_is_not() {
    let folder = init("minimal");
    let kit = folder.path().join("keys/kits/base.json");
    let change = |legend: &str, change: &dyn Fn(&mut Value)| {
        edit(&kit, |kit| {
            let mut keys = kit["keys"].as_array_mut().unwrap().iter_mut();
            change(keys.find(|key| key["legend"] == legend).unwrap());
        });
    };
    change("Fn", &|key| key["legend"] = json!("Lower"));
    let (exit, report) = coverage(folder.path(), "example:hhkb-7u");
    assert_eq!((exit, &report["ok"]), (Some(0), &json!(true)));
    assert_eq!(
        report["reports"][0]["could_fit"],
        json!([{"legend": "Fn", "cap": "cherry R4 1u", "count": 1, "seats": ["Fn"],
            "has": {"legend": "Lower", "cap": "cherry R4 1u"}}])
    );
    change("Esc", &|key| key["row"] = json!("R2"));
    let (exit, report) = coverage(folder.path(), "example:hhkb-7u");
    assert_eq!((exit, &report["ok"]), (Some(2), &json!(false)));
    let totals = &report["reports"][0]["totals"];
    assert_eq!(
        (&totals["wrong_row"], &totals["missing"]),
        (&json!(1), &json!(0))
    );
}

#[test]
fn placements_on_the_layout_say_where_its_caps_are_from() {
    let folder = init("tkl");
    edit(&folder.path().join("keys/keyset.json"), |keyset| {
        keyset["placements"] = json!({
            "filled": {"layout": "example:hhkb-7u", "kits": ["base"], "fill": "mod"},
            "pad": {"layout": "example:hhkb-7u", "kits": ["numpad"]},
            "own": {"layout": "layouts/own.json", "kits": ["numpad"]},
        });
    });
    let own = json!({"schema_version": 1, "name": "Own", "seats": [
        {"x": 0, "y": 0, "row": "R1", "accepted_legends": ["Esc"]},
    ]});
    fs::create_dir(folder.path().join("keys/layouts")).unwrap();
    for file in ["keys/layouts/own.json", "other.json"] {
        fs::write(folder.path().join(file), own.to_string()).unwrap();
    }

    let (exit, report) = coverage(folder.path(), "example:hhkb-7u");
    assert_eq!(exit, Some(2));
    let of = |report: &Value| {
        let totals = &report["totals"];
        (
            report["placement"].clone(),
            report["ok"].clone(),
            totals["filled"].clone(),
            totals["missing"].clone(),
        )
    };
    let reports: Vec<_> = report["reports"]
        .as_array()
        .unwrap()
        .iter()
        .map(of)
        .collect();
    assert_eq!(
        reports,
        [
            // The Caps Lock could go where the board has a Ctrl.
            (json!("filled"), json!(true), json!(9), json!(0)),
            (json!("pad"), json!(false), json!(0), json!(60)),
        ]
    );

    // A file is named from the working folder, and is that of the placement if it is the same one.
    let (exit, report) = coverage(folder.path(), "keys/layouts/own.json");
    assert_eq!(
        (exit, &report["reports"][0]["placement"]),
        (Some(2), &json!("own"))
    );
    let (exit, report) = coverage(folder.path(), "other.json");
    assert_eq!(
        (exit, &report["reports"][0]["placement"]),
        (Some(0), &Value::Null)
    );
}

#[test]
fn what_is_no_layout_is_a_problem() {
    let folder = init("minimal");
    let here = folder.path();
    let is = |layout: &str, expected: &[(&str, &str)]| {
        let (exit, found) = problems(here, layout);
        let found: Vec<(&str, &str)> = found.iter().map(|(f, c)| (&**f, &**c)).collect();
        assert_eq!((exit, &found[..]), (Some(2), expected), "{layout}");
    };
    is("example:hhkb-8u", &[("", "unknown-layout")]);
    is("hhkb-7u", &[("", "unknown-layout")]);
    is("none.json", &[("none.json", "missing-file")]);
    fs::write(here.join("torn.json"), "{").unwrap();
    is("torn.json", &[("torn.json", "not-json")]);
    let seat =
        |x: f64, w: f64| json!({"x": x, "y": 0, "w": w, "row": "R1", "accepted_legends": ["A"]});
    let seats = [seat(0.0, 1.0), seat(0.5, 1.0), seat(3.0, 40.0)];
    let bad = json!({"schema_version": 1, "name": "Bad", "seats": seats});
    fs::write(here.join("bad.json"), bad.to_string()).unwrap();
    is(
        "bad.json",
        &[
            ("bad.json", "cap-size-not-allowed"),
            ("bad.json", "overlapping-seats"),
        ],
    );
}
