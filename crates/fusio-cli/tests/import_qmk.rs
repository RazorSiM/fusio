//! `fusio import qmk` writes a layout of a keyboard in QMK's repository, and says where it is from
//! and whether Fusio can use it. The repository here is a small archive of made-up keyboards.

use std::fs;
use std::path::Path;
use std::process::{Command, Output};

use fusio_core::ValidationError;
use fusio_core::schema::{self, LayoutFile};
use serde_json::{Value, json};

use qmk_desk::{COMMIT, Desk, archive};

mod qmk_desk;

/// 1u keys at these places in a row.
fn keys(places: &[f64]) -> Value {
    let keys = places.iter().map(|x| json!({"x": x, "y": 0}));
    json!({"layout": keys.collect::<Value>()})
}

fn repository(commit: Option<&str>) -> Vec<u8> {
    let keymap = |layout: &str, codes: &str| {
        format!("const uint16_t PROGMEM keymaps[][1][3] = {{ [0] = {layout}({codes}) }};")
    };
    let info = |layouts: Value| json!({"layouts": layouts}).to_string();
    archive(
        commit,
        &[
            (
                "keyboards/maker/pad/rev1/keyboard.json",
                info(json!({"LAYOUT": keys(&[0.0, 1.0, 2.0])})),
            ),
            (
                "keyboards/maker/pad/keymaps/default/keymap.c",
                keymap("LAYOUT", "KC_ESC, KC_Q, KC_MUTE"),
            ),
            (
                "keyboards/maker/many/keyboard.json",
                info(json!({
                    // The second key is an option for the first.
                    "LAYOUT_all": keys(&[0.0, 0.25, 2.0]),
                    "LAYOUT_other": keys(&[0.0, 0.5]),
                    "LAYOUT_three": keys(&[0.0, 1.0, 2.0]),
                    "LAYOUT_two": keys(&[0.0, 1.0]),
                })),
            ),
            (
                "keyboards/maker/only/keyboard.json",
                info(json!({"LAYOUT": keys(&[0.0, 0.5, 0.75])})),
            ),
            (
                "keyboards/maker/halves/keyboard.json",
                json!({
                    "split": {"enabled": true},
                    "layouts": {"LAYOUT": keys(&[0.0, 1.0, 3.0, 4.0])},
                })
                .to_string(),
            ),
            ("keyboards/maker/broken/keyboard.json", "{".to_owned()),
        ],
    )
}

/// Commands that write `board.json`.
impl Desk {
    /// Run `fusio import qmk`, which writes `board.json`.
    fn import(&self, args: &[&str]) -> Output {
        self.command(args).output().expect("fusio runs")
    }

    fn command(&self, args: &[&str]) -> Command {
        let mut command = self.fusio(&["import", "qmk", "-o", "board.json"]);
        command.args(args);
        command
    }

    /// The answer to a command that works.
    fn report(&self, args: &[&str]) -> Value {
        let out = self.import(&[args, &["--json"]].concat());
        assert_eq!(out.status.code(), Some(0), "{out:?}");
        serde_json::from_slice(&out.stdout).expect("JSON on stdout")
    }

    /// The code of the only error of a command that fails with this exit code and writes nothing.
    #[track_caller]
    fn failure(&self, args: &[&str], exit: i32) -> String {
        let out = self.import(&[args, &["--json"]].concat());
        assert_eq!(out.status.code(), Some(exit), "{out:?}");
        assert!(!self.path("board.json").exists());
        let report: Value = serde_json::from_slice(&out.stdout).expect("JSON on stdout");
        let errors = report["errors"].as_array().unwrap();
        assert_eq!((&report["ok"], errors.len()), (&json!(false), 1));
        errors[0]["code"].as_str().unwrap().to_owned()
    }

    fn text(&self, args: &[&str]) -> String {
        let out = self.import(args);
        assert_eq!(out.status.code(), Some(0), "{out:?}");
        String::from_utf8(out.stdout).unwrap()
    }
}

fn layout(file: &Path) -> LayoutFile {
    let text = fs::read_to_string(file).unwrap();
    let mut problems = ValidationError::new();
    schema::read(&text, "board.json", &mut problems).unwrap()
}

/// The codes of a report's notes.
fn codes(report: &Value) -> Vec<&str> {
    let notes = report["notes"].as_array().unwrap().iter();
    notes.map(|note| note["code"].as_str().unwrap()).collect()
}

#[test]
fn a_keyboard_is_written_with_where_it_is_from() {
    let desk = Desk::with(&repository(Some(COMMIT)));
    // The revision can be left out if there is no choice, and the answer has it.
    let mut report = desk.report(&["maker/pad", "--angle", "3.5"]);
    assert_eq!(codes(&report), ["rows-inferred", "legend-by-place"]);
    report.as_object_mut().unwrap().remove("notes");
    assert_eq!(
        report,
        json!({
            "file": "board.json",
            "as": "layout",
            "name": "maker/pad/rev1",
            "seats": 3,
            "typing_angle_deg": 3.5,
            "split": false,
            "source": {
                "board": "maker/pad/rev1",
                "layout": "LAYOUT",
                "commit": COMMIT,
                "date": "2026-12-21",
            },
            "loads": true,
        })
    );
    let layout = layout(&desk.path("board.json"));
    assert_eq!(layout.name, "maker/pad/rev1");
    let legends = layout.seats.iter().map(|seat| &*seat.accepted_legends[0]);
    assert_eq!(legends.collect::<Vec<_>>(), ["Esc", "Q", "Blank"]);

    // A file that is there may be somebody's work.
    let out = desk.import(&["maker/pad"]);
    assert_eq!(out.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&out.stderr).contains("[file-exists]"));
}

#[test]
fn the_text_says_the_same() {
    let desk = Desk::with(&repository(Some(COMMIT)));
    let text = desk.text(&["maker/pad/rev1"]);
    for part in [
        "Wrote board.json: the layout maker/pad/rev1 with 3 seats, at 6 degrees.",
        "It is from QMK's repository of 2026-12-21, commit 0123456789ab.",
        "[legend-by-place]",
        "fusio coverage <project> --layout board.json",
    ] {
        assert!(text.contains(part), "{part} is not in {text}");
    }
}

#[test]
fn an_archive_can_be_without_a_commit() {
    let desk = Desk::with(&repository(None));
    let text = desk.text(&["maker/pad"]);
    assert!(text.contains("QMK's repository of 2026-12-21.\n"), "{text}");
    fs::remove_file(desk.path("board.json")).unwrap();
    assert_eq!(desk.report(&["maker/pad"])["source"]["commit"], json!(null));
}

#[test]
fn a_layout_that_does_not_load_is_written_with_what_to_take_instead() {
    let desk = Desk::with(&repository(Some(COMMIT)));
    let report = desk.report(&["maker/many", "--layout", "all"]);
    assert_eq!(report["name"], "maker/many LAYOUT_all");
    assert_eq!(report["source"]["layout"], "LAYOUT_all");
    assert_eq!(
        codes(&report),
        ["rows-inferred", "legend-by-place", "overlapping-keys"]
    );
    assert_eq!(report["loads"], json!(false));
    assert_eq!(
        report["layouts_that_load"],
        json!(["LAYOUT_three", "LAYOUT_two"])
    );
    assert_eq!(layout(&desk.path("board.json")).seats.len(), 3);

    fs::remove_file(desk.path("board.json")).unwrap();
    let text = desk.text(&["maker/many", "--layout", "all"]);
    assert!(text.contains("Fusio does not load this layout"), "{text}");
    let others = "choose one with --layout: LAYOUT_three, LAYOUT_two.";
    assert!(text.contains(others), "{text}");
    assert!(!text.contains("fusio coverage"), "{text}");

    fs::remove_file(desk.path("board.json")).unwrap();
    let text = desk.text(&["maker/only"]);
    assert!(text.contains("the board's only layout"), "{text}");
    fs::remove_file(desk.path("board.json")).unwrap();
    assert_eq!(desk.report(&["maker/only"])["layouts_that_load"], json!([]));
}

#[test]
fn what_is_wrong_with_a_name_has_a_code() {
    let desk = Desk::with(&repository(Some(COMMIT)));
    assert_eq!(desk.failure(&["maker/pads"], 2), "unknown-board");
    assert_eq!(desk.failure(&["maker/many"], 2), "several-layouts");
    let wrong = ["maker/many", "--layout", "four"];
    assert_eq!(desk.failure(&wrong, 2), "unknown-board-layout");
    // That is QMK's fault, and not that of who asks.
    assert_eq!(desk.failure(&["maker/broken"], 1), "unreadable-board");
    let out = desk.import(&["maker/pad", "--angle", "steep"]);
    assert_eq!(out.status.code(), Some(2));
}

#[test]
fn without_curl_and_without_an_archive_there_is_no_layout() {
    assert_eq!(Desk::new().failure(&["maker/pad"], 1), "missing-curl");
}

/// The curl here is a shell script that sends the file `answer`.
#[cfg(unix)]
#[test]
fn the_repository_is_fetched_once_and_again_when_asked() {
    use std::ffi::OsString;

    const FAKE_CURL: &str = r#"#!/bin/sh
here=$(dirname "$0")
echo run >> "$here/calls"
cat "$here/answer"
"#;
    let desk = Desk::new();
    fs::write(desk.path("bin/answer"), repository(Some(COMMIT))).unwrap();
    // Another process makes the program: nobody can run one that somebody has open to write.
    fs::write(desk.path("script"), FAKE_CURL).unwrap();
    let mut install = Command::new("install");
    install.args(["-m", "755"]);
    install.arg(desk.path("script")).arg(desk.path("bin/curl"));
    assert!(install.status().unwrap().success());
    let mut programs = OsString::from(desk.path("bin"));
    programs.push(":");
    programs.push(std::env::var_os("PATH").unwrap());

    for (more, calls, says) in [
        (None, 1, true),
        (None, 1, false),
        (Some("--refresh"), 2, true),
    ] {
        let mut command = desk.command(&["maker/pad", "--json"]);
        let out = command.args(more).env("PATH", &programs).output().unwrap();
        assert_eq!(out.status.code(), Some(0), "{out:?}");
        // Whoever reads the answer gets only that.
        let report: Value = serde_json::from_slice(&out.stdout).unwrap();
        assert_eq!(report["seats"], 3);
        let said = String::from_utf8(out.stderr).unwrap();
        assert_eq!(
            said.starts_with("Fetching QMK's repository"),
            says,
            "{said}"
        );
        let run = fs::read_to_string(desk.path("bin/calls")).unwrap();
        assert_eq!(run.lines().count(), calls);
        fs::remove_file(desk.path("board.json")).unwrap();
    }
}

#[test]
fn a_split_has_a_case_round_each_half() {
    let desk = Desk::with(&repository(Some(COMMIT)));
    let report = desk.report(&["maker/halves"]);
    assert_eq!(
        (&report["split"], &report["loads"]),
        (&json!(true), &json!(true))
    );
    assert!(codes(&report).contains(&"halves-moved"));
    let file = desk.path("board.json");
    let layout = layout(&file);
    // The gap of one unit is two now.
    let places: Vec<f64> = layout.seats.iter().map(|seat| seat.x).collect();
    assert_eq!(places, [0.0, 1.0, 4.0, 5.0]);
    let text = fs::read_to_string(&file).unwrap();
    assert!(text.contains(r#""case": {"split": true}"#), "{text}");

    fs::remove_file(&file).unwrap();
    let text = desk.text(&["maker/halves"]);
    assert!(text.contains("It has a case round each half."), "{text}");
    // At this angle there is no case, and the file asks for none.
    fs::remove_file(&file).unwrap();
    let report = desk.report(&["maker/halves", "--angle", "20"]);
    assert_eq!(
        (&report["split"], &report["loads"]),
        (&json!(false), &json!(true))
    );
}

/// The starter kit 40 has a cap for each of the two layers that boards of its shape have.
#[test]
fn lower_and_raise_are_not_two_fn() {
    let rows = [
        "KC_TAB KC_Q KC_W KC_E KC_R KC_T KC_Y KC_U KC_I KC_O KC_P KC_BSPC",
        "KC_ESC KC_A KC_S KC_D KC_F KC_G KC_H KC_J KC_K KC_L KC_SCLN KC_QUOT",
        "KC_LSFT KC_Z KC_X KC_C KC_V KC_B KC_N KC_M KC_COMM KC_DOT KC_SLSH KC_ENT",
        "KC_MUTE KC_LCTL KC_LALT KC_LGUI LOWER KC_SPC KC_SPC RAISE KC_LEFT KC_DOWN KC_UP KC_RGHT",
    ];
    let grid = (0..48).map(|n| json!({"x": n % 12, "y": n / 12}));
    let info = json!({"layouts": {"LAYOUT": {"layout": grid.collect::<Value>()}}});
    let keymap = format!(
        "#define LOWER MO(_LOWER)\n#define RAISE MO(_RAISE)\n\
         const uint16_t PROGMEM keymaps[][4][12] = {{ [_BASE] = LAYOUT({}) }};",
        rows.join(" ").replace(' ', ", ")
    );
    let folder = "keyboards/maker/grid";
    let desk = Desk::with(&archive(
        Some(COMMIT),
        &[
            (&format!("{folder}/keyboard.json"), info.to_string()),
            (&format!("{folder}/keymaps/default/keymap.c"), keymap),
        ],
    ));
    desk.report(&["maker/grid"]);
    let run = |args: &str| {
        let args: Vec<&str> = args.split(' ').collect();
        desk.fusio(&args).output().expect("fusio runs")
    };
    assert!(run("init keys").status.success());
    let kit = desk.path("keys/kits/base.json");
    fs::remove_file(&kit).unwrap();
    assert!(
        run("kit scaffold 40 -o keys/kits/base.json")
            .status
            .success()
    );
    let out = run("coverage keys --layout board.json --json");
    let report: Value = serde_json::from_slice(&out.stdout).unwrap();
    let report = &report["reports"][0];
    let missing = report["missing"].as_array().unwrap().iter();
    let missing: Vec<_> = missing.map(|cap| (&cap["legend"], &cap["count"])).collect();
    // The kit has one spacebar of 2u, and its Fn could go where one of these two is. The knob comes
    // after that.
    assert_eq!(
        missing,
        [(&json!("Blank"), &json!(1)), (&json!("Space"), &json!(1))]
    );
    assert_eq!(report["missing"][0]["unknown"], true);
    let seats = report["seats"].as_array().unwrap();
    for (at, legend) in [(40, "Lower"), (43, "Raise")] {
        assert_eq!(seats[at]["has"]["legend"], legend);
    }
}
