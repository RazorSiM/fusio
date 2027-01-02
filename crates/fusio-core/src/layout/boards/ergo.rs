//! Angled columnar unibody ergonomic example boards.

use kurbo::{Affine, Point};

use super::LayoutBuilder;
use crate::profile::SculptRow::{R1, R2, R3, R4};
use crate::schema::LayoutFile;

/// Columnar vertical stagger from pinky to index finger, in units.
const LOWER: [f64; 6] = [0.25, 0.25, 0.1, 0.0, 0.1, 0.2];

/// Rounding precision for normalized coordinates (2 micrometres).
const PARTS: f64 = 1e4;

/// Unibody angled 3x6 columnar keyboard with a centered 2u spacebar thumb row.
pub(in crate::layout) fn unibody_3x6() -> LayoutFile {
    let mut board = LayoutBuilder::new("Ergo Unibody 3x6");
    let left_rows: [(super::SculptRow, [&str; 6]); 3] = [
        (R2, ["Tab", "Q", "W", "E", "R", "T"]),
        (R3, ["Esc", "A", "S", "D", "F", "G"]),
        (R4, ["Shift", "Z", "X", "C", "V", "B"]),
    ];
    let right_rows: [(super::SculptRow, [&str; 6]); 3] = [
        (R2, ["Y", "U", "I", "O", "P", "Backspace"]),
        (R3, ["H", "J", "K", "L", ";", "'"]),
        (R4, ["N", "M", ",", ".", "/", "Shift"]),
    ];
    angled_half(&mut board, 0.0, 10.0, [6.0, 3.2], &left_rows, false);
    angled_half(&mut board, 9.0, -10.0, [9.0, 3.2], &right_rows, true);
    board
        .row(4.5, 3.55, R4)
        .keys(["Ctrl", "Lower"])
        .wide(2.0, "Space")
        .keys(["Raise", "Alt"]);
    let mut board = board.build();
    settle(&mut board);
    board
}

/// Unibody angled 4x6 columnar keyboard (with number row) and dual 2u spacebars.
pub(in crate::layout) fn unibody_4x6() -> LayoutFile {
    let mut board = LayoutBuilder::new("Ergo Unibody 4x6");
    let left_rows: [(super::SculptRow, [&str; 6]); 4] = [
        (R1, ["`", "1", "2", "3", "4", "5"]),
        (R2, ["Tab", "Q", "W", "E", "R", "T"]),
        (R3, ["Esc", "A", "S", "D", "F", "G"]),
        (R4, ["Shift", "Z", "X", "C", "V", "B"]),
    ];
    let right_rows: [(super::SculptRow, [&str; 6]); 4] = [
        (R1, ["6", "7", "8", "9", "0", "="]),
        (R2, ["Y", "U", "I", "O", "P", "Backspace"]),
        (R3, ["H", "J", "K", "L", ";", "'"]),
        (R4, ["N", "M", ",", ".", "/", "Shift"]),
    ];
    angled_half(&mut board, 0.0, 10.0, [6.0, 4.2], &left_rows, false);
    angled_half(&mut board, 9.2, -10.0, [9.2, 4.2], &right_rows, true);
    board
        .row(4.6, 4.55, R4)
        .keys(["Lower"])
        .wide(2.0, "Space")
        .wide(2.0, "Space")
        .keys(["Raise"]);
    let mut board = board.build();
    settle(&mut board);
    board
}

fn angled_half(
    board: &mut LayoutBuilder,
    ox: f64,
    angle: f64,
    pivot: [f64; 2],
    rows: &[(super::SculptRow, [&str; 6])],
    mirrored: bool,
) {
    board.turned(angle, pivot);
    for (y, &(row, legends)) in rows.iter().enumerate() {
        for (col, &legend) in legends.iter().enumerate() {
            let stagger = if mirrored { LOWER[5 - col] } else { LOWER[col] };
            board
                .row(ox + col as f64, y as f64 + stagger, row)
                .keys([legend]);
        }
    }
    board.turned(0.0, [0.0; 2]);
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
