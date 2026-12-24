//! The example boards: the keys they have, and the starter kits that cover them.

use std::fs;

use fusio_core::kit::import::{self, PlacedKey};
use fusio_core::kit::keyset::Keyset;
use fusio_core::kit::templates::{KitPreset, ProjectTemplate};
use fusio_core::layout::ExampleBoard;
use fusio_core::layout::boards::LayoutBuilder;
use fusio_core::layout::coverage::{Coverage, Totals};
use fusio_core::layout::model::Layout;
use fusio_core::layout::place::place;
use fusio_core::profile::{ProfileId, SculptRow};
use fusio_core::schema::{self, LayoutFile, SeatEntry};
use kurbo::{Point, Rect};
use serde_json::{Value, json};

/// Each board with its number of keys, its size in units, and starter kits that cover it.
const BOARDS: [(ExampleBoard, usize, [f64; 2], &[KitPreset]); 8] = [
    (ExampleBoard::Hhkb7u, 60, [15.0, 5.0], &[KitPreset::Hhkb]),
    (
        ExampleBoard::SixtyAnsi,
        61,
        [15.0, 5.0],
        &[KitPreset::TklBase],
    ),
    (
        ExampleBoard::SixtyFiveAnsi,
        67,
        [16.0, 5.0],
        &[KitPreset::SixtyFive],
    ),
    (
        ExampleBoard::SeventyFiveAnsi,
        83,
        [16.5, 6.5],
        // The second has the short Shift and the column at the right, the third the 1u modifiers.
        &[KitPreset::TklBase, KitPreset::SixtyFive, KitPreset::Forty],
    ),
    (
        ExampleBoard::TklAnsi,
        87,
        [18.25, 6.25],
        &[KitPreset::TklBase],
    ),
    (
        ExampleBoard::FullAnsi,
        104,
        [22.5, 6.25],
        &[KitPreset::TklBase, KitPreset::Numpad],
    ),
    (
        ExampleBoard::Ortho4x12,
        47,
        [12.0, 4.0],
        &[KitPreset::Forty],
    ),
    (
        ExampleBoard::FortyStaggered,
        43,
        [12.75, 4.0],
        &[KitPreset::FortyStaggered],
    ),
];

fn resolved(file: &LayoutFile) -> Layout {
    Layout::new(file, "board.json", ProfileId::Cherry).unwrap_or_else(|error| panic!("{error}"))
}

#[test]
fn every_board_has_its_keys_and_a_case() {
    let boards = BOARDS.map(|(board, ..)| board);
    assert_eq!(boards, ExampleBoard::ALL);
    for (board, keys, size, _) in BOARDS {
        let layout = resolved(&board.layout());
        assert_eq!(layout.seats.len(), keys, "{board}");
        let bounds = layout.bounds();
        assert_eq!(bounds.origin(), Point::ZERO, "{board}");
        assert_eq!([bounds.x1, bounds.y1], size, "{board}");
        assert!(layout.case.is_some() && layout.body().is_some(), "{board}");
        // Pictures of it are called as it is.
        let name = layout.name.to_lowercase().replace(' ', "-");
        assert_eq!(name, board.to_string());
    }
}

/// A seat as an import finds it: a key at its place that does what it does.
fn as_key(seat: &SeatEntry) -> PlacedKey {
    let rect = Rect::new(seat.x, seat.y, seat.x + seat.w, seat.y + seat.h);
    PlacedKey {
        rotation_deg: seat.rotation_deg,
        pivot: Point::new(seat.rx, seat.ry),
        ..PlacedKey::new(rect, Some(&seat.accepted_legends[0]))
    }
}

/// An import that has the same keys makes the same seats, with the same rows and legends.
fn is_as_imported(board: &LayoutFile) {
    let keys: Vec<PlacedKey> = board.seats.iter().map(as_key).collect();
    let import = import::layout(&keys, "board.json", &board.name, board.typing_angle_deg);
    assert_eq!(import.unwrap().layout, *board);
}

#[test]
fn boards_have_the_rows_and_legends_that_an_import_gives_them() {
    // The first is laid out as its kit is, and its seats take what that has.
    for board in &ExampleBoard::ALL[1..] {
        is_as_imported(&board.layout());
    }
}

/// A 60% board with a tsangan bottom row, which no example has.
fn tsangan() -> LayoutFile {
    let mut board = LayoutBuilder::new("Tsangan");
    let bottom = 4.0;
    board
        .row(0.0, bottom, SculptRow::R4)
        .wide(1.5, "Ctrl")
        .keys(["Win"])
        .wide(1.5, "Alt")
        .wide(7.0, "Space")
        .wide(1.5, "Alt")
        .keys(["Win"])
        .wide(1.5, "Ctrl");
    let mut file = board.build();
    let sixty = ExampleBoard::SixtyAnsi.layout().seats;
    let above = sixty.into_iter().filter(|seat| seat.y < bottom);
    file.seats.extend(above);
    file
}

#[test]
fn a_builder_lays_out_rows_that_are_turned() {
    let mut board = LayoutBuilder::new("Turned");
    let rows = [
        (SculptRow::R2, "QWE"),
        (SculptRow::R3, "ASD"),
        (SculptRow::R4, "ZXC"),
    ];
    board.turned(-12.0, [3.0, 4.0]);
    for ((row, letters), y) in rows.into_iter().zip([0.0, 1.0, 2.0]) {
        board.row(0.25 * y, y, row).keys(letters.chars());
    }
    board
        .row(0.0, 3.0, SculptRow::R4)
        .wide(2.0, "Space")
        .gap(0.25)
        .keys(["Win"]);
    let board = board.build();
    is_as_imported(&board);
    let last = board.seats.last().unwrap();
    assert_eq!((last.x, last.rotation_deg), (2.25, -12.0));
    assert_eq!((last.rx, last.ry), (3.0, 4.0));
    let legends = ["Win", "Super", "Alt", "Fn", "Menu", "Ctrl"];
    assert_eq!(last.accepted_legends, legends);
    // It turns about the pivot: the first key goes down and left.
    let layout = resolved(&board);
    let first = layout.seats[0].rect.center();
    let (sin, cos) = 12_f64.to_radians().sin_cos();
    let expected = Point::new(3.0 - 2.5 * cos - 3.5 * sin, 4.0 + 2.5 * sin - 3.5 * cos);
    assert!((first - expected).hypot() < 1e-9, "{first} {expected}");
}

/// What a new project with these kits has for a board.
fn coverage(presets: &[KitPreset], board: &LayoutFile) -> Totals {
    let folder = tempfile::tempdir().unwrap();
    let files = ProjectTemplate::Minimal.files("Test").unwrap();
    let keyset = files.iter().find(|(file, _)| file == "keyset.json");
    let mut keyset: Value = serde_json::from_str(&keyset.unwrap().1).unwrap();
    let kits = presets.iter().zip(0..);
    let kits = kits.map(|(preset, n)| json!({"kit": preset.to_string(), "at": [0, 8 * n]}));
    keyset["kits"] = kits.collect();
    fs::write(folder.path().join("keyset.json"), keyset.to_string()).unwrap();
    fs::create_dir(folder.path().join("kits")).unwrap();
    for preset in presets {
        let file = folder.path().join(format!("kits/{preset}.json"));
        fs::write(file, schema::write(&preset.kit()).unwrap()).unwrap();
    }
    let keyset = Keyset::load(folder.path()).unwrap_or_else(|problems| panic!("{problems}"));
    Coverage::new(&place(&keyset, &resolved(board), None)).totals
}

#[test]
fn starter_kits_cover_every_board_with_caps_of_the_right_rows() {
    let tsangan = (
        tsangan(),
        &[KitPreset::TklBase, KitPreset::Tsangan] as &[KitPreset],
    );
    let boards = BOARDS.map(|(board, _, _, kits)| (board.layout(), kits));
    for (board, kits) in boards.into_iter().chain([tsangan]) {
        let seats = board.seats.len();
        let all = Totals {
            seats,
            covered: seats,
            ..Totals::default()
        };
        assert_eq!(coverage(kits, &board), all, "{} with {kits:?}", board.name);
        // It takes all of them.
        for left_out in 0..kits.len() {
            let mut fewer = kits.to_vec();
            fewer.remove(left_out);
            if !fewer.is_empty() {
                let totals = coverage(&fewer, &board);
                assert!(totals.covered < seats, "{} with {fewer:?}", board.name);
            }
        }
    }
}
