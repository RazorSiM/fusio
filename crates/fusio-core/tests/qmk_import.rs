//! A keyboard of QMK becomes a layout: its keys, their legends, and notes about what QMK does not
//! say. The keyboards are made up.

use fusio_core::ValidationError;
use fusio_core::kit::import::LayoutImport;
use fusio_core::layout::model::Layout;
use fusio_core::profile::{CapShape, ProfileId, SculptRow};
use fusio_core::qmk::archive::Archive;
use fusio_core::qmk::board::Boards;
use fusio_core::qmk::import;
use fusio_core::schema::CaseEntry;
use serde_json::{Value, json};

/// The keyboard `maker/board` with these layouts, and a default keymap for the first.
fn import(
    info: &Value,
    layout: Option<&str>,
    codes: &str,
) -> Result<LayoutImport, ValidationError> {
    import_leaning(info, layout, codes, 3.5)
}

/// The same for a keyboard that leans by this angle.
fn import_leaning(
    info: &Value,
    layout: Option<&str>,
    codes: &str,
    typing_angle_deg: f64,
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
    import::layout(&archive, &board, layout, typing_angle_deg)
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

/// The keymap is for the layout with 1u keys at the end of the number row and an ANSI Enter. The
/// others have larger keys on the same switches.
#[test]
fn every_layout_of_a_board_has_its_enter_and_its_backspace() {
    let row = |row: usize, columns: std::ops::Range<usize>| -> Vec<Value> {
        let key = |x| json!({"x": x, "y": row, "matrix": [row, x]});
        columns.map(key).collect()
    };
    let same = || [row(0, 0..4), row(1, 0..4), row(2, 0..3), row(3, 0..3)].concat();
    let with = |ends: &[Value]| {
        let keys = [same().as_slice(), ends].concat();
        json!({"layout": keys})
    };
    let split = [
        json!({"x": 4, "y": 0, "matrix": [0, 4]}),
        json!({"x": 5, "y": 0, "matrix": [0, 5]}),
        json!({"x": 4, "y": 1, "w": 1.5, "matrix": [1, 4]}),
        json!({"x": 3, "y": 2, "w": 2.25, "matrix": [2, 4]}),
    ];
    let mut whole = split.clone();
    whole[0]["w"] = json!(2);
    let whole = [&whole[..1], &whole[2..]].concat();
    let iso = [
        whole[0].clone(),
        json!({"x": 3, "y": 2, "matrix": [2, 3]}),
        json!({"x": 4.25, "y": 1, "w": 1.25, "h": 2, "matrix": [2, 4]}),
    ];
    let info = json!({"layouts": {
        "LAYOUT_split": with(&split), "LAYOUT_whole": with(&whole), "LAYOUT_iso": with(&iso),
    }});
    let codes_of_keys = "KC_9, KC_0, KC_MINS, KC_EQL, KC_Q, KC_W, KC_E, KC_RBRC, \
        KC_A, KC_S, KC_D, KC_Z, KC_X, KC_C, KC_BSLS, KC_BSPC, KC_DEL, KC_ENT";
    let of = |layout: &str| {
        let keymap = format!("LAYOUT_split({codes_of_keys})");
        import(&info, Some(layout), &keymap).unwrap()
    };
    let ends = |import: &LayoutImport| legends(import)[14..].join(" ");
    let [split, whole, iso] = ["split", "whole", "iso"].map(of);
    assert_eq!(ends(&split), "\\ Backspace Delete Enter");
    assert_eq!(ends(&whole), "Backspace Delete Enter");
    // What only the other layout has, the extra key of ISO, is still not known.
    assert_eq!(ends(&iso), "Backspace Blank Enter");
    assert_eq!(codes(&split), ["rows-inferred"]);
    // They are guesses, and the note says so.
    assert_eq!(codes(&whole), ["rows-inferred", "legend-by-place"]);
    let message = &iso.notes[1].message;
    assert!(message.contains("Backspace (1)") && message.contains("Enter (1)"));
    assert!([split, whole, iso].iter().all(loads));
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
    // The columns of a split are only moved, and an Alice is one also if it is drawn in line.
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

/// Three rows of three letters, and three thumb keys that are in front of them by this much.
fn half(from: f64, thumbs: [f64; 3]) -> Vec<Value> {
    let letters = (0..9).map(|n| json!({"x": from + f64::from(n % 3), "y": n / 3}));
    let thumbs = thumbs.iter().zip(0..);
    let thumbs = thumbs.map(|(y, n)| json!({"x": from + 0.5 + f64::from(n), "y": 3.0 + y}));
    letters.chain(thumbs).collect()
}

/// A split with halves that start here, the second one with legends that are no letters.
fn split(right: f64, thumbs: [f64; 3]) -> LayoutImport {
    split_leaning(right, thumbs, 3.5)
}

fn split_leaning(right: f64, thumbs: [f64; 3], typing_angle_deg: f64) -> LayoutImport {
    let keys = [half(0.0, thumbs), half(right, thumbs)].concat();
    let info = json!({"split": {"enabled": true}, "layouts": {"LAYOUT": {"layout": keys}}});
    let letters = "Q W E A S D Z X C".split(' ');
    let mut codes: Vec<_> = letters.map(|letter| format!("KC_{letter}")).collect();
    codes.resize(24, "KC_1".to_owned());
    let codes = format!("LAYOUT({})", codes.join(", "));
    import_leaning(&info, None, &codes, typing_angle_deg).unwrap()
}

/// Whether a layout asks for a case round each of two halves.
fn has_two_cases(import: &LayoutImport) -> bool {
    matches!(import.layout.case, Some(CaseEntry::Made(case)) if case.split)
}

/// Where the first key of the right half is.
fn start_of_right(import: &LayoutImport) -> f64 {
    import.layout.seats[12].x
}

#[test]
fn the_halves_of_a_split_have_room_for_a_case_each() {
    // The left one ends at 3.5, with its last thumb key.
    for (from, to, note) in [
        (3.5, 5.5, Some("without a gap")),
        (
            4.5,
            5.5,
            Some("only 1u apart. The right one is moved by 1u"),
        ),
        (
            4.17,
            5.5,
            Some("only 0.67u apart. The right one is moved by 1.33u"),
        ),
        (5.5, 5.5, None),
        (9.0, 9.0, None),
    ] {
        let import = split(from, [0.0; 3]);
        assert!(has_two_cases(&import) && loads(&import), "{from}");
        let start = start_of_right(&import);
        assert!((start - to).abs() < 1e-9, "{from}: {start}");
        let moved = import.notes.iter().find(|note| note.code == "halves-moved");
        let message = moved.map(|note| note.message.as_str());
        assert_eq!(message.is_some(), note.is_some(), "{from}");
        if let (Some(message), Some(words)) = (message, note) {
            assert!(message.contains(words), "{message}");
        }
    }
}

#[test]
fn halves_stay_where_they_are_drawn_if_there_is_no_case_for_them() {
    for (angle, start) in [(15.0, 5.5), (15.5, 3.5), (-1.0, 3.5)] {
        let import = split_leaning(3.5, [0.0; 3], angle);
        let has_case = start > 5.0;
        assert_eq!(has_two_cases(&import), has_case, "{angle}");
        assert_eq!(
            codes(&import).contains(&"halves-moved"),
            has_case,
            "{angle}"
        );
        assert!((start_of_right(&import) - start).abs() < 1e-9, "{angle}");
        assert!(loads(&import), "{angle}");
    }
}

#[test]
fn a_board_is_a_split_if_it_or_its_layout_says_so() {
    let keys = json!([half(0.0, [0.0; 3]), half(5.0, [0.0; 3])].concat());
    let of = |name: &str, enabled: bool| {
        let info = json!({"split": {"enabled": enabled}, "layouts": {name: {"layout": keys}}});
        has_two_cases(&import(&info, None, &format!("{name}(KC_A)")).unwrap())
    };
    assert!(of("LAYOUT", true));
    assert!(of("LAYOUT_split_3x3_3", false));
    assert!(!of("LAYOUT", false));
    // This one has two spacebars.
    assert!(!of("LAYOUT_split_space", false));
}

/// A split with keys of the size of 1u at these places: their left edge, their row in the drawing
/// and that in the circuit.
fn wired(keys: &[(f64, f64, u32)]) -> LayoutImport {
    let keys = keys.iter().zip(0..);
    let keys = keys.map(|((x, y, row), n)| json!({"x": x, "y": y, "matrix": [row, n]}));
    let keys: Vec<_> = keys.collect();
    let info = json!({
        "split": {"enabled": true},
        "layouts": {
            // Its keys are in the first and in the last row of the circuit.
            "LAYOUT_all": {"layout": [
                {"x": 0, "y": 0, "matrix": [0, 0]},
                {"x": 1, "y": 0, "matrix": [3, 0]},
            ]},
            "LAYOUT": {"layout": keys},
        },
    });
    import(&info, Some("LAYOUT"), "LAYOUT(KC_A)").unwrap()
}

#[test]
fn the_circuit_says_which_half_a_key_is_on() {
    // Two rows of a whole keyboard, the second one further right. The cut is between keys that touch,
    // and in the second row it is where the first one has a key of the other half.
    let rows = [(0.0, 0.0), (0.75, 1.0)].iter().zip(0..);
    let keys = rows.flat_map(|((from, y), row)| {
        let sides = (0..6).map(move |n| (n, if n < 3 { row } else { row + 2 }));
        sides.map(move |(n, row)| (from + f64::from(n), *y, row))
    });
    let import = wired(&keys.collect::<Vec<_>>());
    assert!(has_two_cases(&import) && loads(&import));
    let places: Vec<f64> = import.layout.seats.iter().map(|seat| seat.x).collect();
    let by = places[3] - 3.0;
    assert!(by >= 2.0, "{by}");
    let expected = [0.0, 1.0, 2.0, 3.0 + by, 4.0 + by, 5.0 + by];
    assert_eq!(places[..6], expected);
    let expected = [0.75, 1.75, 2.75, 3.75 + by, 4.75 + by, 5.75 + by];
    let near = places[6..].iter().zip(expected);
    assert!(
        near.into_iter().all(|(a, b)| (a - b).abs() < 1e-9),
        "{places:?}"
    );
}

#[test]
fn a_layout_that_is_only_one_half_has_one_case() {
    let keys: Vec<_> = (0..6).map(|n| (f64::from(n), 0.0, 1)).collect();
    let import = wired(&keys);
    assert_eq!(import.layout.case, None);
    let places: Vec<f64> = import.layout.seats.iter().map(|seat| seat.x).collect();
    assert_eq!(places, [0.0, 1.0, 2.0, 3.0, 4.0, 5.0]);
    assert!(!codes(&import).contains(&"halves-moved"));
}

#[test]
fn the_thumb_keys_of_a_split_are_probably_turned_if_they_are_in_steps() {
    let has_lost = |thumbs| codes(&split(6.0, thumbs)).contains(&"angles-lost");
    assert!(has_lost([0.25, 0.5, 0.75]));
    assert!(has_lost([0.7, 0.7, 0.2]));
    assert!(!has_lost([0.25; 3]));
    // Whole rows are no steps.
    assert!(!has_lost([0.0, 1.0, 1.0]));
}
