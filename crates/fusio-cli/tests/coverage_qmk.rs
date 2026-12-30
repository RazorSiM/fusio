//! `fusio coverage --qmk` looks at all keyboards of QMK at once. The repository here is a small
//! archive of five made-up ones.

use std::fs;

use serde_json::{Value, json};

use qmk_desk::{COMMIT, Desk, archive};

mod qmk_desk;

/// The keyboard that the kit of `fusio init` is for: rows of codes, each with its width if that is
/// not 1u, and `_` for a gap.
const WHOLE: [&str; 5] = [
    "ESC 1 2 3 4 5 6 7 8 9 0 MINS EQL BSLS GRV",
    "TAB:1.5 Q W E R T Y U I O P LBRC RBRC BSPC:1.5",
    "LCTL:1.75 A S D F G H J K L SCLN QUOT ENT:2.25",
    "LSFT:2.25 Z X C V B N M COMM DOT SLSH RSFT:1.75 F13",
    "_:1.5 LALT LGUI:1.5 SPC:7 RGUI:1.5 RALT",
];

/// The keys and the codes of these rows.
fn rows(rows: &[&str]) -> (Vec<Value>, Vec<String>) {
    let (mut keys, mut codes) = (Vec::new(), Vec::new());
    for (y, row) in rows.iter().enumerate() {
        let mut x = 0.0;
        for key in row.split(' ') {
            let (code, width) = key.split_once(':').unwrap_or((key, "1"));
            let width: f64 = width.parse().unwrap();
            if code != "_" {
                keys.push(json!({"x": x, "y": y, "w": width}));
                codes.push(format!("KC_{code}"));
            }
            x += width;
        }
    }
    (keys, codes)
}

/// The files of a keyboard with this one layout.
fn board(name: &str, layout: &[&str]) -> [(String, String); 2] {
    let (keys, codes) = rows(layout);
    let info = json!({"layouts": {"LAYOUT": {"layout": keys}}});
    let codes = codes.join(", ");
    let keymap = format!("const uint16_t PROGMEM keymaps[][5][15] = {{ LAYOUT({codes}) }};");
    let folder = format!("keyboards/{name}");
    [
        (format!("{folder}/keyboard.json"), info.to_string()),
        (format!("{folder}/keymaps/default/keymap.c"), keymap),
    ]
}

/// Five keyboards, a pad, and a standard layout.
fn repository() -> Vec<u8> {
    // The last but one row has an Fn and not an F13.
    let whole = WHOLE.map(|row| row.replace("F13", "FN"));
    let whole = whole.each_ref().map(String::as_str);
    let mut files = Vec::new();
    files.extend(board("maker/whole", &whole));
    let long_shift = whole[3].replace("RSFT:1.75 FN", "RSFT:2.75");
    let with_long_shift = [whole[0], whole[1], whole[2], &long_shift, whole[4]];
    files.extend(board("maker/shift/rev1", &with_long_shift));
    files.extend(board("other/shift", &with_long_shift));
    let knob = format!("{} MUTE", whole[0]);
    files.extend(board(
        "maker/knob",
        &[&knob, whole[1], whole[2], whole[3], whole[4]],
    ));
    let mut options = board("maker/options", &whole);
    options[0].1 = options[0].1.replace(r#""x":1.0,"y":0"#, r#""x":0.5,"y":0"#);
    files.extend(options);
    files.extend(board("maker/pad", &["1 2 3", "4 5 6"]));
    let [(_, info), (_, keymap)] = board("x", &whole);
    let standard = "layouts/default/60_hhkb";
    files.push((
        format!("{standard}/info.json"),
        info.replace("LAYOUT", "LAYOUT_60_hhkb"),
    ));
    files.push((format!("{standard}/default_60_hhkb/keymap.c"), keymap));
    let files = files
        .iter()
        .map(|(path, text)| (path.as_str(), text.clone()));
    archive(Some(COMMIT), &files.collect::<Vec<_>>())
}

/// A desk with the project `keys`, which has one kit.
fn desk(desk: Desk) -> Desk {
    let out = desk.fusio(&["init", "keys"]).output().unwrap();
    assert_eq!(out.status.code(), Some(0), "{out:?}");
    desk
}

fn names(reports: &Value) -> Vec<&str> {
    let reports = reports.as_array().unwrap().iter();
    reports
        .map(|report| report["name"].as_str().unwrap())
        .collect()
}

#[test]
fn a_survey_has_every_keyboard_and_what_it_lacks() {
    let desk = desk(Desk::with(&repository()));
    let out = desk
        .fusio(&["coverage", "keys", "--qmk", "--json"])
        .output()
        .unwrap();
    // It is no check that could fail.
    assert_eq!(out.status.code(), Some(0), "{out:?}");
    assert!(out.stderr.is_empty(), "{out:?}");
    let report: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(
        report["source"],
        json!({"commit": COMMIT, "date": "2026-12-21", "least_keys": 30})
    );
    assert_eq!(
        report["totals"],
        json!({"keyboards": 4, "as_designed": 1, "could_fit": 0, "wrong_row": 0,
            "unknown_only": 1, "unknown": 1, "guessed": 1, "unchecked": 1})
    );
    assert_eq!(
        report["families"],
        json!([
            {"family": "60", "keyboards": 3, "as_designed": 1, "could_fit": 0, "wrong_row": 0},
            {"family": "65", "keyboards": 1, "as_designed": 0, "could_fit": 0, "wrong_row": 0},
        ])
    );
    let expected = ["maker/knob", "maker/shift", "maker/whole", "other/shift"];
    assert_eq!(names(&report["keyboards"]), expected);
    let shift = json!([{"cap": "cherry R4 2.75u", "legend": "Shift", "count": 1}]);
    assert_eq!(
        report["keyboards"][1],
        json!({"name": "maker/shift", "family": "60", "layout": "maker/shift/rev1",
            "status": "missing", "lacks": shift, "unknown": 0, "guessed": false})
    );
    assert_eq!(report["keyboards"][0]["unknown"], 1);
    let boards = json!(["maker/shift", "other/shift"]);
    assert_eq!(
        report["near_misses"],
        json!([{"lacks": shift, "keyboards": boards}])
    );
    assert_eq!(
        report["advice"],
        json!([{"add": shift, "wins": boards, "fitting": 4}])
    );
    assert_eq!(names(&report["standard"]), ["60_hhkb"]);
    assert_eq!(report["standard"][0]["status"], "as-designed");
    assert_eq!(names(&report["unchecked"]), ["maker/options"]);
}

#[test]
fn the_text_is_short_and_says_what_is_counted() {
    let desk = desk(Desk::with(&repository()));
    let out = desk.fusio(&["coverage", "keys", "--qmk"]).output().unwrap();
    assert_eq!(out.status.code(), Some(0), "{out:?}");
    assert_eq!(
        String::from_utf8(out.stdout).unwrap(),
        "\
keys on the keyboards of QMK with 30 keys or more, as of 2026-12-21, commit 0123456789ab.

The kits fit 1 of 4 keyboards (25 %):
      1  as designed (25 %)
      0  with other legends on some keys (0 %)
They fit 1 more but for keys whose legend nobody knows, such as a knob.
Keyboards with keys whose legend nobody knows, in the layout that fits best: 1

Kind       Keyboards      As designed         Could fit
60                 3      1      33 %       0       0 %
65                 1      0       0 %       0       0 %

Of 1 standard layout the kits fit 1:
  1 as designed: 60_hhkb

Keyboards that lack one to three caps: 2
     2  1 x 2.75u R4 Shift

Caps that would win the most, each step added to those before:
  1. 1 x 2.75u R4 Shift
     2 more, 4 in all (100 %)
Keys whose legend nobody knows are left out of both.
The numbers in all have the 1 that fit but for such keys.

Keyboards on which some legends are a guess by where the keys are: 1

Keyboards that could not be checked, and count nowhere: 1
  maker/options: LAYOUT: seats[1]: '1' lies on 'Esc' (seats[0]) [overlapping-seats]

These are designs and not units sold: a keyboard that many people have counts as much as one that was never made.
"
    );
}

#[test]
fn one_layout_or_all_keyboards() {
    let desk = desk(Desk::with(&repository()));
    for wrong in [
        &["coverage", "keys"] as &[&str],
        &["coverage", "keys", "--qmk", "--layout", "example:hhkb-7u"],
        &[
            "coverage",
            "keys",
            "--layout",
            "example:hhkb-7u",
            "--refresh",
        ],
    ] {
        let out = desk.fusio(wrong).output().unwrap();
        assert_eq!(out.status.code(), Some(2), "{wrong:?}");
        assert!(out.stdout.is_empty(), "{wrong:?}");
    }
}

#[test]
fn without_the_repository_it_fails_as_an_import_does() {
    let desk = desk(Desk::new());
    let code = |args: &[&str]| {
        let out = desk.fusio(args).output().unwrap();
        assert_eq!(out.status.code(), Some(1), "{out:?}");
        let report: Value = serde_json::from_slice(&out.stdout).unwrap();
        report["errors"][0].clone()
    };
    let survey = code(&["coverage", "keys", "--qmk", "--json"]);
    assert_eq!(survey["code"], "missing-curl");
    let import = ["import", "qmk", "60_ansi", "-o", "x.json", "--json"];
    assert_eq!(survey, code(&import));
    // With an archive, a refresh needs curl as well.
    let desk = self::desk(Desk::with(&repository()));
    let out = desk
        .fusio(&["coverage", "keys", "--qmk", "--refresh"])
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(1));
    // A project with a mistake is told before anything is fetched.
    fs::write(desk.path("keys/keyset.json"), "{").unwrap();
    let out = desk
        .fusio(&["coverage", "keys", "--qmk", "--refresh"])
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(2));
}
