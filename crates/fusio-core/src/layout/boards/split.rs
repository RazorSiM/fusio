//! Split keyboard examples: columnar splits, splayed splits, split ortho and row-staggered splits.

use kurbo::{Affine, Point};

use super::{ARROWS, DIGITS, LayoutBuilder};
use crate::profile::CapShape;
use crate::profile::SculptRow::{R1, R2, R3, R4};
use crate::schema::{CaseEntry, CaseOptions, LayoutFile};

/// Rounding precision for normalized coordinates (2 micrometres).
const PARTS: f64 = 1e4;

/// How much lower each column is than that of the middle finger, from the outside in.
const LOWER: [f64; 6] = [0.375, 0.375, 0.125, 0.0, 0.125, 0.25];

/// The thumb keys of a 3-thumb columnar half from the outside in: where each is before it is
/// turned, how high it is, and by how many degrees it is turned about its front left corner.
const THUMBS_3X6: [([f64; 2], f64, f64); 3] = [
    ([3.5, 3.17], 1.0, 0.0),
    ([4.5, 3.17], 1.0, 12.0),
    ([5.5, 2.9], 1.5, 24.0),
];

fn split_case(board: &mut LayoutFile) {
    board.case = Some(CaseEntry::Made(CaseOptions {
        split: true,
        ..CaseOptions::default()
    }));
}

fn settle(board: &mut LayoutFile) {
    let mut least = [f64::INFINITY; 2];
    for seat in &board.seats {
        let turn =
            Affine::rotate_about(seat.rotation_deg.to_radians(), Point::new(seat.rx, seat.ry));
        for (across, down) in [(0.0, 0.0), (seat.w, 0.0), (seat.w, seat.h), (0.0, seat.h)] {
            let corner = turn * Point::new(seat.x + across, seat.y + down);
            least = [least[0].min(corner.x), least[1].min(corner.y)];
        }
    }
    let round = |place: f64, least: f64| ((place - least) * PARTS).round() / PARTS + 0.0;
    for seat in &mut board.seats {
        (seat.x, seat.y) = (round(seat.x, least[0]), round(seat.y, least[1]));
        if seat.rotation_deg != 0.0 {
            (seat.rx, seat.ry) = (round(seat.rx, least[0]), round(seat.ry, least[1]));
        }
    }
}

/// Three rows of six keys and three thumb keys on each side, with a case round each half.
pub(in crate::layout) fn three_by_six() -> LayoutFile {
    const WIDTH: f64 = 15.6;
    const LEFT: [[&str; 6]; 3] = [
        ["Tab", "Q", "W", "E", "R", "T"],
        ["Esc", "A", "S", "D", "F", "G"],
        ["Shift", "Z", "X", "C", "V", "B"],
    ];
    const RIGHT: [[&str; 6]; 3] = [
        ["Backspace", "P", "O", "I", "U", "Y"],
        ["'", ";", "L", "K", "J", "H"],
        ["Shift", "/", ".", ",", "M", "N"],
    ];
    let mut board = LayoutBuilder::new("Split 3x6");
    col_half_3x6(&mut board, WIDTH, &LEFT, ["Win", "Lower", "Space"], false);
    col_half_3x6(&mut board, WIDTH, &RIGHT, ["Alt", "Raise", "Enter"], true);
    let mut board = board.build();
    split_case(&mut board);
    board
}

fn col_half_3x6(
    board: &mut LayoutBuilder,
    width: f64,
    rows: &[[&str; 6]; 3],
    thumbs: [&str; 3],
    mirrored: bool,
) {
    let left_edge = |x: f64| if mirrored { width - x - 1.0 } else { x };
    for ((legends, row), y) in rows.iter().zip([R2, R3, R4]).zip([0.0, 1.0, 2.0]) {
        for ((legend, lower), x) in legends.iter().zip(LOWER).zip(0_u8..) {
            board
                .row(left_edge(x.into()), y + lower, row)
                .keys([*legend]);
        }
    }
    for (legend, ([x, y], height, degrees)) in thumbs.iter().zip(THUMBS_3X6) {
        let (pivot, turn) = if mirrored {
            (width - x, -degrees)
        } else {
            (x, degrees)
        };
        board.turned(turn, [pivot, y + height]);
        let mut key = board.row(left_edge(x), y, R4);
        if mirrored {
            key.right_of_space();
        }
        key.add(*legend, |seat| {
            seat.h = height;
            // A spacebar's shape is for keys that are wider than high.
            seat.shape = (*legend == "Space").then_some(CapShape::Plain);
        });
    }
    board.turned(0.0, [0.0; 2]);
}

/// Three rows of five keys and three 1u thumb keys on each side.
pub(in crate::layout) fn three_by_five() -> LayoutFile {
    const WIDTH: f64 = 13.6;
    const LEFT: [[&str; 5]; 3] = [
        ["Q", "W", "E", "R", "T"],
        ["A", "S", "D", "F", "G"],
        ["Z", "X", "C", "V", "B"],
    ];
    const RIGHT: [[&str; 5]; 3] = [
        ["P", "O", "I", "U", "Y"],
        [";", "L", "K", "J", "H"],
        ["/", ".", ",", "M", "N"],
    ];
    const THUMBS: [([f64; 2], f64); 3] =
        [([2.5, 3.17], 0.0), ([3.5, 3.17], 12.0), ([4.5, 3.4], 24.0)];
    let mut board = LayoutBuilder::new("Split 3x5");
    for (rows, thumbs, mirrored) in [
        (&LEFT, ["Ctrl", "Lower", "Space"], false),
        (&RIGHT, ["Alt", "Raise", "Enter"], true),
    ] {
        let left_edge = |x: f64| if mirrored { WIDTH - x - 1.0 } else { x };
        for ((legends, row), y) in rows.iter().zip([R2, R3, R4]).zip([0.0, 1.0, 2.0]) {
            for ((legend, lower), x) in legends.iter().zip(&LOWER[1..]).zip(0_u8..) {
                board
                    .row(left_edge(x.into()), y + lower, row)
                    .keys([*legend]);
            }
        }
        for (legend, ([x, y], degrees)) in thumbs.iter().zip(THUMBS) {
            let (pivot, turn) = if mirrored {
                (WIDTH - x, -degrees)
            } else {
                (x, degrees)
            };
            board.turned(turn, [pivot, y + 1.0]);
            let mut key = board.row(left_edge(x), y, R4);
            if mirrored {
                key.right_of_space();
            }
            key.add(*legend, |_| {});
        }
        board.turned(0.0, [0.0; 2]);
    }
    let mut board = board.build();
    split_case(&mut board);
    settle(&mut board);
    board
}

/// Four rows of six keys and five thumb keys per side (1x1.5u plain inner thumbs).
pub(in crate::layout) fn four_by_six() -> LayoutFile {
    const WIDTH: f64 = 17.6;
    const LEFT: [[&str; 6]; 4] = [
        ["`", "1", "2", "3", "4", "5"],
        ["Tab", "Q", "W", "E", "R", "T"],
        ["Esc", "A", "S", "D", "F", "G"],
        ["Shift", "Z", "X", "C", "V", "B"],
    ];
    const RIGHT: [[&str; 6]; 4] = [
        ["-", "0", "9", "8", "7", "6"],
        ["Backspace", "P", "O", "I", "U", "Y"],
        ["'", ";", "L", "K", "J", "H"],
        ["Shift", "/", ".", ",", "M", "N"],
    ];
    const THUMBS: [([f64; 2], f64, f64); 5] = [
        ([2.0, 4.3], 1.0, 0.0),
        ([3.0, 4.3], 1.0, 0.0),
        ([4.0, 4.3], 1.0, 0.0),
        ([5.0, 4.3], 1.0, 12.0),
        ([6.0, 4.03], 1.5, 24.0),
    ];
    let mut board = LayoutBuilder::new("Split 4x6");
    for (rows, thumbs, mirrored) in [
        (&LEFT, ["Ctrl", "Win", "Alt", "Lower", "Space"], false),
        (&RIGHT, ["Ctrl", "Fn", "Alt", "Raise", "Enter"], true),
    ] {
        let left_edge = |x: f64| if mirrored { WIDTH - x - 1.0 } else { x };
        for ((legends, row), y) in rows.iter().zip([R1, R2, R3, R4]).zip([0.0, 1.0, 2.0, 3.0]) {
            for ((legend, lower), x) in legends.iter().zip(LOWER).zip(0_u8..) {
                board
                    .row(left_edge(x.into()), y + lower, row)
                    .keys([*legend]);
            }
        }
        for (legend, ([x, y], height, degrees)) in thumbs.iter().zip(THUMBS) {
            let (pivot, turn) = if mirrored {
                (WIDTH - x, -degrees)
            } else {
                (x, degrees)
            };
            board.turned(turn, [pivot, y + height]);
            let mut key = board.row(left_edge(x), y, R4);
            if mirrored {
                key.right_of_space();
            }
            key.add(*legend, |seat| {
                seat.h = height;
                seat.shape = (*legend == "Space").then_some(CapShape::Plain);
            });
        }
        board.turned(0.0, [0.0; 2]);
    }
    let mut board = board.build();
    split_case(&mut board);
    settle(&mut board);
    board
}

/// Columnar 4x6 split with splayed outer pinky columns and 3 arc thumbs per side (50 keys).
pub(in crate::layout) fn four_by_six_splay() -> LayoutFile {
    const WIDTH: f64 = 16.4;
    let mut board = LayoutBuilder::new("Split 4x6 Splay");
    let left_main: [(super::SculptRow, [&str; 5]); 4] = [
        (R1, ["1", "2", "3", "4", "5"]),
        (R2, ["Q", "W", "E", "R", "T"]),
        (R3, ["A", "S", "D", "F", "G"]),
        (R4, ["Z", "X", "C", "V", "B"]),
    ];
    let right_main: [(super::SculptRow, [&str; 5]); 4] = [
        (R1, ["0", "9", "8", "7", "6"]),
        (R2, ["P", "O", "I", "U", "Y"]),
        (R3, [";", "L", "K", "J", "H"]),
        (R4, ["/", ".", ",", "M", "N"]),
    ];
    let left_pinky = [(R2, "Tab"), (R3, "Esc")];
    let right_pinky = [(R2, "Backspace"), (R3, "'")];
    let thumbs: [([f64; 2], f64, f64); 3] = [
        ([3.75, 4.17], 1.0, 0.0),
        ([4.75, 4.17], 1.0, 12.0),
        ([5.75, 3.9], 1.5, 24.0),
    ];
    for (main, pinky, thumb_legends, mirrored) in [
        (&left_main, &left_pinky, ["Ctrl", "Lower", "Space"], false),
        (&right_main, &right_pinky, ["Alt", "Raise", "Enter"], true),
    ] {
        let left_edge = |x: f64| if mirrored { WIDTH - x - 1.0 } else { x };
        // Splayed outer pinky column with a clean narrow wedge (0.10u bottom to 0.19u top).
        let pinky_x = 0.15;
        let pivot_x = if mirrored { WIDTH - 1.15 } else { 1.15 };
        let splay = if mirrored { 5.0 } else { -5.0 };
        board.turned(splay, [pivot_x, 3.375]);
        for (i, &(row, legend)) in pinky.iter().enumerate() {
            board
                .row(left_edge(pinky_x), 1.0 + i as f64 + LOWER[0], row)
                .keys([legend]);
        }
        board.turned(0.0, [0.0; 2]);

        for (y, &(row, legends)) in main.iter().enumerate() {
            for (col, &legend) in legends.iter().enumerate() {
                let x = 1.25 + col as f64;
                board
                    .row(left_edge(x), y as f64 + LOWER[col + 1], row)
                    .keys([legend]);
            }
        }
        for (legend, ([x, y], height, degrees)) in thumb_legends.iter().zip(thumbs) {
            let (pivot, turn) = if mirrored {
                (WIDTH - x, -degrees)
            } else {
                (x, degrees)
            };
            board.turned(turn, [pivot, y + height]);
            let mut key = board.row(left_edge(x), y, R4);
            if mirrored {
                key.right_of_space();
            }
            key.add(*legend, |seat| {
                seat.h = height;
                seat.shape = (*legend == "Space").then_some(CapShape::Plain);
            });
        }
        board.turned(0.0, [0.0; 2]);
    }
    let mut board = board.build();
    split_case(&mut board);
    settle(&mut board);
    board
}

/// 76-key split ergonomic layout with 1.5u outer columns and 1x2u vertical thumb keys.
pub(in crate::layout) fn thumb_76() -> LayoutFile {
    const HALF_W: f64 = 9.5;
    const GAP: f64 = 2.6;
    const OX: f64 = HALF_W + GAP;

    let mut board = LayoutBuilder::new("Split Thumb 76");

    // Left half (38 keys).
    board
        .row(0.0, 0.0, R1)
        .wide(1.5, "Esc")
        .keys("12345`".chars());
    board
        .row(0.0, 1.0, R2)
        .wide(1.5, "Tab")
        .keys("QWERT[".chars());
    board
        .row(0.0, 2.0, R3)
        .wide(1.5, "Caps Lock")
        .keys("ASDFG".chars());
    board
        .row(0.0, 3.0, R4)
        .wide(1.5, "Shift")
        .keys("ZXCVB".chars())
        .keys(["Delete"]);
    board
        .row(0.5, 4.0, R4)
        .keys(["Ctrl", "Win", "Alt", "Lower", "Left"]);
    board
        .row(5.5, 4.0, R4)
        .add("Backspace", |seat| seat.h = 2.0)
        .add("Space", |seat| {
            seat.h = 2.0;
            seat.shape = Some(CapShape::Plain);
        });
    board.row(7.5, 4.0, R4).keys(["Alt", "Win"]);
    board.row(7.5, 5.0, R4).keys(["Delete"]);
    board.row(8.5, 5.0, R4).right_of_space().keys(["Fn"]);

    // Right half (38 keys).
    board
        .row(OX + 2.0, 0.0, R1)
        .keys("=67890".chars())
        .wide(1.5, "Backspace");
    board
        .row(OX + 2.0, 1.0, R2)
        .keys("]YUIOP".chars())
        .wide(1.5, "\\");
    board
        .row(OX + 3.0, 2.0, R3)
        .keys("HJKL;".chars())
        .wide(1.5, "Enter");
    board
        .row(OX + 2.0, 3.0, R4)
        .keys(["End"])
        .keys("NM,./".chars())
        .wide(1.5, "Shift");
    board
        .row(OX + 4.0, 4.0, R4)
        .keys(["Down", "Right", "Raise", "Menu", "Ctrl"]);
    board.row(OX, 4.0, R4).keys(["Backspace", "Enter"]);
    board
        .row(OX + 2.0, 4.0, R4)
        .add("Space", |seat| {
            seat.h = 2.0;
            seat.shape = Some(CapShape::Plain);
        })
        .add("Enter", |seat| seat.h = 2.0);
    board.row(OX, 5.0, R4).right_of_space().keys(["Alt", "Fn"]);

    let mut board = board.build();
    split_case(&mut board);
    board
}

/// Split 4x12 ortholinear board (two 4x6 all-1u halves).
pub(in crate::layout) fn ortho_4x12() -> LayoutFile {
    const OX: f64 = 8.6;
    let mut board = LayoutBuilder::new("Split Ortho 4x12");
    let left: [(super::SculptRow, [&str; 6]); 4] = [
        (R2, ["Tab", "Q", "W", "E", "R", "T"]),
        (R3, ["Esc", "A", "S", "D", "F", "G"]),
        (R4, ["Shift", "Z", "X", "C", "V", "B"]),
        (R4, ["Fn", "Ctrl", "Alt", "Win", "Lower", "Space"]),
    ];
    let right: [(super::SculptRow, [&str; 6]); 4] = [
        (R2, ["Y", "U", "I", "O", "P", "Backspace"]),
        (R3, ["H", "J", "K", "L", ";", "'"]),
        (R4, ["N", "M", ",", ".", "/", "Enter"]),
        (R4, ["Space", "Raise", "Left", "Down", "Up", "Right"]),
    ];
    for (y, &(row, legends)) in left.iter().enumerate() {
        board.row(0.0, y as f64, row).keys(legends);
    }
    for (y, &(row, legends)) in right.iter().enumerate() {
        let mut seat_row = board.row(OX, y as f64, row);
        if y == 3 {
            seat_row.right_of_space();
        }
        seat_row.keys(legends);
    }
    let mut board = board.build();
    split_case(&mut board);
    board
}

/// Row-staggered 60% split with split spacebars (63 keys).
pub(in crate::layout) fn sixty_staggered() -> LayoutFile {
    const GAP: f64 = 3.25;
    let mut board = LayoutBuilder::new("Split 60 Staggered");
    staggered_left_half(&mut board);
    board
        .row(7.0 + GAP, 0.0, R1)
        .keys("7890-=".chars())
        .wide(2.0, "Backspace");
    board
        .row(6.5 + GAP, 1.0, R2)
        .keys("YUIOP[]".chars())
        .wide(1.5, "\\");
    board
        .row(6.75 + GAP, 2.0, R3)
        .keys("HJKL;'".chars())
        .wide(2.25, "Enter");
    board
        .row(7.25 + GAP, 3.0, R4)
        .keys("NM,./".chars())
        .wide(2.75, "Shift");
    board
        .row(7.25 + GAP, 4.0, R4)
        .wide(2.75, "Space")
        .wide(1.25, "Alt")
        .wide(1.25, "Win")
        .wide(1.25, "Menu")
        .wide(1.25, "Ctrl");
    let mut board = board.build();
    split_case(&mut board);
    board
}

/// Row-staggered 65% split with split spacebars, right column and arrows (70 keys).
pub(in crate::layout) fn sixty_five_staggered() -> LayoutFile {
    const GAP: f64 = 3.25;
    let mut board = LayoutBuilder::new("Split 65 Staggered");
    staggered_left_half(&mut board);
    board
        .row(7.0 + GAP, 0.0, R1)
        .keys("7890-=".chars())
        .wide(2.0, "Backspace")
        .keys(["Delete"]);
    board
        .row(6.5 + GAP, 1.0, R2)
        .keys("YUIOP[]".chars())
        .wide(1.5, "\\")
        .keys(["Page Up"]);
    board
        .row(6.75 + GAP, 2.0, R3)
        .keys("HJKL;'".chars())
        .wide(2.25, "Enter")
        .keys(["Page Down"]);
    board
        .row(7.25 + GAP, 3.0, R4)
        .keys("NM,./".chars())
        .wide(1.75, "Shift")
        .keys(["Up", "End"]);
    board
        .row(7.25 + GAP, 4.0, R4)
        .wide(2.75, "Space")
        .keys(["Alt", "Fn", "Ctrl"])
        .keys(ARROWS);
    let mut board = board.build();
    split_case(&mut board);
    board
}

fn staggered_left_half(board: &mut LayoutBuilder) {
    board.row(0.0, 0.0, R1).keys(["Esc"]).keys("123456".chars());
    board
        .row(0.0, 1.0, R2)
        .wide(1.5, "Tab")
        .keys("QWERT".chars());
    board
        .row(0.0, 2.0, R3)
        .wide(1.75, "Caps Lock")
        .keys("ASDFG".chars());
    board
        .row(0.0, 3.0, R4)
        .wide(2.25, "Shift")
        .keys("ZXCVB".chars());
    board
        .row(0.0, 4.0, R4)
        .wide(1.25, "Ctrl")
        .wide(1.25, "Win")
        .wide(1.25, "Alt")
        .wide(2.25, "Space")
        .wide(1.25, "Fn");
}

// Re-export so unused import lint doesn't fire if DIGITS isn't used in this submodule.
const _: &str = DIGITS;
