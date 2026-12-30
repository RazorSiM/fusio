//! Keys whose legends are known become a layout, as those of a KLE file do.

use fusio_core::ValidationError;
use fusio_core::kit::import::{self, LayoutImport, PlacedKey};
use fusio_core::kit::kle::Kle;
use fusio_core::profile::CapShape;
use fusio_core::profile::SculptRow::{self, R1, R2, R3, R4};
use fusio_core::schema::{self, FileKind, LayoutFile, SeatEntry};
use kurbo::{Point, Rect};
use serde_json::Value;

/// A plain key, one unit high.
fn key(x: f64, y: f64, w: f64, legend: impl Into<Option<&'static str>>) -> PlacedKey {
    PlacedKey::new(Rect::new(x, y, x + w, y + 1.0), legend.into())
}

/// 1u keys side by side with these legends, `_` for one that is not known.
fn row(x: f64, y: f64, legends: &'static str) -> impl Iterator<Item = PlacedKey> {
    legends.split(' ').enumerate().map(move |(n, legend)| {
        let legend = Some(legend).filter(|legend| *legend != "_");
        key(x + n as f64, y, 1.0, legend)
    })
}

/// Three rows of three letters, with their left end at 0 and the first at 0.
fn letters() -> Vec<PlacedKey> {
    let rows = ["Q W E", "A S D", "Z X C"].into_iter().enumerate();
    rows.flat_map(|(y, legends)| row(0.0, y as f64, legends))
        .collect()
}

fn layout(keys: &[PlacedKey]) -> LayoutImport {
    import::layout(keys, "board.json", "Board", 6.0).unwrap()
}

/// The layout of these keys below three rows of letters, without the letters.
fn below_letters(keys: impl IntoIterator<Item = PlacedKey>) -> Vec<SeatEntry> {
    let mut all = letters();
    all.extend(keys);
    layout(&all).layout.seats.split_off(9)
}

fn accepted(seats: &[SeatEntry]) -> Vec<Vec<&str>> {
    let accepted = seats.iter().map(|seat| &seat.accepted_legends);
    accepted
        .map(|legends| legends.iter().map(String::as_str).collect())
        .collect()
}

fn codes(import: &LayoutImport) -> Vec<&str> {
    import.notes.iter().map(|note| note.code).collect()
}

/// A legend as somebody says it who does not see where the key is.
fn without_place(legend: &str) -> Option<&str> {
    match legend {
        "Space" | "Blank" => None,
        "ISO \\" => Some("\\"),
        _ => {
            let on_numpad = legend.strip_prefix("Num ").filter(|rest| {
                matches!(rest.as_bytes(), [b'0'..=b'9' | b'.' | b'/' | b'-']) || *rest == "Enter"
            });
            Some(on_numpad.unwrap_or(legend))
        }
    }
}

#[test]
fn the_same_keys_are_the_same_layout_as_from_a_kle_file() {
    for text in [
        include_str!("golden/kle_ansi_104.json"),
        include_str!("golden/kle_iso_105.json"),
        include_str!("golden/kle_ortho_40.json"),
        include_str!("golden/kle_60_7u.txt"),
        include_str!("golden/kle_split_rotated.json"),
    ] {
        let kle = Kle::read(text, "board.json").unwrap();
        let mut expected = kle.layout("Board", 6.0).unwrap().layout;
        let keys = expected.seats.iter().map(|seat| PlacedKey {
            rotation_deg: seat.rotation_deg,
            pivot: Point::new(seat.rx, seat.ry),
            shape: match seat.shape {
                Some(CapShape::Iso) => CapShape::Iso,
                _ => CapShape::Plain,
            },
            ..PlacedKey::new(
                Rect::new(seat.x, seat.y, seat.x + seat.w, seat.y + seat.h),
                without_place(&seat.accepted_legends[0]),
            )
        });
        let mut found = layout(&keys.collect::<Vec<_>>()).layout;
        for seat in found.seats.iter_mut().chain(&mut expected.seats) {
            // What is right of the spacebar accepts more, and only KLE says which keys are homing
            // keys.
            seat.accepted_legends.truncate(1);
            seat.homing = None;
        }
        assert_eq!(found, expected);
    }
}

#[test]
fn a_layout_can_be_written_and_read_again() {
    let mut keys = letters();
    keys.push(PlacedKey {
        rotation_deg: 12.0,
        pivot: Point::new(3.0, 3.0),
        ..key(3.0, 3.0, 2.25, "Space")
    });
    let import = import::layout(&keys, "board.json", "Board", 4.5).unwrap();
    let layout = import.layout;
    assert_eq!(
        (layout.name.as_str(), layout.typing_angle_deg),
        ("Board", 4.5)
    );
    let turned = SeatEntry {
        w: 2.25,
        rotation_deg: 12.0,
        rx: 3.0,
        ry: 3.0,
        ..SeatEntry::new(3.0, 3.0, R4, "Space")
    };
    assert_eq!(layout.seats[9], turned);
    let written = schema::write(&layout).unwrap();
    let mut problems = ValidationError::new();
    let back: Option<LayoutFile> = schema::read(&written, "layout.json", &mut problems);
    assert_eq!((back, problems.len()), (Some(layout), 0));
    let value: Value = serde_json::from_str(&written).unwrap();
    assert!(jsonschema::is_valid(&FileKind::Layout.schema(), &value));
}

#[test]
fn legends_that_are_not_known_go_by_place() {
    let mut keys: Vec<PlacedKey> = row(0.0, -1.0, "Esc _ 2").collect();
    keys.extend(letters());
    keys.push(key(0.0, 3.0, 1.25, None));
    keys.push(key(1.25, 3.0, 2.0, None));
    keys.push(key(3.25, 3.0, 1.0, "Left"));
    let import = layout(&keys);
    let legends = |index: usize| import.layout.seats[index].accepted_legends.as_slice();
    assert_eq!(
        [legends(0), legends(1), legends(12), legends(13)],
        [["Esc"], ["Blank"], ["Blank"], ["Space"]]
    );
    let notes: Vec<_> = import
        .notes
        .iter()
        .map(|note| (note.key, note.path.as_str(), note.code))
        .collect();
    assert_eq!(
        notes,
        [
            (Some(13), "seats[13]", "guessed-space"),
            (None, "", "rows-inferred"),
            (None, "", "legend-by-place"),
        ]
    );
    assert_eq!(
        import.notes[2].message,
        "no legend is known for 3 of 15 keys: they go by their places, as Blank (2) and Space (1)"
    );
    // With all of them known there is nothing to say.
    assert_eq!(codes(&layout(&letters())), ["rows-inferred"]);
}

/// The first legends of keys below three rows of letters.
fn first(keys: impl IntoIterator<Item = PlacedKey>) -> Vec<String> {
    let seats = below_letters(keys).into_iter();
    seats.map(|seat| seat.accepted_legends[0].clone()).collect()
}

#[test]
fn an_enter_and_a_backspace_are_known_by_their_forms() {
    let iso = |legend: Option<&str>| PlacedKey {
        shape: CapShape::Iso,
        ..PlacedKey::new(Rect::new(14.0, 0.0, 15.5, 2.0), legend)
    };
    let digits = |y: f64| row(4.0, y, "9 0 - =");
    let found = first(digits(-1.0).chain([key(8.0, -1.0, 2.0, None), iso(None)]));
    assert_eq!(found[4..], ["Backspace", "Enter"]);
    // Turned with the keys beside it, as on an Alice.
    let turned = digits(-1.0).chain([key(8.0, -1.0, 2.0, None)]);
    let turned = turned.map(|key| PlacedKey {
        rotation_deg: -12.0,
        pivot: Point::new(4.0, 0.0),
        ..key
    });
    assert_eq!(first(turned)[4], "Backspace");

    // What is known stays, also a key that is known to print nothing.
    let known = [key(8.0, -1.0, 2.0, "Delete"), iso(Some("Blank"))];
    assert_eq!(first(digits(-1.0).chain(known))[4..], ["Delete", "Blank"]);
    // Other sizes and other places can be anything.
    for other in [
        key(8.0, -1.0, 1.0, None),
        key(8.0, -1.0, 1.5, None),
        key(8.25, -1.0, 2.0, None),
        key(8.0, -2.0, 2.0, None),
        key(2.0, -1.0, 2.0, None),
    ] {
        let place = other.rect;
        assert_eq!(first(digits(-1.0).chain([other]))[4], "Blank", "{place}");
    }
}

#[test]
fn an_ansi_enter_is_known_right_after_the_quote() {
    let after = |legends: &'static str, key: PlacedKey| {
        let found = first(row(4.0, 1.0, legends).chain([key]));
        found.last().unwrap().clone()
    };
    assert_eq!(after("L ; '", key(7.0, 1.0, 2.25, None)), "Enter");
    // What is known stays.
    let known = key(7.0, 1.0, 2.25, "Backspace");
    assert_eq!(after("L ; '", known), "Backspace");
    // Another size, a gap, the row above, and another key before it.
    for (legends, key) in [
        ("L ; '", key(7.0, 1.0, 1.0, None)),
        ("L ; '", key(7.0, 1.0, 2.0, None)),
        ("L ; '", key(7.25, 1.0, 2.25, None)),
        ("L ; '", key(7.0, 0.0, 2.25, None)),
        ("K L ;", key(7.0, 1.0, 2.25, None)),
    ] {
        let place = key.rect;
        assert_eq!(after(legends, key), "Blank", "{legends} {place}");
    }
}

#[test]
fn tall_keys_beside_the_digits_of_a_numpad_are_known() {
    let tall = |x: f64, y: f64| PlacedKey::new(Rect::new(x, y, x + 1.0, y + 2.0), None);
    let digits = || {
        let rows = ["7 8 9", "4 5 6", "1 2 3"].into_iter().enumerate();
        rows.flat_map(|(y, legends)| row(5.0, y as f64, legends))
    };
    let found = first(digits().chain([tall(8.0, 0.0), tall(8.0, 2.0)]));
    assert_eq!(found[9..], ["Num +", "Num Enter"]);
    // One that is a row lower, one column further, and one without digits beside it.
    let found = first(digits().chain([tall(8.0, 1.0), tall(9.0, 0.0), tall(12.0, 2.0)]));
    assert_eq!(found[9..], ["Blank"; 3]);
}

#[test]
fn digits_on_a_numpad_are_the_numpads() {
    let mut keys = letters();
    for (y, legends) in ["7 8 9", "4 5 6", "1 2 3"].into_iter().enumerate() {
        keys.extend(row(4.0, y as f64, legends));
    }
    keys.extend(row(0.0, -1.0, "1 2 3"));
    let seats = layout(&keys).layout.seats;
    let first = |index: usize| (seats[index].accepted_legends[0].as_str(), seats[index].row);
    assert_eq!([first(9), first(13)], [("Num 7", R2), ("Num 5", R3)]);
    assert_eq!(first(18), ("1", R1));
}

#[test]
fn an_iso_enter_has_its_shape_and_its_row() {
    let mut keys = letters();
    keys.push(PlacedKey {
        shape: CapShape::Iso,
        ..PlacedKey::new(Rect::new(4.0, 0.0, 5.5, 2.0), Some("Enter"))
    });
    // It is narrower at the front, so this key does not lie on it.
    keys.push(key(3.25, 1.0, 1.0, "ISO #"));
    keys.push(key(-1.0, 2.0, 1.0, "\\"));
    let import = layout(&keys);
    let [enter, _, extra] = &import.layout.seats[9..] else {
        panic!("{:?}", import.layout)
    };
    assert_eq!((enter.shape, enter.row), (Some(CapShape::Iso), R3));
    // Only ISO's extra key is right before a letter.
    assert_eq!(extra.accepted_legends, ["ISO \\", "\\"]);
    assert_eq!(codes(&import), ["rows-inferred"]);
}

#[test]
fn modifiers_right_of_the_spacebar_accept_each_other() {
    let keys = [
        key(0.0, 3.0, 1.0, "Ctrl"),
        key(1.0, 3.0, 1.0, "Win"),
        key(2.0, 3.0, 1.0, "AltGr"),
        key(3.0, 3.0, 6.25, "Space"),
        key(9.25, 3.0, 1.0, "AltGr"),
        key(10.25, 3.0, 1.0, "Win"),
        key(11.25, 3.0, 1.0, "Menu"),
        key(12.25, 3.0, 1.0, "Shift"),
        // Arrows are often a little lower.
        key(13.25, 3.25, 1.0, "Left"),
        key(14.25, 3.25, 1.0, "Ctrl"),
        // Beside the Shift in the row above.
        key(12.25, 2.0, 1.0, "Fn"),
    ];
    let expected: [&[&str]; 11] = [
        &["Ctrl"],
        &["Win", "Super"],
        &["AltGr", "Alt"],
        &["Space"],
        &["AltGr", "Alt", "Win", "Fn", "Menu", "Ctrl"],
        &["Win", "Super", "Alt", "Fn", "Menu", "Ctrl"],
        &["Menu", "Alt", "Win", "Fn", "Ctrl"],
        &["Shift"],
        &["Left"],
        &["Ctrl", "Alt", "Win", "Fn", "Menu"],
        &["Fn"],
    ];
    assert_eq!(accepted(&below_letters(keys)), expected);
    // Many ISO boards call the right one Alt, and ISO kits have AltGr for it.
    let right_alt = import::accepted_right_of_space("Alt");
    assert_eq!(right_alt, ["Alt", "AltGr", "Win", "Fn", "Menu", "Ctrl"]);
}

/// A kit without caps for these two layers most often has an Fn.
#[test]
fn lower_and_raise_accept_what_an_fn_does() {
    let keys = [
        key(1.0, 3.0, 1.0, "Fn"),
        key(2.0, 3.0, 1.0, "Lower"),
        key(3.0, 3.0, 6.25, "Space"),
        key(9.25, 3.0, 1.0, "Raise"),
        key(10.25, 3.0, 1.0, "Fn"),
    ];
    let expected: [&[&str]; 5] = [
        &["Fn"],
        &["Lower", "Fn"],
        &["Space"],
        &["Raise", "Fn", "Alt", "Win", "Menu", "Ctrl"],
        &["Fn", "Alt", "Win", "Menu", "Ctrl"],
    ];
    assert_eq!(accepted(&below_letters(keys)), expected);
}

#[test]
fn a_spacebar_that_is_turned_has_a_right_side_too() {
    let turned = |x: f64, y: f64, w: f64, legend| PlacedKey {
        rotation_deg: -12.0,
        pivot: Point::new(6.0, 5.0),
        ..key(x, y, w, legend)
    };
    let keys = [
        turned(6.0, 4.0, 2.75, "Space"),
        // In its row, and the one above.
        turned(8.75, 4.0, 1.25, "Fn"),
        turned(8.75, 3.0, 1.0, "Fn"),
        // Its row ends about here on the desk. This key is straight.
        key(10.75, 3.0, 1.25, "Ctrl"),
        key(4.0, 4.0, 1.25, "Alt"),
    ];
    let seats = below_letters(keys);
    let counts: Vec<usize> = accepted(&seats).iter().map(Vec::len).collect();
    assert_eq!(counts, [1, 5, 1, 5, 1]);
}

#[test]
fn a_kle_file_says_what_is_printed_right_of_the_spacebar() {
    let text = r#"[["Q"], ["A"], ["Z"], ["Ctrl", {"w": 6.25}, "Space", "Alt", "Win", "Fn"]]"#;
    let kle = Kle::read(text, "board.json").unwrap();
    let layout = kle.layout("Board", 6.0).unwrap().layout;
    let expected: [&[&str]; 3] = [&["Alt"], &["Win", "Super"], &["Fn"]];
    assert_eq!(accepted(&layout.seats[5..]), expected);
}

#[test]
fn notes_and_problems_name_the_seat() {
    let mut keys = letters();
    keys.push(key(2.5, 2.0, 1.0, "Up"));
    let import = layout(&keys);
    let note = import.notes.last().unwrap();
    assert_eq!((note.key, note.path.as_str()), (Some(9), "seats[9]"));
    assert_eq!(note.code, "overlapping-keys");
    assert_eq!(note.message, "'Up' lies on 'C' (seats[8])");

    keys[1].rect.x1 = 1.5;
    keys[4].rect.y1 = 9.0;
    let error = import::layout(&keys, "board.json", "Board", 6.0).unwrap_err();
    let problems: Vec<_> = error
        .into_iter()
        .map(|problem| (problem.file, problem.path, problem.code.into_owned()))
        .collect();
    let problem = |path: &str| {
        let texts = ["board.json", path, "cap-size-not-allowed"];
        let [file, path, code] = texts.map(str::to_owned);
        (file, path, code)
    };
    assert_eq!(problems, [problem("seats[1]"), problem("seats[4]")]);
}

#[test]
fn staggered_columns_and_boards_without_letters_have_rows() {
    let blank = (0..6).flat_map(|y| row(0.0, f64::from(y), "_ _ _"));
    let seats = layout(&blank.collect::<Vec<_>>()).layout.seats;
    let rows: Vec<SculptRow> = seats.iter().step_by(3).map(|seat| seat.row).collect();
    assert_eq!(rows, [R1, R1, R2, R3, R4, R4]);

    let columns = [("Q A Z", 0.75), ("W S X", 0.25), ("E D C", 0.0)];
    let columns = columns.into_iter().enumerate();
    let keys = columns.flat_map(|(x, (legends, top))| {
        let legends = legends.split(' ').enumerate();
        legends.map(move |(y, legend)| key(x as f64, top + y as f64, 1.0, legend))
    });
    let seats = layout(&keys.collect::<Vec<_>>()).layout.seats;
    let rows: Vec<SculptRow> = seats.iter().map(|seat| seat.row).collect();
    assert_eq!(rows, [R2, R3, R4].repeat(3));
}
