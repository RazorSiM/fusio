//! Legends from default keymaps, with keyboards and keymaps that are made up.

use std::time::{Duration, Instant};

use fusio_core::qmk::archive::Archive;
use fusio_core::qmk::board::{Board, BoardKey, BoardLayout};
use fusio_core::qmk::keymap::{KeyLegend, Keymap, LegendSource, legends};

/// A keymap.c as they are, with comments, names and more than one layer.
const KEYMAP: &str = r#"
/* Copyright // of nobody */
#include QMK_KEYBOARD_H
#define SPACE_FN LT(_NAV, KC_SPC) // a space, too
#define  HOME_A  LCTL_T( KC_A )
#define WRAPPED(a, b) LAYOUT(a, b)
#ifdef WITH_LINK
#error "don't"
#endif

enum layers { _BASE, _NAV };
enum codes { FN_LINK = SAFE_RANGE };
const char *link = "https://example.org/* ; LAYOUT(";
extern const uint16_t other[];

const uint16_t PROGMEM keymaps[][MATRIX_ROWS][MATRIX_COLS] = {
    /* LAYOUT( KC_X ) */
    [_BASE] = LAYOUT_small(
        QK_GESC, KC_Q, HOME_A, // the first row, with a )
        MT(MOD_LSFT | MOD_RSFT, KC_ENT), SPACE_FN, \
        MO(_NAV), KC_MUTE, FN_LINK,
    ),
    [_NAV] = LAYOUT_small(_______, KC_UP, _______, _______, _______, _______, _______, _______)
};
"#;

fn codes(keymap: &Keymap) -> Vec<&str> {
    keymap.codes.iter().map(String::as_str).collect()
}

fn ids(legends: &[Option<String>]) -> Vec<&str> {
    let ids = legends.iter().map(Option::as_deref);
    ids.map(|id| id.unwrap_or("-")).collect()
}

/// A keymap.c with this in its array.
fn layers(layers: &str) -> String {
    format!("const uint16_t PROGMEM keymaps[][1][9] = {{ {layers} }};")
}

fn archive(files: &[(&str, &str)]) -> Archive {
    let files = files.iter();
    let files = files.map(|(path, text)| ((*path).to_owned(), text.as_bytes().to_vec()));
    Archive::from_files("0123abc", "2026-12-21", files)
}

/// A row of 1u keys on the switches of one row, labelled with these.
fn layout(name: &str, labels: &[&str]) -> BoardLayout {
    let keys = labels.iter().zip(0u32..).map(|(label, column)| BoardKey {
        x: f64::from(column),
        y: 0.0,
        w: 1.0,
        h: 1.0,
        r: 0.0,
        rx: 0.0,
        ry: 0.0,
        iso_enter: false,
        label: (!label.is_empty()).then(|| (*label).to_owned()),
        matrix: Some([0, column]),
    });
    BoardLayout {
        name: name.to_owned(),
        aliases: Vec::new(),
        keys: keys.collect(),
    }
}

fn board(name: &str, layouts: Vec<BoardLayout>) -> Board {
    Board {
        name: name.to_owned(),
        standard: false,
        split: false,
        layouts,
    }
}

/// The legends of a board's layout, with a `*` after those that a label says.
fn read(archive: &Archive, board: &Board, layout: usize) -> Vec<String> {
    let legends = legends(archive, board, &board.layouts[layout]).unwrap();
    let text = |key: &KeyLegend| match key.source {
        LegendSource::Keymap => key.legend.clone(),
        LegendSource::Label => format!("{}*", key.legend),
    };
    let keys = legends.iter().map(Option::as_ref);
    keys.map(|key| key.map_or_else(|| "-".to_owned(), text))
        .collect()
}

#[test]
fn a_program_is_read_without_running_it() {
    let keymap = Keymap::from_c(KEYMAP).unwrap();
    assert_eq!(keymap.layout.as_deref(), Some("LAYOUT_small"));
    let expected = [
        "QK_GESC", "KC_Q", "KC_A", "KC_ENT", "KC_SPC", "MO(_NAV)", "KC_MUTE", "FN_LINK",
    ];
    assert_eq!(codes(&keymap), expected);
    let expected = ["Esc", "Q", "A", "Enter", "Space", "Fn", "-", "Fn"];
    assert_eq!(ids(&keymap.legends()), expected);
    // Windows' ends of lines are the same.
    assert_eq!(Keymap::from_c(&KEYMAP.replace('\n', "\r\n")), Some(keymap));
}

#[test]
fn layers_can_be_without_numbers() {
    let text = layers("LAYOUT(KC_A, KC_B), LAYOUT(KC_C, KC_D)");
    assert_eq!(codes(&Keymap::from_c(&text).unwrap()), ["KC_A", "KC_B"]);
}

#[test]
fn only_keymaps_are_read() {
    let other = "const char hands[1][2] = LAYOUT('L', 'R');\n";
    let text = other.to_owned() + &layers("[0] = LAYOUT(KC_A)");
    assert_eq!(codes(&Keymap::from_c(&text).unwrap()), ["KC_A"]);
    for text in [
        "",
        other,
        "LAYOUT(KC_A)",
        "keymaps = LAYOUT(KC_A);",
        "my_keymaps[] = LAYOUT(KC_A);",
        &layers(""),
        &layers("LAYOUT()"),
        &layers("{{ KC_A, KC_B }}"),
        &layers("MY_LAYOUT(KC_A)"),
        &layers("LAYOUT(KC_A, MO(1)"),
        &layers("/* LAYOUT(KC_A)"),
    ] {
        assert_eq!(Keymap::from_c(text), None, "{text}");
    }
}

/// Who uses the array before it is there declares it first.
#[test]
fn a_declaration_or_a_use_is_not_the_definition() {
    let declared = "extern const uint16_t PROGMEM keymaps[][MATRIX_ROWS][MATRIX_COLS];\n";
    let used = "bool starts_with(uint16_t code) {\n\
                    if (keymaps[0][0][0] == code) return true;\n\
                    uint16_t other = keymaps[1][0][0];\n\
                    return other == code;\n\
                }\n";
    let defined = layers("LAYOUT(KC_A), LAYOUT(KC_B)");
    for before in [declared, used, &[declared, used].concat()] {
        let keymap = Keymap::from_c(&(before.to_owned() + &defined));
        assert_eq!(keymap, Keymap::from_c(&defined), "{before}");
        assert_eq!(Keymap::from_c(before), None, "{before}");
    }
    // Nor is one whose layers cannot be read.
    for broken in ["LAYOUT()", "LAYOUT(KC_Z", "LAYOUT( , )"] {
        let keymap = Keymap::from_c(&(layers(broken) + &defined));
        assert_eq!(keymap, Keymap::from_c(&defined), "{broken}");
    }
    // Of two for two cases of an `#if`, the first is read.
    let two = defined.clone() + &layers("LAYOUT(KC_C)");
    assert_eq!(Keymap::from_c(&two), Keymap::from_c(&defined));
}

#[test]
fn names_are_followed_for_three_levels() {
    let text = "#define ONE KC_1\n#define TWO ONE\n#define THREE TWO\n#define FOUR THREE\n\
                #define ROUND ROUND\n#define A_B B_A\n#define B_A A_B\n#define EMPTY\n"
        .to_owned()
        + &layers("LAYOUT(ONE, TWO, THREE, FOUR, ROUND, A_B, EMPTY)");
    let keymap = Keymap::from_c(&text).unwrap();
    let expected = ["KC_1", "KC_1", "KC_1", "ONE", "ROUND", "B_A", "EMPTY"];
    assert_eq!(codes(&keymap), expected);
}

#[test]
fn a_tap_is_what_counts() {
    let text = layers(
        "LAYOUT(LT(1, KC_TAB), MT(MOD_LCTL, KC_ESC), LCTL_T(KC_A), ALL_T(KC_DEL), \
         LT(2, LSFT_T(KC_B)), LCTL(KC_C), LT(), LCTL_T(MO(1)))",
    );
    let legends = Keymap::from_c(&text).unwrap().legends();
    let expected = ["Tab", "Esc", "A", "Delete", "B", "-", "-", "Fn"];
    assert_eq!(ids(&legends), expected);
}

#[test]
fn a_configurators_file_is_read() {
    let text = r#"{"keyboard": "maker/board", "layout": "LAYOUT_small", "layers": [
        ["KC_ESC", "LT(1,KC_SPC)", " MO(1) ", "ANY(KC_A)", 7, "KC_P1"], ["KC_TRNS"]]}"#;
    let keymap = Keymap::from_json(text.as_bytes()).unwrap();
    assert_eq!(keymap.layout.as_deref(), Some("LAYOUT_small"));
    let expected = ["Esc", "Space", "Fn", "-", "-", "Num 1"];
    assert_eq!(ids(&keymap.legends()), expected);
    let loose = "{\"layers\": [ // the first\n[\"KC_A\", \"KC_B\",] ]}";
    let keymap = Keymap::from_json(loose.as_bytes()).unwrap();
    assert_eq!(codes(&keymap), ["KC_A", "KC_B"]);
    for text in [
        "",
        "[]",
        "{}",
        r#"{"layers": []}"#,
        r#"{"layers": [[]]}"#,
        r#"{"layers": {"0": ["KC_A"]}}"#,
        r#"{"layers": [["KC_A"]"#,
    ] {
        assert_eq!(Keymap::from_json(text.as_bytes()), None, "{text}");
    }
    assert_eq!(Keymap::from_json(b"{\"layers\": [[\"\xff\"]]}"), None);
}

/// A board with an F row of four keys, a number row, and a last row of two keys. The keymap's layers
/// are for it.
fn with_f_row() -> Board {
    let mut layout = layout("LAYOUT", &[""; 9]);
    let places = [0.0, 1.0, 2.0, 3.0].map(|x| (x, 0.0));
    let places = places.into_iter().chain([0.0, 1.0, 2.0].map(|x| (x, 1.25)));
    for (key, (x, y)) in layout
        .keys
        .iter_mut()
        .zip(places.chain([(0.0, 2.25), (1.0, 2.25)]))
    {
        (key.x, key.y) = (x, y);
    }
    board("maker/board", vec![layout])
}

/// The first layer has media keys in the F row, a digit of another language and a dead key.
const MEDIA: &str = "KC_ESC, KC_MUTE, KC_NO, KC_MPLY, KC_1, JP_2, KC_0, KC_Z, KC_MNXT";

#[test]
fn an_f_row_with_media_keys_has_the_f_keys_of_a_later_layer() {
    let read = |layers_of_it: &[&str]| {
        let calls = layers_of_it.iter().map(|codes| format!("LAYOUT({codes})"));
        let c = layers(&calls.collect::<Vec<_>>().join(", "));
        let codes = layers_of_it
            .iter()
            .map(|codes| codes.split(", ").collect::<Vec<_>>());
        let json = serde_json::json!({"layers": codes.collect::<Vec<_>>()}).to_string();
        let of = |path: &str, text: &str| read(&archive(&[(path, text)]), &with_f_row(), 0);
        let read = of(PATH, &c);
        assert_eq!(read, of(&PATH.replace("keymap.c", "keymap.json"), &json));
        read.join(" ")
    };
    let nothing = "_______, _______, _______, _______, _______, _______, _______, _______, _______";
    let all_f = "KC_F9, KC_F1, KC_F2, LT(1,KC_F3), KC_F4, KC_F5, KC_F6, KC_F7, KC_F8";
    // Only above the number row, and only where the first layer says nothing.
    let expected = "Esc F1 F2 F3 1 - 0 Z -";
    assert_eq!(read(&[MEDIA, all_f]), expected);
    assert_eq!(read(&[MEDIA, nothing, all_f]), expected);
    // The first later layer that has one counts, for each key by itself.
    let other = "KC_F9, KC_F10, KC_TRNS, KC_Q, KC_F4, KC_F5, KC_F6, KC_F7, KC_F8";
    assert_eq!(read(&[MEDIA, other, all_f]), "Esc F10 F2 F3 1 - 0 Z -");
    // Nothing else is taken from a later layer, and none from one for another layout.
    let not_f = "KC_A, KC_B, KC_F13, KC_HOME, KC_C, KC_D, KC_E, KC_G, KC_H";
    let nothing_more = "Esc - - - 1 - 0 Z -";
    assert_eq!(read(&[MEDIA, not_f]), nothing_more);
    assert_eq!(read(&[MEDIA, "KC_F1, KC_F2, KC_F3"]), nothing_more);
    assert_eq!(read(&[MEDIA]), nothing_more);
    // Without a number row it is a pad, whose keys can be anything.
    let pad = "KC_ESC, KC_MUTE, KC_NO, KC_MPLY, KC_1, KC_2, KC_3, KC_0, KC_MNXT";
    assert_eq!(read(&[pad, all_f]), "Esc - - - 1 2 3 0 -");
}

#[test]
fn f_keys_go_to_other_layouts_as_well() {
    let mut board = with_f_row();
    let mut other = board.layouts[0].clone();
    other.name = "LAYOUT_other".to_owned();
    other.keys.swap(1, 3);
    other.keys[2].w = 2.0;
    board.layouts.push(other);
    let later = "KC_F9, KC_F1, KC_F2, KC_F3, KC_F4, KC_F5, KC_F6, KC_F7, KC_F8";
    let text = layers(&format!("LAYOUT({MEDIA}), LAYOUT({later})"));
    let read = read(&archive(&[(PATH, &text)]), &board, 1);
    assert_eq!(read[..5], ["Esc", "F3", "-", "F1", "1"]);
}

#[test]
fn a_keymap_has_32_layers_at_most() {
    let of = |count: usize| {
        let c = layers(&"LAYOUT(KC_A), ".repeat(count));
        let json = serde_json::json!({"layers": vec![["KC_A"]; count]}).to_string();
        let later = Keymap::from_c(&c).unwrap().later.len();
        let of_json = Keymap::from_json(json.as_bytes()).unwrap().later.len();
        assert_eq!(later, of_json);
        later
    };
    assert_eq!([of(1), of(2), of(32), of(33), of(1000)], [0, 1, 31, 31, 31]);
}

#[test]
fn no_text_is_too_much() {
    let start = Instant::now();
    let many = 1_000_000;
    // Each could need a look at all the rest for every sign, or a call for every bracket.
    for text in [
        "(".repeat(many),
        "/*".repeat(many),
        "\"".repeat(many),
        "'\\".repeat(many),
        "#define ".repeat(many),
        "keymaps[".repeat(many),
        "keymaps[LAYOUT ".repeat(many),
        "keymaps[LAYOUT(".repeat(many),
        "keymaps[];".repeat(many),
        "\\\n".repeat(many),
        layers(&"LAYOUT(".repeat(many)),
        layers(&("LAYOUT(".to_owned() + &"(".repeat(many))),
        layers(&("LAYOUT(".to_owned() + &"KC_A,".repeat(many) + ")")),
        layers(&("LAYOUT(".to_owned() + &"A".repeat(many) + ")")),
        layers(&("LAYOUT".to_owned() + &" ".repeat(many) + "é(KC_A)")),
        "#define A ".to_owned() + &"(".repeat(many) + "\n" + &layers("LAYOUT(") + "é",
    ] {
        assert_eq!(Keymap::from_c(&text), None, "{}", &text[..40]);
    }
    for text in ["[".repeat(many), "{\"layers\":".repeat(many)] {
        assert_eq!(Keymap::from_json(text.as_bytes()), None);
    }
    // Linear, these are some milliseconds each.
    assert!(start.elapsed() < Duration::from_secs(20));

    // Brackets in brackets are no problem, up to what is still a code.
    let nested = |depth: usize| "A_T(".repeat(depth) + "KC_A" + &")".repeat(depth);
    let read = |depth| Keymap::from_c(&layers(&format!("LAYOUT({})", nested(depth))));
    assert_eq!(codes(&read(16).unwrap()), ["KC_A"]);
    assert_eq!(read(17), None);
    let keys = |count: usize| "KC_A,".repeat(count);
    let read = |count| Keymap::from_c(&layers(&format!("LAYOUT({})", keys(count))));
    assert_eq!(read(400).unwrap().codes.len(), 400);
    assert_eq!(read(401), None);
}

#[test]
fn half_a_file_is_no_problem() {
    for at in (0..KEYMAP.len()).filter(|&at| KEYMAP.is_char_boundary(at)) {
        // Only that it returns.
        let _ = Keymap::from_c(&KEYMAP[..at]);
        let _ = Keymap::from_c(&KEYMAP[at..]);
    }
}

#[test]
fn the_nearest_keymap_is_the_boards() {
    let one = |code: &str| layers(&format!("[0] = LAYOUT({code})"));
    let json = |code: &str| format!(r#"{{"layout": "LAYOUT", "layers": [["{code}"]]}}"#);
    let far = one("KC_F");
    let mut files = vec![
        ("keyboards/maker/keymaps/default/keymap.c", far.as_str()),
        ("keyboards/maker/board/keymaps/other/keymap.c", "no"),
    ];
    let code = |files: &[(&str, &str)]| {
        let board = board("maker/board/rev1", Vec::new());
        Keymap::of(&archive(files), &board).map(|keymap| keymap.codes.join(" "))
    };
    assert_eq!(code(&files).as_deref(), Some("KC_F"));
    let near = one("KC_N");
    files.push(("keyboards/maker/board/keymaps/default/keymap.c", &near));
    assert_eq!(code(&files).as_deref(), Some("KC_N"));
    // This one has settings only.
    files.push(("keyboards/maker/board/keymaps/default/keymap.json", "{}"));
    assert_eq!(code(&files).as_deref(), Some("KC_N"));
    let own = json("KC_O");
    let path = "keyboards/maker/board/rev1/keymaps/default/keymap.json";
    files.push((path, &own));
    assert_eq!(code(&files).as_deref(), Some("KC_O"));
    assert_eq!(code(&files[1..2]), None);
}

#[test]
fn a_standard_layout_has_a_keymap_of_its_own() {
    let text = layers("[0] = LAYOUT_ortho_1x2(KC_A, KC_B)");
    let path = "layouts/default/ortho_1x2/default_ortho_1x2/keymap.c";
    let archive = archive(&[(path, &text)]);
    let layouts = || vec![layout("LAYOUT_ortho_1x2", &["", ""])];
    let standard = Board {
        standard: true,
        ..board("ortho_1x2", layouts())
    };
    assert_eq!(read(&archive, &standard, 0), ["A", "B"]);
    // A board that has no keymap, but a layout with that name.
    assert_eq!(
        read(&archive, &board("maker/board", layouts()), 0),
        ["A", "B"]
    );
}

/// The standard layout lists the ISO Enter with the row of its front half, and this board with that
/// of its back half.
#[test]
fn a_layout_named_after_a_standard_one_can_list_its_keys_in_another_order() {
    let text = layers("[0] = LAYOUT_iso(KC_F1, KC_P, KC_CAPS, KC_A, KC_ENT, KC_LSFT)");
    let info = r#"{"layouts": {"LAYOUT_iso": {"layout": [
        {"x": 0, "y": 0}, {"x": 1, "y": 1.25},
        {"x": 0, "y": 2.25}, {"x": 1, "y": 2.25}, {"x": 2.25, "y": 1.25, "w": 1.25, "h": 2},
        {"x": 0, "y": 3.25}
    ]}}}"#;
    let archive = archive(&[
        ("layouts/default/iso/default_iso/keymap.c", &text),
        ("layouts/default/iso/info.json", info),
    ]);
    // Further right on its page, with this gap below its first row.
    let read_with = |gap: f64, shift_width: f64| {
        let mut iso = layout("LAYOUT_iso", &[""; 6]);
        let front = 2.0 + gap;
        let places = [
            (5.0, 0.0),
            (6.0, 1.0 + gap),
            (7.0, 1.0 + gap),
            (5.0, front),
            (6.0, front),
            (5.0, front + 1.0),
        ];
        for (key, (x, y)) in iso.keys.iter_mut().zip(places) {
            (key.x, key.y) = (x, y);
        }
        let enter = &mut iso.keys[2];
        (enter.w, enter.h, enter.iso_enter) = (1.5, 2.0, true);
        iso.keys[5].w = shift_width;
        read(&archive, &board("maker/board", vec![iso]), 0)
    };
    let expected = ["F1", "P", "Enter", "Caps Lock", "A", "Shift"];
    assert_eq!(read_with(0.25, 1.0), expected);
    assert_eq!(read_with(0.5, 1.0), expected);
    // With a key that the standard layout does not have, only the order is left to go by.
    let in_order = ["F1", "P", "Caps Lock", "A", "Enter", "Shift"];
    assert_eq!(read_with(0.25, 1.25), in_order);
}

#[test]
fn a_keymap_with_the_same_letters_in_every_row_says_nothing() {
    let path = "layouts/default/ortho_4x2/default_ortho_4x2/keymap.c";
    let read_with = |codes: &str| {
        let text = layers(&format!("[0] = LAYOUT_ortho_4x2({codes})"));
        let standard = Board {
            standard: true,
            ..board("ortho_4x2", vec![layout("LAYOUT_ortho_4x2", &[""; 8])])
        };
        read(&archive(&[(path, &text)]), &standard, 0)
    };
    let filler = "KC_A, KC_B, KC_A, KC_B, KC_A, KC_B, KC_A, KC_B";
    assert_eq!(read_with(filler), ["-"; 8]);
    // A split has a B on both sides, and two keys for Shift and more.
    let split = "KC_B, KC_B, KC_Y, KC_Y, KC_LSFT, KC_LSFT, KC_LSFT, KC_LSFT";
    let expected = ["B", "B", "Y", "Y", "Shift", "Shift", "Shift", "Shift"];
    assert_eq!(read_with(split), expected);
}

#[test]
fn a_keymap_is_for_the_layout_that_it_names_or_that_has_as_many_keys() {
    let keymap = |name: &str| Keymap::from_c(&layers(&format!("{name}(KC_A, KC_B)"))).unwrap();
    let keys = |count| vec![""; count];
    let mut also_two = layout("LAYOUT_also_two", &keys(2));
    also_two.aliases = vec!["LAYOUT_duo".to_owned()];
    let board = board(
        "maker/board",
        vec![
            layout("LAYOUT_three", &keys(3)),
            layout("LAYOUT_two", &keys(2)),
            also_two,
        ],
    );
    for (name, expected) in [
        ("LAYOUT_also_two", "LAYOUT_also_two"),
        ("LAYOUT_two", "LAYOUT_two"),
        ("LAYOUT_duo", "LAYOUT_also_two"),
        ("LAYOUT_ALSO_TWO", "LAYOUT_also_two"),
        // A name that nobody knows, and one with another number of keys.
        ("LAYOUT", "LAYOUT_two"),
        ("LAYOUT_three", "LAYOUT_two"),
    ] {
        let found = keymap(name).layout(&board).unwrap();
        assert_eq!(found.name, expected, "{name}");
    }
    let one = Keymap::from_c(&layers("LAYOUT(KC_A)")).unwrap();
    assert_eq!(one.layout(&board), None);
}

const PATH: &str = "keyboards/maker/board/keymaps/default/keymap.c";

#[test]
fn other_layouts_have_the_keys_that_are_the_same_in_both() {
    let text = layers("[0] = LAYOUT_all(KC_A, KC_BSLS, KC_DEL, KC_ENT, KC_B, KC_C)");
    let mut all = layout("LAYOUT_all", &["", "", "", "", "", ""]);
    // Two keys on one switch.
    all.keys[5].matrix = Some([0, 4]);
    // The same switches in another order: a 2u key in place of two, and one that is only here.
    let mut other = layout("LAYOUT_other", &["", "", "", "", "", ""]);
    let places = [[0, 3], [0, 0], [0, 1], [0, 4], [9, 9]];
    for (key, place) in other.keys.iter_mut().zip(places) {
        key.matrix = Some(place);
    }
    other.keys[2].w = 2.0;
    other.keys[5].matrix = None;
    let board = board("maker/board", vec![all, other]);
    let archive = archive(&[(PATH, &text)]);
    let own = ["A", "\\", "Delete", "Enter", "B", "C"];
    assert_eq!(read(&archive, &board, 0), own);
    let carried = ["Enter", "A", "-", "-", "-", "-"];
    assert_eq!(read(&archive, &board, 1), carried);
}

#[test]
fn a_label_is_next_if_it_is_a_legend() {
    let text = layers("LAYOUT(KC_ESC, KC_MUTE, KC_MUTE, KC_MUTE, KC_MUTE, KC_MUTE, KC_MUTE)");
    let archive = archive(&[(PATH, &text)]);
    let read = |labels: [&str; 7]| {
        let board = board("maker/board", vec![layout("LAYOUT", &labels)]);
        read(&archive, &board, 0)
    };
    // The keymap goes first, and a text of the board's own is no legend.
    assert_eq!(
        read(["Tab", "Del", "! 1", "\"\n'", "KC_PGUP", "grv", "Mute"]),
        ["Esc", "Delete*", "1*", "'*", "Page Up*", "`*", "-"]
    );
    assert_eq!(
        read(["Esc", "Fn2", "MO(1)", "", " ", "Caps Lock", "K12"]),
        ["Esc", "Fn*", "Fn*", "-", "-", "Caps Lock*", "-"]
    );
    // Places in the matrix and numbers: the F1 and the 7 are none either.
    let nothing = ["Esc", "-", "-", "-", "-", "-", "-"];
    assert_eq!(read(["A1", "B1", "C1", "D1", "E1", "F1", "G1"]), nothing);
    assert_eq!(read(["7", "8", "9", "10", "11", "12", "13"]), nothing);
    assert_eq!(
        read(["0,0", "0,1", "(0,2)", "K03", "k04", "K12", "R1"]),
        nothing
    );
    // A label that is as long as a book is not looked at.
    let long = "<".repeat(1_000_000);
    assert_eq!(read(["", &long, "Up", "", "", "", ""])[1..3], ["-", "Up*"]);
}

#[test]
fn a_board_without_a_keymap_has_its_labels() {
    let labelled = board("maker/board", vec![layout("LAYOUT", &["Q", "Shift"])]);
    let bare = board("maker/board", vec![layout("LAYOUT", &["", ""])]);
    let empty = Archive::default();
    assert_eq!(read(&empty, &labelled, 0), ["Q*", "Shift*"]);
    assert_eq!(read(&empty, &bare, 0), ["-", "-"]);
    // One that is for no layout of the board says nothing.
    let text = layers("LAYOUT(KC_A, KC_B, KC_C)");
    assert_eq!(read(&archive(&[(PATH, &text)]), &bare, 0), ["-", "-"]);
}
