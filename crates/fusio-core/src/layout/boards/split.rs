//! The example of a split keyboard: columns that are as far up or down as the fingers are long, and
//! thumb keys on an arc.

use super::LayoutBuilder;
use crate::profile::CapShape;
use crate::profile::SculptRow::{R2, R3, R4};
use crate::schema::{CaseEntry, CaseOptions, LayoutFile};

/// How wide the two halves are together, with the gap between them, in units.
const WIDTH: f64 = 15.6;

/// How much lower each column is than that of the middle finger, from the outside in.
const LOWER: [f64; 6] = [0.375, 0.375, 0.125, 0.0, 0.125, 0.25];

/// The thumb keys of the left half from the outside in: where each is before it is turned, how high
/// it is, and by how many degrees it is turned about its front left corner.
///
/// There is no usual sculpt for them. They have the one of the row in front, as most kits do.
const THUMBS: [([f64; 2], f64, f64); 3] = [
    ([3.5, 3.17], 1.0, 0.0),
    ([4.5, 3.17], 1.0, 12.0),
    ([5.5, 2.9], 1.5, 24.0),
];

/// What is on the keys of a half: three rows from the outside in, and the thumb keys.
struct Keys {
    rows: [[&'static str; 6]; 3],
    thumbs: [&'static str; 3],
}

const LEFT: Keys = Keys {
    rows: [
        ["Tab", "Q", "W", "E", "R", "T"],
        ["Esc", "A", "S", "D", "F", "G"],
        ["Shift", "Z", "X", "C", "V", "B"],
    ],
    thumbs: ["Win", "Lower", "Space"],
};

const RIGHT: Keys = Keys {
    rows: [
        ["Backspace", "P", "O", "I", "U", "Y"],
        ["'", ";", "L", "K", "J", "H"],
        ["Shift", "/", ".", ",", "M", "N"],
    ],
    thumbs: ["Alt", "Raise", "Enter"],
};

/// Three rows of six keys and three thumb keys on each side, with a case round each half.
pub fn three_by_six() -> LayoutFile {
    let mut board = LayoutBuilder::new("Split 3x6");
    half(&mut board, &LEFT, false);
    half(&mut board, &RIGHT, true);
    let mut board = board.build();
    board.case = Some(CaseEntry::Made(CaseOptions {
        split: true,
        ..CaseOptions::default()
    }));
    board
}

/// One half, which is the left one or its mirror image.
fn half(board: &mut LayoutBuilder, keys: &Keys, mirrored: bool) {
    let left_edge = |x: f64| if mirrored { WIDTH - x - 1.0 } else { x };
    for ((legends, row), y) in keys.rows.iter().zip([R2, R3, R4]).zip([0.0, 1.0, 2.0]) {
        for ((legend, lower), x) in legends.iter().zip(LOWER).zip(0_u8..) {
            board
                .row(left_edge(x.into()), y + lower, row)
                .keys([*legend]);
        }
    }
    for (legend, ([x, y], height, degrees)) in keys.thumbs.iter().zip(THUMBS) {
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
            // A spacebar's shape is for keys that are wider than high.
            seat.shape = (*legend == "Space").then_some(CapShape::Plain);
        });
    }
    board.turned(0.0, [0.0; 2]);
}
