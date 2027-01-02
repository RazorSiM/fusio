//! Keyboards as the editor writes them become kits and layouts.

use std::collections::BTreeMap;

use fusio_core::ValidationError;
use fusio_core::kit::keyset::Keyset;
use fusio_core::kit::kle::{KitImport, Kle, LayoutImport};
use fusio_core::layout::ExampleBoard;
use fusio_core::profile::SculptRow::{self, R1, R2, R3, R4};
use fusio_core::profile::{CapShape, Homing, ProfileId};
use fusio_core::schema::{self, FileKind, KeyEntry, KeyHoming, KitFile, LayoutFile, SeatEntry};
use fusio_core::surface::legends::{ModifierForm, Script};
use kurbo::{Affine, Point, Rect};
use serde_json::{Value, json};

const ANSI: &str = include_str!("golden/kle_ansi_104.json");
const ISO: &str = include_str!("golden/kle_iso_105.json");
const FORTY: &str = include_str!("golden/kle_ortho_40.json");
const SIXTY: &str = include_str!("golden/kle_60_7u.txt");
const SPLIT: &str = include_str!("golden/kle_split_rotated.json");

fn read(text: &str) -> Kle {
    Kle::read(text, "board.json").unwrap()
}

fn kit(text: &str) -> KitImport {
    read(text).kit("Kit").unwrap()
}

fn layout(text: &str) -> LayoutImport {
    read(text).layout("Layout", 6.0).unwrap()
}

fn codes(notes: &[fusio_core::kit::kle::Note]) -> Vec<&str> {
    notes.iter().map(|note| note.code).collect()
}

/// What is wrong with a file, as paths and codes.
fn problems(text: &str) -> Vec<(String, String)> {
    let error = Kle::read(text, "board.json").unwrap_err();
    let problems = error.into_iter().map(|problem| {
        assert_eq!(problem.file, "board.json");
        assert_ne!(problem.message, "");
        (problem.path, problem.code.into_owned())
    });
    problems.collect()
}

#[test]
fn standard_boards_are_the_example_boards_seat_by_seat() {
    let cases = [
        (ANSI, ExampleBoard::FullAnsi),
        (ISO, ExampleBoard::FullIso),
        (SIXTY, ExampleBoard::Hhkb7u),
        (FORTY, ExampleBoard::Ortho4x12),
    ];
    for (text, board) in cases {
        let imported = kit(text);
        let mut actual: Vec<_> = imported
            .kit
            .keys
            .into_iter()
            .map(|key| {
                (
                    format!("{:.4} {:.4}", key.x, key.y),
                    format!("{:.4} {:.4}", key.w, key.h),
                    key.row,
                    key.shape,
                    key.legend,
                )
            })
            .collect();
        actual.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.4.cmp(&b.4)));

        let mut expected: Vec<_> = board
            .layout()
            .seats
            .into_iter()
            .map(|seat| {
                let x = if matches!(board, ExampleBoard::FullAnsi | ExampleBoard::FullIso)
                    && seat.x >= 18.5
                {
                    seat.x + 0.25
                } else {
                    seat.x
                };
                (
                    format!("{:.4} {:.4}", x, seat.y),
                    format!("{:.4} {:.4}", seat.w, seat.h),
                    seat.row,
                    seat.shape,
                    seat.accepted_legends[0].clone(),
                )
            })
            .collect();
        expected.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.4.cmp(&b.4)));

        assert_eq!(actual.len(), expected.len(), "{board}");
        assert_eq!(actual, expected, "{board}");
        assert!(imported.palette.contains("alpha-cap"));
        let styles: Vec<&str> = imported.styles.names().collect();
        assert_eq!(styles, ["alpha", "mod", "accent"]);
    }
}

#[test]
fn icons_on_the_labels_are_icons_on_the_keys() {
    let forms: Vec<(String, ModifierForm)> = kit(FORTY)
        .kit
        .keys
        .into_iter()
        .filter_map(|key| Some((key.legend, key.form?)))
        .collect();
    let icon = |legend: &str| (legend.to_owned(), ModifierForm::Icon);
    assert_eq!(forms, [icon("Tab"), icon("Backspace"), icon("Shift")]);
}

#[test]
fn every_board_is_a_valid_kit_in_a_valid_keyset() {
    for (text, keys) in [
        (ANSI, 104),
        (ISO, 105),
        (FORTY, 47),
        (SIXTY, 60),
        (SPLIT, 52),
    ] {
        let KitImport {
            kit,
            palette,
            styles,
            notes,
        } = kit(text);
        let written = schema::write(&kit).unwrap();
        let mut problems = ValidationError::new();
        let back: Option<KitFile> = schema::read(&written, "kit.json", &mut problems);
        assert_eq!((back.as_ref(), problems.len()), (Some(&kit), 0));
        let value: Value = serde_json::from_str(&written).unwrap();
        assert!(jsonschema::is_valid(&FileKind::Kit.schema(), &value));
        assert!(!codes(&notes).contains(&"overlapping-keys"));

        let folder = tempfile::tempdir().unwrap();
        let keyset = json!({
            "schema_version": 1, "name": "Test", "palette": palette, "styles": styles,
            "kits": [{"kit": "board", "at": [0, 0]}],
        });
        std::fs::create_dir(folder.path().join("kits")).unwrap();
        std::fs::write(folder.path().join("keyset.json"), keyset.to_string()).unwrap();
        std::fs::write(folder.path().join("kits/board.json"), written).unwrap();
        let keyset = Keyset::load(folder.path()).unwrap_or_else(|error| panic!("{error}"));
        assert_eq!(keyset.keys().count(), keys);
    }
}

#[test]
fn every_board_is_a_valid_layout() {
    for (text, seats) in [
        (ANSI, 104),
        (ISO, 105),
        (FORTY, 47),
        (SIXTY, 60),
        (SPLIT, 52),
    ] {
        let LayoutImport { layout, .. } = read(text).layout("Board", 4.5).unwrap();
        assert_eq!((layout.seats.len(), layout.typing_angle_deg), (seats, 4.5));
        let written = schema::write(&layout).unwrap();
        let mut problems = ValidationError::new();
        let back: Option<LayoutFile> = schema::read(&written, "layout.json", &mut problems);
        assert_eq!((back.as_ref(), problems.len()), (Some(&layout), 0));
        let value: Value = serde_json::from_str(&written).unwrap();
        assert!(jsonschema::is_valid(&FileKind::Layout.schema(), &value));
    }
    assert_eq!(read(ANSI).name(), Some("ANSI 104"));
    assert_eq!(read(SIXTY).name(), None);
}

#[test]
fn only_what_was_guessed_is_noted() {
    assert_eq!(codes(&kit(ANSI).notes), ["rows-inferred"]);
    assert_eq!(kit(ISO).notes, []);
    assert_eq!(
        codes(&layout(FORTY).notes),
        ["guessed-space", "rows-inferred"]
    );
}

// ---------------------------------------------------------------------------------------- rows

/// The sculpt rows of a board's keys, by legend.
fn rows(text: &str) -> BTreeMap<String, SculptRow> {
    let seats = layout(text).layout.seats.into_iter();
    seats
        .map(|mut seat| (seat.accepted_legends.swap_remove(0), seat.row))
        .collect()
}

#[test]
fn a_rotated_split_has_the_rows_of_its_halves() {
    let rows = rows(SPLIT);
    for (legends, row) in [
        ("Esc 1 5 6 0 Backspace", R1),
        ("Tab Q T Y P \\", R2),
        ("Ctrl A G H ; Enter", R3),
        ("Shift Z B N / Alt Space Win", R4),
    ] {
        for legend in legends.split(' ') {
            assert_eq!(rows[legend], row, "{legend}");
        }
    }
}

#[test]
fn staggered_columns_have_the_rows_of_their_letters() {
    // Each column of a hand is a little higher or lower than the next one.
    let columns = [
        (0.75, ["", "Tab", "Ctrl", "Shift"]),
        (0.75, ["!\n1", "Q", "A", "Z"]),
        (0.25, ["@\n2", "W", "S", "X"]),
        (0.0, ["#\n3", "E", "D", "C"]),
        (0.25, ["$\n4", "R", "F", "V"]),
    ];
    let mut board = Vec::new();
    // Where the editor's next row would be.
    let mut next = 0.0;
    for (x, (top, column)) in columns.into_iter().enumerate() {
        for (row, label) in column.into_iter().enumerate() {
            let y = top + row as f64;
            board.push(json!([{"x": x, "y": y - next}, label]));
            next = y + 1.0;
        }
    }
    board.push(json!([{"x": 3.5, "y": 4.25 - next}, "Fn"]));
    board.push(json!([{"r": 20, "rx": 5, "ry": 4}, "Alt"]));
    let rows = rows(&json!(board).to_string());
    for (legends, row) in [
        ("Blank 1 2 3 4", R1),
        ("Tab Q W E R", R2),
        ("Ctrl A S D F", R3),
        ("Shift Z X C V Fn Alt", R4),
    ] {
        for legend in legends.split(' ') {
            assert_eq!(rows[legend], row, "{legend}");
        }
    }
}

#[test]
fn a_board_without_letters_is_counted_from_the_bottom() {
    let row = |keys: usize| vec![""; keys];
    let blank = json!([row(3), row(3), row(3), row(3), row(3), row(3)]).to_string();
    let seats = layout(&blank).layout.seats;
    let rows: Vec<SculptRow> = seats.iter().step_by(3).map(|seat| seat.row).collect();
    assert_eq!(rows, [R1, R1, R2, R3, R4, R4]);
}

#[test]
fn sa_caps_are_in_the_rows_that_the_file_says_or_that_sa_has_there() {
    let named =
        kit(r#"[[{"p": "SA R1"}, "!\n1"], [{"p": "SA R4"}, "Z"], [{"p": "SA R3"}, "Ctrl"]]"#);
    let rows = |import: &KitImport| -> Vec<SculptRow> {
        import.kit.keys.iter().map(|key| key.row).collect()
    };
    assert_eq!(rows(&named), [R1, R4, R3]);
    assert_eq!(named.kit.profile, Some(ProfileId::Sa));
    assert!(named.notes.is_empty(), "{:?}", named.notes);
    // Without rows they go by the places, and the bottom row is level.
    let board = r#"[["!\n1", "@\n2"], ["Q", "W"], ["A", "S"], ["Z", "X"], ["Ctrl", "Alt"]]"#;
    let sa = kit(&board.replacen('[', r#"[[{"p": "SA"}, ""], "#, 1));
    assert_eq!(rows(&sa)[1..], [R1, R1, R2, R2, R3, R3, R4, R4, R3, R3]);
    let cherry = kit(board);
    assert_eq!(rows(&cherry), [R1, R1, R2, R2, R3, R3, R4, R4, R4, R4]);
}

/// The rows of a layout are those of the caps, as in a kit.
#[test]
fn a_layout_has_the_rows_of_the_caps_in_the_file() {
    let rows = |text: &str| -> Vec<SculptRow> {
        let rows: Vec<_> = layout(text)
            .layout
            .seats
            .iter()
            .map(|seat| seat.row)
            .collect();
        let keys = kit(text).kit.keys;
        assert_eq!(rows, keys.iter().map(|key| key.row).collect::<Vec<_>>());
        rows
    };
    let board = |[top, bottom]: [&str; 2]| {
        format!(r#"[[{top}"Q", "W"], ["A", "S"], ["Z", "X"], [{bottom}"Ctrl", {{"w": 6.25}}, ""]]"#)
    };
    let sa = r#"{"p": "SA"}, "#;
    assert_eq!(rows(&board(["", ""])), [R2, R2, R3, R3, R4, R4, R4, R4]);
    assert_eq!(rows(&board([sa, ""])), [R2, R2, R3, R3, R4, R4, R3, R3]);
    // Some makers have an R4 there on SA caps as well.
    let named = board([sa, r#"{"p": "SA R4"}, "#]);
    assert_eq!(rows(&named), [R2, R2, R3, R3, R4, R4, R4, R4]);
}

#[test]
fn a_file_has_caps_of_one_profile() {
    let text = r#"[["Esc", {"p": "SA R1"}, "1"], [{"p": "GMK R5"}, "Q", "W"], [{"p": "SA"}, "A"]]"#;
    assert_eq!(
        problems(text),
        [("[1][1]".to_owned(), "mixed-profiles".to_owned())]
    );
    // The first keys may leave it out: they are such caps as well.
    let import = kit(r#"[["Z"], [{"p": "SA"}, "Ctrl"]]"#);
    let rows: Vec<SculptRow> = import.kit.keys.iter().map(|key| key.row).collect();
    assert_eq!(rows, [R4, R3]);
    assert_eq!(import.kit.profile, Some(ProfileId::Sa));
}

#[test]
fn a_profile_fusio_does_not_have_does_not_name_the_rows() {
    let text = r#"[[{"p": "OEM R4"}, "Q"], ["A"], [{"p": ""}, "Z"]]"#;
    let import = kit(text);
    let rows: Vec<SculptRow> = import.kit.keys.iter().map(|key| key.row).collect();
    assert_eq!(rows, [R2, R3, R4]);
    assert_eq!(codes(&import.notes), ["other-profile", "rows-inferred"]);
    assert_eq!(import.kit.profile, None);
}

// -------------------------------------------------------------------------------------- shapes

/// The size, shape and row of the only key.
fn cap(text: &str) -> (Rect, Option<CapShape>, SculptRow) {
    let layout = layout(text).layout;
    let [seat] = layout.seats.as_slice() else {
        panic!("{layout:?}")
    };
    let rect = Rect::new(seat.x, seat.y, seat.x + seat.w, seat.y + seat.h);
    (rect, seat.shape, seat.row)
}

#[test]
fn a_stepped_caps_lock_can_be_drawn_in_three_ways() {
    let expected = (Rect::new(0.0, 0.0, 1.75, 1.0), Some(CapShape::Stepped), R3);
    for (drawn, notes) in [
        (r#""w": 1.25, "w2": 1.75"#, 0),
        (r#""w": 1.75, "w2": 1.25"#, 0),
        (r#""w": 1.75"#, 1),
    ] {
        let text = format!(r#"[[{{"p": "CHERRY R3", {drawn}, "l": true}}, "Caps Lock"]]"#);
        assert_eq!(cap(&text), expected);
        assert_eq!(codes(&layout(&text).notes), vec!["guessed-step"; notes]);
    }
    // Without `l` it is not stepped, whatever its second rectangle is.
    let plain = cap(r#"[[{"p": "CHERRY R3", "w": 1.25, "w2": 1.75}, "Caps Lock"]]"#);
    assert_eq!(plain, (expected.0, None, R3));
    // The raised part is on the left.
    assert_eq!(
        problems(r#"[[{"w": 1.25, "w2": 1.75, "x2": -0.5, "l": true}, "Caps Lock"]]"#),
        [("[0][1]".to_owned(), "unknown-cap-shape".to_owned())]
    );
}

#[test]
fn enters_with_two_rows_are_known_by_their_outline() {
    let iso = (Rect::new(0.0, 0.0, 1.5, 2.0), Some(CapShape::Iso), R3);
    let big = (Rect::new(0.0, 0.0, 2.25, 2.0), Some(CapShape::BigEnter), R2);
    for (drawn, expected) in [
        (
            r#""x": 0.25, "w": 1.25, "h": 2, "w2": 1.5, "h2": 1, "x2": -0.25"#,
            iso,
        ),
        // From the wide row.
        (r#""w": 1.5, "h": 1, "w2": 1.25, "h2": 2, "x2": 0.25"#, iso),
        (
            r#""x": 0.75, "w": 1.5, "h": 2, "w2": 2.25, "h2": 1, "x2": -0.75, "y2": 1"#,
            big,
        ),
        (
            r#""y": 1, "w": 2.25, "w2": 1.5, "h2": 2, "x2": 0.75, "y2": -1"#,
            big,
        ),
    ] {
        let text = format!("[[{{{drawn}}}, \"Enter\"]]");
        assert_eq!(cap(&text), expected, "{drawn}");
    }
    let mirrored = r#"[["A", {"w": 1.25, "h": 2, "w2": 1.5, "h2": 1}, "Enter"]]"#;
    assert_eq!(
        problems(mirrored),
        [("[0][2]".to_owned(), "unknown-cap-shape".to_owned())]
    );
}

#[test]
fn spacebars_are_convex() {
    let bottom = |space: &str| format!(r#"[["Q"], ["A"], ["Z"], ["Ctrl", {space}, "Alt"]]"#);
    for (space, shape, notes) in [
        (r#"{"w": 6.25}, """#, None, 1),
        (r#"{"w": 2}, """#, None, 2),
        (r#"{"w": 1.5}, "Space""#, None, 1),
        (
            r#"{"p": "CHERRY SPACE", "w": 1.25}, "Fn", {"p": "CHERRY"}"#,
            Some(CapShape::Convex),
            1,
        ),
    ] {
        let import = layout(&bottom(space));
        let seat = &import.layout.seats[4];
        let is_space = seat.accepted_legends == ["Space"];
        assert_eq!(
            (seat.shape, seat.row, is_space),
            (shape, R4, shape.is_none())
        );
        assert_eq!(import.notes.len(), notes, "{:?}", import.notes);
    }
    let short = layout(&bottom(r#"{"w": 1.5}, """#));
    assert_eq!(short.layout.seats[4].accepted_legends, ["Blank"]);
}

// ----------------------------------------------------------------------------------- rotation

/// The corners of a key from the back left one, clockwise, turned about a point.
fn corners(rect: Rect, degrees: f64, pivot: Point) -> [Point; 4] {
    let turn = Affine::rotate_about(degrees.to_radians(), pivot);
    [
        (rect.x0, rect.y0),
        (rect.x1, rect.y0),
        (rect.x1, rect.y1),
        (rect.x0, rect.y1),
    ]
    .map(|corner| turn * Point::from(corner))
}

fn seat_corners(seat: &SeatEntry) -> [Point; 4] {
    let rect = Rect::new(seat.x, seat.y, seat.x + seat.w, seat.y + seat.h);
    corners(rect, seat.rotation_deg, Point::new(seat.rx, seat.ry))
}

fn key_corners(key: &KeyEntry) -> [Point; 4] {
    let rect = Rect::new(key.x, key.y, key.x + key.w, key.y + key.h);
    corners(rect, key.rotation_deg, rect.center())
}

#[test]
fn rotated_keys_are_where_the_editor_draws_them() {
    // With x to the right and y down, a quarter turn clockwise takes (1, 0) to (0, 1), and 30
    // degrees take it to (0.8660254, 0.5).
    let text = r#"[
        ["A"],
        [{"r": 90, "rx": 2, "ry": 1}, "B", {"w": 1.5}, "C"],
        [{"x": 1}, "D"],
        [{"r": 30, "rx": 5, "ry": 2, "y": -1, "x": 1}, "E"]
    ]"#;
    let expected = [
        [(0.0, 0.0), (1.0, 0.0), (1.0, 1.0), (0.0, 1.0)],
        [(2.0, 1.0), (2.0, 2.0), (1.0, 2.0), (1.0, 1.0)],
        [(2.0, 2.0), (2.0, 3.5), (1.0, 3.5), (1.0, 2.0)],
        // The second row of the turned part, 1u in.
        [(1.0, 2.0), (1.0, 3.0), (0.0, 3.0), (0.0, 2.0)],
        // From (1, -1) off the pivot: (0.8660254 + 0.5, 0.5 - 0.8660254), and so on.
        [
            (6.366_025_4, 1.633_974_6),
            (7.232_050_8, 2.133_974_6),
            (6.732_050_8, 3.0),
            (5.866_025_4, 2.5),
        ],
    ];
    let seats = layout(text).layout.seats;
    let keys = kit(text).kit.keys;
    assert_eq!((seats.len(), keys.len()), (5, 5));
    for ((seat, key), expected) in seats.iter().zip(&keys).zip(expected) {
        for corners in [seat_corners(seat), key_corners(key)] {
            for (corner, expected) in corners.into_iter().zip(expected) {
                let off = (corner - Point::from(expected)).hypot();
                assert!(off < 1e-6, "{seat:?}: {corners:?}");
            }
        }
    }
    let turned = SeatEntry {
        w: 1.5,
        rotation_deg: 90.0,
        rx: 2.0,
        ry: 1.0,
        ..SeatEntry::new(3.0, 1.0, seats[2].row, "C")
    };
    assert_eq!(seats[2], turned);
    assert_eq!(
        problems(r#"[["A", {"r": 10}, "B"]]"#),
        [("[0][1].r".to_owned(), "misplaced-rotation".to_owned())]
    );
}

// ------------------------------------------------------------------------------------- labels

#[test]
fn alignments_put_labels_in_their_slots() {
    // The lines that an alignment has no place for are not shown, so they do not count.
    for (align, lines, legend) in [
        ([0, 4], "/\n7\n\n{", "7 / {"),
        ([1, 5], "!\n1\n\nQ", "1"),
        ([2, 6], "Q\n1\n@\n2", "Q @"),
        ([3, 7], "Q\n\n@", "Q"),
    ] {
        for align in align {
            let import = kit(&json!([[{"a": align}, lines]]).to_string());
            assert_eq!(import.kit.keys[0].legend, legend, "{align}");
            assert_eq!(codes(&import.notes), ["rows-inferred"], "{align}");
        }
    }
    let front = kit(r#"[["Q\n\n\n\nMute"]]"#);
    assert_eq!(front.kit.keys[0].legend, "Q");
    assert_eq!(front.notes.last().unwrap().code, "label-dropped");
}

#[test]
fn labels_that_are_no_standard_legend_are_the_keys_own() {
    let import = kit(r#"[["Macro 1", "Q\n\n\n1", "Hyper"]]"#);
    let legends: Vec<&str> = import
        .kit
        .keys
        .iter()
        .map(|key| key.legend.as_str())
        .collect();
    assert_eq!(legends, ["text:Macro 1", "Q", "text:Hyper"]);
    let notes: Vec<_> = import
        .notes
        .iter()
        .map(|note| (note.key, note.path.as_str(), note.code))
        .collect();
    assert_eq!(
        notes,
        [
            (None, "", "rows-inferred"),
            (Some(0), "[0][0]", "literal-label"),
            (Some(1), "[0][1]", "label-dropped"),
            (Some(2), "[0][2]", "literal-label"),
        ]
    );
}

#[test]
fn sublegends_become_the_kits_script() {
    let red = "#000000\n\n\n#cc0000";
    let text = json!([
        [{"t": red}, "!\n1\n\nぬ", "Q\n\n\nた", "`\n@\n\n゛", {"t": "#000000"}, "Tab"],
        [{"t": red, "n": true}, "F\n\n\nは", "J\n\n\nま"],
    ]);
    let import = kit(&text.to_string());
    assert_eq!(import.kit.legends.script, Some(Script::Hiragana));
    let keys = &import.kit.keys;
    assert_eq!(keys[2].legend, "JIS @");
    // F has the kit's usual homing, and the file marks no other key.
    assert_eq!(
        (keys[4].homing, keys[5].homing),
        (None, Some(KeyHoming::None))
    );
    assert_eq!(
        import.styles.len(),
        1,
        "a key without a sublegend has no style of its own"
    );
    let alpha = import.styles.get("alpha").unwrap();
    assert_eq!(alpha.sub.as_deref(), Some("alpha-sub"));

    let mixed = kit(r#"[["Q\n\n\nた", "W\n\n\nЦ"]]"#);
    assert_eq!(mixed.kit.legends.script, None);
    assert!(codes(&mixed.notes).contains(&"script-dropped"));
}

#[test]
fn homing_is_as_the_file_marks_it() {
    let homings = |text: &str| -> Vec<Option<KeyHoming>> {
        kit(text).kit.keys.iter().map(|key| key.homing).collect()
    };
    // Without a mark it is the kit's business.
    assert_eq!(homings(r#"[["F", "G", "J"]]"#), [None, None, None]);
    // F has its usual bar, G has one and J has none.
    assert_eq!(
        homings(r#"[[{"n": true}, "F", {"n": true}, "G", "J"]]"#),
        [None, Some(KeyHoming::Bar), Some(KeyHoming::None)]
    );
    let import = layout(r#"[[{"n": true}, "F", {"n": true, "w": 1.75, "l": true}, "Caps", "J"]]"#);
    let homings: Vec<_> = import.layout.seats.iter().map(|seat| seat.homing).collect();
    // Which homing F has is up to the kit.
    assert_eq!(homings, [None, None, None]);
    assert!(codes(&import.notes).contains(&"homing-dropped"));
}

/// On a layout such as Colemak, other keys than F and J are marked.
#[test]
fn a_marked_key_has_the_homing_of_its_profile() {
    for (profile, own, homing) in [
        ("CHERRY", KeyHoming::Bar, Homing::Bar),
        ("SA", KeyHoming::Scoop, Homing::Scoop),
    ] {
        let text =
            format!(r#"[[{{"p": "{profile}"}}, "A", {{"n": true}}, "T", {{"n": true}}, "F"]]"#);
        let homings: Vec<_> = kit(&text).kit.keys.iter().map(|key| key.homing).collect();
        assert_eq!(homings, [None, Some(own), None], "{profile}");
        let seats = layout(&text).layout.seats;
        let homings: Vec<_> = seats.iter().map(|seat| seat.homing).collect();
        assert_eq!(homings, [None, Some(homing), None], "{profile}");
    }
}

#[test]
fn decals_and_ghosts_are_left_out() {
    let text = r#"[[{"d": true}, "Made by hand", "Q", {"g": true}, "W", "E", {"g": false}, "R"]]"#;
    let import = kit(text);
    let keys: Vec<(&str, f64)> = import
        .kit
        .keys
        .iter()
        .map(|key| (key.legend.as_str(), key.x))
        .collect();
    assert_eq!(keys, [("Q", 1.0), ("R", 4.0)]);
    assert_eq!(
        codes(&import.notes)[..3],
        ["decal", "ghost-key", "ghost-key"]
    );
    assert_eq!(import.notes[0].path, "[0][1]");
    let nothing = r#"[[{"d": true}, "Only text"]]"#;
    assert_eq!(problems(nothing), [(String::new(), "no-keys".to_owned())]);
}

#[test]
fn keys_that_lie_on_each_other_are_noted() {
    let import = kit(r#"[["Q", {"x": -0.5}, "W", "E"]]"#);
    let overlap = import
        .notes
        .iter()
        .find(|note| note.code == "overlapping-keys");
    assert_eq!(overlap.unwrap().key, Some(1));
}

// ------------------------------------------------------------------------------------ colours

#[test]
fn colours_become_styles_named_by_their_keys() {
    let styles = |text: &str| {
        let import = kit(text);
        let of_keys: Vec<String> = import.kit.keys.into_iter().map(|key| key.style).collect();
        (of_keys, import.styles, import.palette)
    };
    let (of_keys, styles_of_it, palette) = styles(
        r##"[[{"c": "#aa0000"}, "Esc", {"c": "#eee", "t": "#111"}, "Q", "W",
             {"c": "#111", "t": "#eee"}, "Tab", "Shift", {"c": "#eee", "w": 6}, "",
             {"c": "#00aa00"}, "Up", {"c": "#0000aa"}, "Down"]]"##,
    );
    assert_eq!(
        of_keys,
        [
            "accent", "alpha", "alpha", "mod", "mod", "alpha", "style-1", "style-2"
        ]
    );
    let names: Vec<&str> = styles_of_it.names().collect();
    assert_eq!(names, ["alpha", "mod", "accent", "style-1", "style-2"]);
    // A colour has the name of its first use.
    let modifier = styles_of_it.get("mod").unwrap();
    assert_eq!(
        (modifier.cap.as_str(), modifier.legend.as_str()),
        ("alpha-legend", "alpha-cap")
    );
    assert_eq!(palette.get("alpha-cap").unwrap().hex.to_string(), "#EEEEEE");

    // Letters in many colours have no style of their own.
    let (of_keys, ..) =
        styles(r##"[[{"c": "#aa0000"}, "Q", {"c": "#00aa00"}, "W", {"c": "#0000aa"}, "E"]]"##);
    assert_eq!(of_keys, ["style-1", "style-2", "style-3"]);

    let import = kit(r#"[[{"c": "tomato"}, "Q"]]"#);
    assert!(codes(&import.notes).contains(&"unknown-colour"));
    assert_eq!(
        import.palette.get("alpha-cap").unwrap().hex.to_string(),
        "#CCCCCC"
    );
}

// ----------------------------------------------------------------------------------- bad files

#[test]
fn every_problem_is_in_one_batch() {
    let text = r#"[
        {"name": "Bad"},
        [{"w": "wide", "x": null}, "A", {"w": 0.5}, "B", 7, {"a": 9, "h": -1}, "C"],
        [{"w": 40}, "D", {"x": 1e300, "c": 3, "p": ["CHERRY"]}, "E", {"h": 2, "w": 6, "p": "SPACE"}, ""],
        "Q",
        {"name": "Late"}
    ]"#;
    let expected = [
        ("[1][0].w", "invalid-value"),
        ("[1][3]", "cap-size-not-allowed"),
        ("[1][4]", "invalid-value"),
        ("[1][5].h", "invalid-value"),
        ("[1][5].a", "invalid-value"),
        ("[2][1]", "cap-size-not-allowed"),
        ("[2][2].x", "invalid-value"),
        ("[2][2].p", "invalid-value"),
        ("[2][2].c", "invalid-value"),
        ("[2][5]", "cap-size-not-allowed"),
        ("[3]", "invalid-value"),
        ("[4]", "invalid-value"),
    ];
    assert_eq!(
        problems(text),
        expected.map(|(path, code)| (path.to_owned(), code.to_owned()))
    );
}

#[test]
fn hostile_files_are_only_wrong() {
    let deep = "[".repeat(100_000);
    let nested = format!("{}{}", "[".repeat(100), "]".repeat(100));
    let cases = [
        ("", "no-keys"),
        ("[]", "no-keys"),
        ("[[]]", "no-keys"),
        ("{}", "not-kle"),
        ("null", "not-kle"),
        ("\"Q\"", "not-kle"),
        (
            r#"{"schema_version": 1, "name": "x", "seats": []}"#,
            "not-kle",
        ),
        ("[[1, 2], [3]]", "invalid-value"),
        ("[[{w:NaN},\"Q\"]]", "not-json"),
        ("[[{\"w\": 1e999}, \"Q\"]]", "not-json"),
        ("[[{\"w\": -0.0, \"x\": 1e18}, \"Q\"]]", "invalid-value"),
        ("[[\"Q\"", "not-json"),
        ("[[\"Q\\", "not-json"),
        ("'", "not-json"),
        ("<html>", "not-json"),
        (deep.as_str(), "not-json"),
        (nested.as_str(), "invalid-value"),
    ];
    for (text, code) in cases {
        let problems = problems(text);
        let text = text.get(..40).unwrap_or(text);
        assert_eq!(problems[0].1, code, "{text}");
    }
}
