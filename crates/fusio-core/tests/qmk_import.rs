//! A keyboard of QMK becomes a layout: its keys, their legends, and notes about what QMK does not
//! say. The keyboards are made up.

use fusio_core::ValidationError;
use fusio_core::kit::import::LayoutImport;
use fusio_core::layout::model::Layout;
use fusio_core::profile::{CapShape, ProfileId, SculptRow};
use fusio_core::qmk::archive::Archive;
use fusio_core::qmk::board::Boards;
use fusio_core::qmk::import;
use serde_json::{Value, json};

/// The keyboard `maker/board` with these layouts, and a default keymap for the first.
fn import(
    info: &Value,
    layout: Option<&str>,
    codes: &str,
) -> Result<LayoutImport, ValidationError> {
    let keymap = format!("const uint16_t PROGMEM keymaps[][5][9] = {{ [0] = {codes} }};");
    let folder = "keyboards/maker/board";
    let files = [
        (format!("{folder}/keyboard.json"), info.to_string()),
        (format!("{folder}/keymaps/default/keymap.c"), keymap),
    ];
    let files = files.map(|(path, text)| (path, text.into_bytes()));
    let archive = Archive::from_files("0123abc", "2026-12-21", files);
    let board = Boards::new(&archive).find("maker/board").unwrap();
    let layout = board.layout(layout).unwrap();
    import::layout(&archive, &board, layout, 3.5)
}

/// A board with one layout that has these keys.
fn one(keys: &Value, codes: &str) -> LayoutImport {
    let info = json!({"layouts": {"LAYOUT": {"layout": keys}}});
    import(&info, None, &format!("LAYOUT({codes})")).unwrap()
}

fn codes(import: &LayoutImport) -> Vec<&str> {
    import.notes.iter().map(|note| note.code).collect()
}

/// The first legend of each seat.
fn legends(import: &LayoutImport) -> Vec<&str> {
    let seats = import.layout.seats.iter();
    seats
        .map(|seat| seat.accepted_legends[0].as_str())
        .collect()
}

fn loads(import: &LayoutImport) -> bool {
    Layout::new(&import.layout, "", ProfileId::default()).is_ok()
}

/// Three rows of three letters, each letter with what `lift` says that it is higher.
fn letters(lift: impl Fn(usize) -> f64) -> (Vec<Value>, String) {
    let keys = (0..9).map(|index| {
        let (x, y) = (index % 3, index / 3);
        json!({"x": x, "y": y as f64 + 1.0 - lift(x)})
    });
    let codes = "Q W E A S D Z X C".split(' ');
    let codes: Vec<_> = codes.map(|letter| format!("KC_{letter}")).collect();
    (keys.collect(), codes.join(", "))
}

#[test]
fn a_board_becomes_a_layout() {
    let (mut keys, mut codes_of_keys) = letters(|_| 0.0);
    keys.extend([
        json!({"x": 3.25, "y": 1, "w": 1.25, "h": 2}),
        json!({"x": 0, "y": 4, "w": 6.25}),
        json!({"x": 6.25, "y": 4, "w": 1.25}),
        json!({"x": 8, "y": 4, "r": 15, "rx": 8, "ry": 4}),
    ]);
    codes_of_keys += ", KC_ENT, KC_SPC, KC_RALT, KC_MUTE";
    let import = one(&json!(keys), &codes_of_keys);
    let layout = &import.layout;
    assert_eq!(layout.name, "maker/board");
    assert_eq!(layout.typing_angle_deg.to_bits(), 3.5_f64.to_bits());
    let expected = [
        "Q", "W", "E", "A", "S", "D", "Z", "X", "C", "Enter", "Space", "Alt", "Blank",
    ];
    assert_eq!(legends(&import), expected);
    let rows: Vec<_> = layout.seats.iter().map(|seat| seat.row).collect();
    assert_eq!(rows[0], SculptRow::R2);
    assert_eq!(rows[3], SculptRow::R3);
    assert_eq!(rows[6], SculptRow::R4);
    let enter = &layout.seats[9];
    assert_eq!(enter.shape, Some(CapShape::Iso));
    assert_eq!([enter.x, enter.w, enter.h], [3.0, 1.5, 2.0]);
    // What the keymap says is not always what the cap does.
    let right = ["Alt", "AltGr", "Win", "Fn", "Menu", "Ctrl"];
    assert_eq!(layout.seats[11].accepted_legends, right);
    let turned = &layout.seats[12];
    assert_eq!(
        [turned.rotation_deg, turned.rx, turned.ry],
        [15.0, 8.0, 4.0]
    );
    assert_eq!(codes(&import), ["rows-inferred", "legend-by-place"]);
    assert!(loads(&import));
}

#[test]
fn a_layouts_name_is_there_if_the_board_has_several() {
    let row =
        |count: usize| -> Vec<Value> { (0..count).map(|x| json!({"x": x, "y": 0})).collect() };
    let info = json!({"layouts": {
        "LAYOUT_one": {"layout": row(1)},
        "LAYOUT_two": {"layout": row(2)},
    }});
    let import = import(&info, Some("two"), "LAYOUT_two(KC_A, KC_B)").unwrap();
    assert_eq!(import.layout.name, "maker/board LAYOUT_two");
}

#[test]
fn a_key_that_no_cap_fits_is_left_out() {
    let keys = json!([
        {"x": 0, "y": 0, "w": 0.5},
        {"x": 0.5, "y": 0},
        {"x": 1.5, "y": 0, "h": 0.75},
        {"x": 3, "y": 0},
        {"x": 3, "y": 0},
    ]);
    let import = one(&keys, "KC_A, KC_B, KC_C, KC_D, KC_E");
    // The others keep their own legends.
    assert_eq!(legends(&import), ["B", "D", "E"]);
    let expected = [
        "no-cap-fits",
        "no-cap-fits",
        "rows-inferred",
        "overlapping-keys",
    ];
    assert_eq!(codes(&import), expected);
    let message = "left out the key at x 0, y 0: plain caps cannot be 0.5u";
    assert!(import.notes[0].message.starts_with(message), "{import:?}");
    // A note about a seat has its place in the file, which does not have those.
    assert_eq!(
        (import.notes[3].key, &*import.notes[3].path),
        (Some(2), "seats[2]")
    );
}

#[test]
fn a_board_without_any_cap_is_an_error() {
    let info = json!({"layouts": {"LAYOUT": {"layout": [{"x": 0, "y": 0, "w": 4, "h": 4}]}}});
    let problems = import(&info, None, "LAYOUT(KC_A)").unwrap_err();
    let problem = problems.into_iter().next().unwrap();
    assert_eq!(problem.code, "no-keys");
    assert!(problem.message.contains("4x4u"), "{problem}");
}

#[test]
fn keys_on_each_other_are_written_but_do_not_load() {
    let keys = json!([{"x": 0, "y": 0}, {"x": 0.5, "y": 0}, {"x": 2, "y": 0}]);
    let import = one(&keys, "KC_A, KC_B, KC_C");
    assert_eq!(codes(&import), ["rows-inferred", "overlapping-keys"]);
    assert_eq!(import.layout.seats.len(), 3);
    assert!(!loads(&import));
}

#[test]
fn a_board_whose_rows_go_up_in_steps_has_lost_its_angles() {
    let has_lost = |name: &str, split: bool, keys: &[Value], legends: &str| {
        let info = json!({
            "split": {"enabled": split},
            "layouts": {name: {"layout": keys}},
        });
        let import = import(&info, None, &format!("{name}({legends})")).unwrap();
        codes(&import).contains(&"angles-lost")
    };
    let (steps, legends) = letters(|x| x as f64 * 0.1);
    assert!(has_lost("LAYOUT", false, &steps, &legends));
    // The columns of a split are moved, and an Alice is one also if it is drawn in line.
    assert!(!has_lost("LAYOUT", true, &steps, &legends));
    let (in_line, legends) = letters(|_| 0.0);
    assert!(!has_lost("LAYOUT", false, &in_line, &legends));
    assert!(has_lost("LAYOUT_alice_split_bs", false, &in_line, &legends));

    // Many boards have a gap below their first row, and arrows that are a bit lower.
    let mut usual = in_line;
    usual.extend([json!({"x": 0, "y": -0.25}), json!({"x": 5, "y": 3.25})]);
    let legends = legends + ", KC_ESC, KC_UP";
    assert!(!has_lost("LAYOUT", false, &usual, &legends));
    // If QMK has an angle, it has them all.
    let (mut turned, legends) = letters(|x| x as f64 * 0.1);
    turned[0]["r"] = json!(12);
    assert!(!has_lost("LAYOUT", false, &turned, &legends));
}
