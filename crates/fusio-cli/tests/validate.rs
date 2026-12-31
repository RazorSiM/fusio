//! `fusio validate` reports a good project's counts, and everything that is wrong with a bad one.

use std::path::Path;
use std::process::{Command, Output};

use serde_json::{Value, json};

#[path = "../../fusio-core/tests/keyset_project/mod.rs"]
mod keyset_project;

use keyset_project::{PROBLEMS, broken, key, keyset, kit, project};

fn validate(project: &Path, more: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_fusio"))
        .arg("validate")
        .arg(project)
        .args(more)
        .output()
        .expect("fusio runs")
}

fn json(out: &Output) -> Value {
    serde_json::from_slice(&out.stdout).expect("JSON on stdout")
}

#[test]
fn a_good_project_is_counted() {
    let keys = json!([key(0.0, "A"), key(1.0, "B"), key(2.0, "F"), key(3.0, "A")]);
    let folder = project(&[
        ("keyset.json", keyset(json!({}))),
        ("kits/base.json", kit("Base", &keys)),
    ]);
    let expected = json!({
        "ok": true,
        "name": "Test",
        "kits": [{"kit": "base", "name": "Base", "keys": 4}],
        "keys": 4,
        "distinct_caps": 2,
        "distinct_legends": 3,
    });
    for path in [folder.path().to_owned(), folder.path().join("keyset.json")] {
        let out = validate(&path, &["--json"]);
        assert_eq!(out.status.code(), Some(0));
        assert_eq!(json(&out), expected);
    }

    let out = validate(folder.path(), &[]);
    let text = String::from_utf8(out.stdout).unwrap();
    assert_eq!(
        text.trim_end(),
        "Test is valid: 1 kit, 4 keys, 2 different caps and 3 different legends."
    );
}

#[test]
fn a_project_with_colourways_lists_them() {
    let keys = json!([key(0.0, "A"), key(1.0, "B")]);
    let colourways = json!({
        "night": {"palette": {"Chalk": "#2B3038"}},
        "moss": {"palette": {"Slate": "#354F3E"}},
    });
    let folder = project(&[
        ("keyset.json", keyset(json!({ "colourways": colourways }))),
        ("kits/base.json", kit("Base", &keys)),
    ]);
    let out = validate(folder.path(), &["--json"]);
    assert_eq!(out.status.code(), Some(0));
    let report = json(&out);
    assert_eq!(report["colourways"], json!(["moss", "night"]));

    let out = validate(folder.path(), &[]);
    assert_eq!(out.status.code(), Some(0));
    let text = String::from_utf8(out.stdout).unwrap();
    assert_eq!(
        text.trim_end(),
        "Test is valid: 1 kit, 2 keys, 1 different cap, 2 different legends and 2 colourways."
    );
}

#[test]
fn every_problem_is_in_one_report() {
    let folder = project(&broken());
    let out = validate(folder.path(), &["--json"]);
    assert_eq!(out.status.code(), Some(2));
    let report = json(&out);
    assert_eq!(report["ok"], false);
    let errors: Vec<(&str, &str, &str)> = report["errors"]
        .as_array()
        .unwrap()
        .iter()
        .map(|error| {
            assert_ne!(error["message"], "");
            let field = |name: &str| error[name].as_str().unwrap();
            (field("file"), field("path"), field("code"))
        })
        .collect();
    assert_eq!(errors, PROBLEMS);

    let out = validate(folder.path(), &[]);
    assert_eq!(out.status.code(), Some(2));
    assert!(out.stdout.is_empty(), "no report without --json");
    let text = String::from_utf8(out.stderr).unwrap();
    assert!(text.contains("did you mean 'alpha'?"), "{text}");
}

#[test]
fn a_seat_that_another_cap_could_fit_is_empty_and_a_wrong_row_is_no_problem() {
    let folder = tempfile::tempdir().unwrap();
    let fusio = |args: &[&str]| {
        let mut command = Command::new(env!("CARGO_BIN_EXE_fusio"));
        command.current_dir(folder.path()).args(args);
        command.output().expect("fusio runs")
    };
    assert!(
        fusio(&["init", "keys", "--template", "minimal"])
            .status
            .success()
    );
    let edit = |file: &str, change: &dyn Fn(&mut Value)| {
        let file = folder.path().join("keys").join(file);
        let mut json = serde_json::from_str(&std::fs::read_to_string(&file).unwrap()).unwrap();
        change(&mut json);
        std::fs::write(file, json.to_string()).unwrap();
    };
    let key = |json: &mut Value, legend: &str, field: &str, value: &str| {
        let mut keys = json["keys"].as_array_mut().unwrap().iter_mut();
        keys.find(|key| key["legend"] == legend).unwrap()[field] = json!(value);
    };
    edit("keyset.json", &|keyset| {
        keyset["placements"] = json!({"desk": {"layout": "example:hhkb-7u", "kits": ["base"]}});
    });
    edit("kits/base.json", &|kit| key(kit, "Esc", "row", "R2"));
    let out = fusio(&["validate", "keys", "--json"]);
    assert_eq!(out.status.code(), Some(0), "a picture can have it");

    edit("kits/base.json", &|kit| key(kit, "Fn", "legend", "Lower"));
    let out = fusio(&["validate", "keys", "--json"]);
    assert_eq!(out.status.code(), Some(2));
    let report = json(&out);
    let [error] = &report["errors"].as_array().unwrap()[..] else {
        panic!("{report:#}")
    };
    assert_eq!(error["code"], "missing-cap");
    let message = error["message"].as_str().unwrap();
    let expected =
        ". What is left over could go there, in a layout file of your own that accepts it: 'Lower'";
    assert!(message.ends_with(expected), "{message}");

    // With one, that is where to write it.
    let seat = |x: f64| json!({"x": x, "y": 0, "row": "R4", "accepted_legends": ["Win"]});
    let seats: Vec<Value> = (0..3).map(|x| seat(f64::from(x))).collect();
    let board = json!({"schema_version": 1, "name": "Own", "seats": seats});
    std::fs::write(folder.path().join("keys/own.json"), board.to_string()).unwrap();
    edit("keyset.json", &|keyset| {
        keyset["placements"]["desk"]["layout"] = json!("own.json");
    });
    let out = json(&fusio(&["validate", "keys", "--json"]));
    let message = out["errors"][0]["message"].as_str().unwrap();
    let expected = ". What is left over could go on them, if it is in their `accepted_legends`: \
                    'Alt', 'Lower'";
    assert!(message.ends_with(expected), "{message}");

    // A knob needs none.
    let knob = json!({"schema_version": 1, "name": "Own", "seats": [
        {"x": 0, "y": 0, "row": "R4", "accepted_legends": ["Blank"]},
    ]});
    std::fs::write(folder.path().join("keys/own.json"), knob.to_string()).unwrap();
    let out = json(&fusio(&["validate", "keys", "--json"]));
    let message = out["errors"][0]["message"].as_str().unwrap();
    assert!(
        message.contains("take the seat out if it is a knob. What is left over"),
        "{message}"
    );
}

#[test]
fn empty_seats_are_the_problems_that_coverage_lists() {
    let keys = json!([key(0.0, "A"), key(1.0, "B")]);
    let placements = json!({"desk": {"layout": "example:hhkb-7u", "kits": ["base"]}});
    let folder = project(&[
        ("keyset.json", keyset(json!({ "placements": placements }))),
        ("kits/base.json", kit("Base", &keys)),
    ]);
    let out = validate(folder.path(), &["--json"]);
    assert_eq!(out.status.code(), Some(2));
    let report = json(&out);
    let errors = report["errors"].as_array().unwrap();
    let missing =
        |error: &&Value| error["code"] == "missing-cap" && error["path"] == "placements.desk";
    let missing = errors.iter().filter(missing).count();

    let out = Command::new(env!("CARGO_BIN_EXE_fusio"))
        .arg("coverage")
        .arg(folder.path())
        .args(["--layout", "example:hhkb-7u", "--json"])
        .output()
        .expect("fusio runs");
    let lacking = json(&out)["reports"][0]["missing"]
        .as_array()
        .unwrap()
        .len();
    assert_ne!(lacking, 0);
    assert_eq!((missing, errors.len()), (lacking, lacking), "{report:#}");
}
