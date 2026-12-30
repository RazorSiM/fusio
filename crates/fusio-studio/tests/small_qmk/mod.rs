//! A small archive of QMK's with keyboards that nobody has made. The tests of the window have it too.

use std::sync::Arc;

use fusio_core::qmk::archive::Archive;
use serde_json::{Value, json};

/// The keys of a keyboard with these rows and a spacebar in front, and what its keymap says they do.
/// A row is a list of codes, each 1u wide.
fn board(rows: &[&str], space: f64) -> (Value, Value) {
    let (mut keys, mut codes) = (Vec::new(), Vec::new());
    for (y, row) in rows.iter().enumerate() {
        for (x, code) in row.split_whitespace().enumerate() {
            keys.push(json!({"x": x, "y": y}));
            codes.push(json!(format!("KC_{code}")));
        }
    }
    keys.push(json!({"x": 1.5, "y": rows.len(), "w": space}));
    codes.push(json!("KC_SPC"));
    (json!({"layout": keys}), json!([codes]))
}

const NUMBERS: &str = "1 2 3 4 5 6 7 8 9 0";
const LETTERS: [&str; 3] = [
    "Q W E R T Y U I O P",
    "A S D F G H J K L SCLN",
    "Z X C V B N M COMM DOT SLSH",
];

/// Six keyboards and a standard layout: one that most kits cover, one with two revisions of which the
/// first has a layout with keys on each other, one whose spacebar few kits have, one that is broken,
/// and one with a key too much.
pub fn small_qmk() -> Arc<Archive> {
    let [upper, middle, lower] = LETTERS;
    let (alder, alder_map) = board(&[NUMBERS, upper, middle, lower], 6.25);
    let (birch, birch_map) = board(&[upper, middle, lower], 6.25);
    let (cedar, cedar_map) = board(&[NUMBERS, upper, middle, lower], 3.0);
    let (elm, elm_map) = board(&["F13 F14 F15 F16", NUMBERS, upper, middle, lower], 6.25);
    let mut on_each_other = birch.clone();
    on_each_other["layout"][1]["x"] = json!(0.25);
    let info = |layouts: Value| json!({"layouts": layouts}).to_string();
    let keymap = |name: &str, layers: &Value| json!({"layout": name, "layers": layers}).to_string();
    let files = [
        ("maker/alder/keyboard.json", info(json!({"LAYOUT": alder}))),
        (
            "maker/alder/keymaps/default/keymap.json",
            keymap("LAYOUT", &alder_map),
        ),
        (
            "maker/birch/rev1/keyboard.json",
            info(json!({"LAYOUT_a": birch, "LAYOUT_all": on_each_other})),
        ),
        (
            "maker/birch/rev2/keyboard.json",
            info(json!({"LAYOUT": birch})),
        ),
        (
            "maker/birch/keymaps/default/keymap.json",
            keymap("LAYOUT", &birch_map),
        ),
        ("maker/broken/keyboard.json", "{".to_owned()),
        (
            "maker/tkl_cedar/keyboard.json",
            info(json!({"LAYOUT": cedar})),
        ),
        (
            "maker/tkl_cedar/keymaps/default/keymap.json",
            keymap("LAYOUT", &cedar_map),
        ),
        ("other/elm/keyboard.json", info(json!({"LAYOUT": elm}))),
        (
            "other/elm/keymaps/default/keymap.json",
            keymap("LAYOUT", &elm_map),
        ),
    ];
    let files = files.map(|(path, text)| (format!("keyboards/{path}"), text));
    let standard = [
        (
            "layouts/default/65_ansi/info.json",
            info(json!({"LAYOUT_65_ansi": alder})),
        ),
        (
            "layouts/default/65_ansi/default_65_ansi/keymap.json",
            keymap("LAYOUT_65_ansi", &alder_map),
        ),
    ];
    let standard = standard.map(|(path, text)| (path.to_owned(), text));
    let files = files.into_iter().chain(standard);
    let files = files.map(|(path, text)| (path, text.into_bytes()));
    Arc::new(Archive::from_files("0123abc", "2026-12-21", files))
}
