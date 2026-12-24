//! All keyboards of a QMK archive, ready for a survey. They are made up.

use fusio_core::layout::survey::Keyboard;
use fusio_core::profile::ProfileId;
use fusio_core::qmk::archive::Archive;
use fusio_core::qmk::survey::Keyboards;
use serde_json::{Value, json};

/// Rows of ten 1u keys, the last with what is left.
fn keys(count: usize) -> Value {
    let keys = (0..count).map(|key| json!({"x": key % 10, "y": key / 10}));
    json!({"layout": keys.collect::<Value>()})
}

/// The same with the second key on the first.
fn keys_on_each_other(count: usize) -> Value {
    let mut keys = keys(count);
    keys["layout"][1]["x"] = json!(0.25);
    keys
}

fn info(layouts: &Value) -> String {
    json!({"layouts": layouts}).to_string()
}

/// These files, by their paths under `keyboards/`, or from the root with a `/`.
fn read(files: &[(&str, String)]) -> Keyboards {
    let files = files.iter().map(|(path, text)| {
        let path = match path.strip_prefix('/') {
            Some(path) => path.to_owned(),
            None => format!("keyboards/{path}"),
        };
        (path, text.clone().into_bytes())
    });
    let archive = Archive::from_files("0123abc", "2026-12-21", files);
    Keyboards::new(&archive, ProfileId::Cherry)
}

fn names(keyboards: &[Keyboard]) -> Vec<&str> {
    keyboards.iter().map(|board| board.name.as_str()).collect()
}

/// The names of a keyboard's layouts, or the codes of what is wrong with them.
fn layouts(keyboard: &Keyboard) -> Vec<String> {
    let layouts = keyboard.layouts.iter().map(|candidate| {
        let layout = candidate.layout.as_ref();
        layout.map_or_else(
            |problems| problems.diagnostics[0].code.to_string(),
            |layout| layout.name.clone(),
        )
    });
    layouts.collect()
}

#[test]
fn revisions_are_one_keyboard() {
    let all = read(&[
        (
            "maker/board/rev1/keyboard.json",
            info(&json!({"LAYOUT_a": keys(30), "LAYOUT_b": keys(31)})),
        ),
        (
            "maker/board/rev2/left/keyboard.json",
            info(&json!({"LAYOUT": keys(32)})),
        ),
        (
            "maker/other/keyboard.json",
            info(&json!({"LAYOUT": keys(30)})),
        ),
        ("alone/keyboard.json", info(&json!({"LAYOUT": keys(30)}))),
    ]);
    assert_eq!(
        names(&all.keyboards),
        ["alone", "maker/board", "maker/other"]
    );
    let expected = [
        "maker/board/rev1 LAYOUT_a",
        "maker/board/rev1 LAYOUT_b",
        "maker/board/rev2/left",
    ];
    assert_eq!(layouts(&all.keyboards[1]), expected);
    assert!(all.standard.is_empty());
}

#[test]
fn pads_and_halves_are_not_looked_at() {
    let all = read(&[
        (
            "maker/pad/keyboard.json",
            info(&json!({"LAYOUT": keys(29)})),
        ),
        (
            "maker/board/keyboard.json",
            info(&json!({"LAYOUT": keys(40), "LAYOUT_left": keys(20)})),
        ),
        (
            "/layouts/default/numpad_5x4/info.json",
            info(&json!({"LAYOUT_numpad_5x4": keys(17)})),
        ),
        (
            "/layouts/default/ortho_4x10/info.json",
            info(&json!({"LAYOUT_ortho_4x10": keys(40)})),
        ),
    ]);
    assert_eq!(names(&all.keyboards), ["maker/board"]);
    assert_eq!(layouts(&all.keyboards[0]), ["maker/board LAYOUT"]);
    // Standard layouts are apart.
    assert_eq!(names(&all.standard), ["ortho_4x10"]);
}

#[test]
fn what_cannot_be_checked_says_why() {
    let all = read(&[
        ("maker/broken/keyboard.json", "{".to_owned()),
        (
            "maker/options/keyboard.json",
            info(&json!({"LAYOUT": keys(30), "LAYOUT_all": keys_on_each_other(31)})),
        ),
    ]);
    assert_eq!(layouts(&all.keyboards[0]), ["unreadable-board"]);
    assert_eq!(
        layouts(&all.keyboards[1]),
        ["maker/options LAYOUT", "overlapping-seats"]
    );
}

#[test]
fn a_split_says_so_or_has_a_layout_of_halves() {
    let split = json!({"split": {"enabled": true}, "layouts": {"LAYOUT": keys(30)}});
    let named = |name: &str| info(&json!({name: keys(36)}));
    let all = read(&[
        ("maker/a/rev1/keyboard.json", split.to_string()),
        ("maker/a/rev2/keyboard.json", named("LAYOUT")),
        ("maker/b/keyboard.json", named("LAYOUT_split_3x5_3")),
        ("maker/c/keyboard.json", named("LAYOUT_ergodox")),
        // A spacebar in parts is no split.
        ("maker/d/keyboard.json", named("LAYOUT_split_space")),
        ("maker/e/keyboard.json", named("LAYOUT")),
    ]);
    let splits: Vec<bool> = all.keyboards.iter().map(|board| board.is_split).collect();
    assert_eq!(splits, [true, true, true, false, false]);
}

#[test]
fn legends_by_place_are_marked() {
    // 26 letters, three digits, and the key in question.
    let keymap = |last: &str| {
        let codes = ('A'..='Z').chain('1'..='3').map(|key| format!("KC_{key}"));
        let codes: Vec<String> = codes.chain([last.to_owned()]).collect();
        let codes = codes.join(", ");
        format!("const uint16_t PROGMEM keymaps[][5][9] = {{ LAYOUT({codes}) }};")
    };
    let layout = || info(&json!({"LAYOUT": keys(30)}));
    let all = read(&[
        ("maker/known/keyboard.json", layout()),
        ("maker/unknown/keyboard.json", layout()),
        ("maker/known/keymaps/default/keymap.c", keymap("KC_P")),
        ("maker/unknown/keymaps/default/keymap.c", keymap("KC_MUTE")),
    ]);
    let guessed = all
        .keyboards
        .iter()
        .map(|board| board.layouts[0].is_guessed);
    assert_eq!(guessed.collect::<Vec<_>>(), [false, true]);
}
