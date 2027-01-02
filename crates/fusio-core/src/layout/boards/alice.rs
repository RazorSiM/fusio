//! The Alices: two blocks of keys that lean away from each other, and a straight one at each side.
//!
//! No table says where their keys are. The rows of each block do, and a few rules that put the
//! blocks as close to each other as the caps allow.

use std::ops::Range;

use kurbo::{Affine, Point};

use super::{ARROWS, LayoutBuilder};
use crate::kit::import::accepted_right_of_space;
use crate::layout::stand::PITCH;
use crate::profile::SculptRow::{self, R1, R2, R3, R4};
use crate::profile::{CapShape, ProfileId};
use crate::schema::LayoutFile;

/// How far the blocks in the middle are turned, in degrees: the left one clockwise, the right one
/// the other way.
const ANGLE: f64 = 12.0;

/// How far apart their thumb rows are, in units.
const APART: f64 = 0.45;

/// The least air between the feet of a turned cap and a straight one, in millimetres. Between two
/// caps of a row it is 0.95.
const AIR: f64 = 0.5;

/// How far keys that stand by themselves are from the block beside them, in units.
const BESIDE: f64 = 0.25;

/// The parts of a unit that a place is rounded to: 2 micrometres.
const PARTS: f64 = 1e4;

/// Which keys it has besides the letters.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(in crate::layout) enum Kind {
    /// A column at the left, and no arrows.
    Plain,
    /// The same with split backspace.
    PlainSplitBs,
    /// A column at the right, and arrows.
    Arrows,
    /// The same with a function row above it.
    Arrows75,
    /// The same with the keys of an ISO board.
    IsoArrows,
}

impl Kind {
    fn name(self) -> &'static str {
        match self {
            Self::Plain => "Alice",
            Self::PlainSplitBs => "Alice Split BS",
            Self::Arrows => "Alice Arrows",
            Self::Arrows75 => "Alice 75",
            Self::IsoArrows => "Alice Arrows ISO",
        }
    }

    fn has_arrows(self) -> bool {
        matches!(self, Self::Arrows | Self::Arrows75 | Self::IsoArrows)
    }

    fn has_f_row(self) -> bool {
        self == Self::Arrows75
    }

    fn is_split_bs(self) -> bool {
        self == Self::PlainSplitBs
    }

    fn is_iso(self) -> bool {
        self == Self::IsoArrows
    }

    /// How much higher the straight block at the right is than the turned one, in units. One that is
    /// a little higher comes closer.
    fn raised(self) -> f64 {
        if self.has_arrows() { 0.195 } else { 0.08 }
    }
}

/// A row of a block.
struct Row {
    /// Where it starts.
    from: f64,
    /// The widths and legends of its keys.
    keys: Vec<(f64, String)>,
}

impl Row {
    fn end(&self) -> f64 {
        self.from + self.keys.iter().map(|(width, _)| width).sum::<f64>()
    }
}

/// Keys of 1u.
fn singles(from: f64, legends: &str) -> Row {
    let keys = legends.chars().map(|legend| (1.0, legend.to_string()));
    let keys = keys.collect();
    Row { from, keys }
}

fn wide<const N: usize>(from: f64, keys: [(f64, &str); N]) -> Row {
    let keys = keys.map(|(width, legend)| (width, legend.to_owned()));
    let keys = keys.into();
    Row { from, keys }
}

fn lay(board: &mut LayoutBuilder, [x, y]: [f64; 2], row: SculptRow, Row { from, keys }: &Row) {
    let mut row = board.row(x + from, y, row);
    for (width, legend) in keys {
        row.wide(*width, legend);
    }
}

/// Keys that are right of a Space which another block has, so they accept what such keys do.
fn lay_right_of_space(board: &mut LayoutBuilder, [x, y]: [f64; 2], Row { from, keys }: &Row) {
    let mut row = board.row(x + from, y, R4);
    for (width, legend) in keys {
        row.add(legend, |seat| {
            seat.w = *width;
            seat.accepted_legends = accepted_right_of_space(legend);
        });
    }
}

/// A block that is turned about its back left corner. The last row is for the thumbs.
struct Turned {
    corner: Point,
    degrees: f64,
    rows: [Row; 5],
}

impl Turned {
    /// The two in the middle.
    fn both(arrows: bool, iso: bool) -> [Self; 2] {
        let mut left = Self {
            corner: Point::ZERO,
            degrees: ANGLE,
            rows: [
                singles(0.5, "3456"),
                singles(0.0, "WERT"),
                singles(0.25, "SDFG"),
                singles(0.75, "XCVB"),
                wide(0.75, [(1.5, "Alt"), (2.0, "Space"), (1.0, "Fn")]),
            ],
        };
        let mut right = Self {
            corner: Point::ZERO,
            degrees: -ANGLE,
            rows: [
                singles(0.5, "7890"),
                singles(0.0, "YUIO"),
                singles(0.25, "HJKL"),
                singles(-0.25, "BNM,"),
                wide(-0.5, [(2.75, "Space"), (1.5, "Alt")]),
            ],
        };
        if arrows {
            left.rows[4] = wide(0.75, [(1.25, "Alt"), (2.25, "Space"), (1.0, "Fn")]);
            right.rows[1] = singles(0.0, "YUIOP");
            right.rows[3] = singles(-0.25, "BNM,.");
            let right_alt = if iso { "AltGr" } else { "Alt" };
            right.rows[4] = wide(-0.25, [(1.0, "Fn"), (2.75, "Space"), (1.0, right_alt)]);
        }
        // They are as high as each other: 3 and 0 begin and end at the same height.
        right.corner.y = left.at(0.5, 0.0).y - right.at(right.rows[0].end(), 0.0).y;
        // The back corners of the thumb rows are nearest to each other.
        let end = left.at(left.rows[4].end(), 4.0).x;
        right.corner.x = end + APART - right.at(right.rows[4].from, 4.0).x;
        [left, right]
    }

    /// Where a place of the block is on the board.
    fn at(&self, x: f64, y: f64) -> Point {
        let turn = Affine::rotate_about(self.degrees.to_radians(), self.corner);
        turn * (self.corner + (x, y))
    }

    /// The outlines of the keys of some rows, each smaller by this on all sides.
    fn outlines(&self, rows: Range<usize>, smaller: f64) -> Vec<[Point; 4]> {
        let mut outlines = Vec::new();
        for row in rows {
            let Row { from, keys } = &self.rows[row];
            let (back, front) = (row as f64 + smaller, row as f64 + 1.0 - smaller);
            let mut left = *from;
            for (width, _) in keys {
                let (start, end) = (left + smaller, left + width - smaller);
                let corners = [(start, back), (end, back), (end, front), (start, front)];
                outlines.push(corners.map(|(x, y)| self.at(x, y)));
                left += width;
            }
        }
        outlines
    }

    fn lay(&self, board: &mut LayoutBuilder) {
        let corner = [self.corner.x, self.corner.y];
        board.turned(self.degrees, corner);
        let [x, y] = corner;
        let [first, second, third, fourth, thumbs] = &self.rows;
        lay(board, [x, y], R1, first);
        lay(board, [x, y + 1.0], R2, second);
        lay(board, [x, y + 2.0], R3, third);
        lay(board, [x, y + 3.0], R4, fourth);
        if self.degrees > 0.0 {
            lay(board, [x, y + 4.0], R4, thumbs);
        } else {
            lay_right_of_space(board, [x, y + 4.0], thumbs);
        }
        board.turned(0.0, [0.0; 2]);
    }
}

/// The least `x` that outlines have between two heights. `infinity` if there are none.
fn leftmost(outlines: &[[Point; 4]], [from, to]: [f64; 2]) -> f64 {
    let mut least = f64::INFINITY;
    for corners in outlines {
        for i in 0..4 {
            let (start, end) = (corners[i], corners[(i + 1) % 4]);
            if start.y.min(end.y) >= to || start.y.max(end.y) <= from {
                continue;
            }
            for height in [from, to] {
                let share = ((height - start.y) / (end.y - start.y)).clamp(0.0, 1.0);
                least = least.min(start.lerp(end, share).x);
            }
        }
    }
    least
}

/// The straight blocks: the rows of the letters and the one of the digits, from the first row's left
/// end. Each row stands one step further out than the one before, as those of the turned blocks do.
fn straight(kind: Kind) -> [[Row; 4]; 2] {
    let left = [
        wide(
            0.0,
            [
                (
                    1.0,
                    if kind.has_arrows() && !kind.has_f_row() {
                        "Esc"
                    } else {
                        "`"
                    },
                ),
                (1.0, "1"),
                (1.0, "2"),
            ],
        ),
        wide(0.0, [(1.5, "Tab"), (1.0, "Q")]),
        wide(0.0, [(1.75, "Caps Lock"), (1.0, "A")]),
        if kind.is_iso() {
            wide(0.0, [(1.25, "Shift"), (1.0, "ISO \\"), (1.0, "Z")])
        } else {
            wide(0.0, [(2.25, "Shift"), (1.0, "Z")])
        },
    ];
    let digits = if kind.is_split_bs() {
        wide(
            0.0,
            [(1.0, "-"), (1.0, "="), (1.0, "Backspace"), (1.0, "Delete")],
        )
    } else {
        wide(0.0, [(1.0, "-"), (1.0, "="), (2.0, "Backspace")])
    };
    let home = wide(-0.25, [(1.0, ";"), (1.0, "'"), (2.25, "Enter")]);
    let right = match kind {
        Kind::Plain | Kind::PlainSplitBs => [
            digits,
            wide(-0.5, [(1.0, "P"), (1.0, "["), (1.0, "]"), (1.5, "\\")]),
            home,
            wide(
                -0.75,
                [(1.0, "."), (1.0, "/"), (1.75, "Shift"), (1.0, "Fn")],
            ),
        ],
        // The last row is a unit shorter, for the arrow in front of it.
        Kind::Arrows | Kind::Arrows75 => [
            digits,
            wide(0.5, [(1.0, "["), (1.0, "]"), (1.5, "\\")]),
            home,
            wide(0.25, [(1.0, "/"), (1.75, "Shift")]),
        ],
        // Without the Enter, which is in two rows.
        Kind::IsoArrows => [
            digits,
            singles(0.5, "[]"),
            wide(-0.25, [(1.0, ";"), (1.0, "'"), (1.0, "ISO #")]),
            wide(0.25, [(1.0, "/"), (1.75, "Shift")]),
        ],
    };
    [left, right]
}

/// How long the first row of the right block is. The others end where it does, one step further out
/// each.
const RIGHT_ROW: f64 = 4.0;

/// Where the straight blocks are: the left ends of their first rows.
struct Sides {
    left: Point,
    right: Point,
}

impl Sides {
    /// As close to the turned blocks as the caps allow. `smaller` is what is between two feet that
    /// are as close as they may be, half of it for each.
    fn beside([left, right]: &[Turned; 2], rows: &[[Row; 4]; 2], kind: Kind, smaller: f64) -> Self {
        // The home rows are level: A with S, and ; with L.
        let left_y = left.at(0.75, 2.5).y - 2.5;
        let right_y = right.at(3.75, 2.5).y - 2.5 - kind.raised();
        let left_keys = left.outlines(0..5, smaller);
        let right_keys = right.outlines(0..5, smaller).into_iter();
        // The same from the other side.
        let mirrored = |corners: [Point; 4]| corners.map(|at| Point::new(-at.x, at.y));
        let right_keys: Vec<_> = right_keys.map(mirrored).collect();

        // Where the first rows begin, by the row that is closest to the turned keys.
        let mut left_x = f64::INFINITY;
        let mut right_x = f64::NEG_INFINITY;
        for ((of_left, of_right), n) in rows[0].iter().zip(&rows[1]).zip(0..) {
            let n = f64::from(n);
            let heights = |y: f64| [y + n + smaller, y + n + 1.0 - smaller];
            // Not by the key next to the turned ones in the row of the digits: it moves back.
            let moves = if n < 1.0 { 1.0 } else { 0.0 };
            let end = of_left.end() - moves - step() * n - smaller;
            left_x = left_x.min(leftmost(&left_keys, heights(left_y)) - end);
            let start = of_right.from + moves + step() * n + smaller;
            right_x = right_x.max(-leftmost(&right_keys, heights(right_y)) - start);
        }
        Self {
            left: Point::new(left_x, left_y),
            right: Point::new(right_x, right_y),
        }
    }

    /// Where the row at the left begins that is so many units in front of the first.
    fn left(&self, down: f64) -> [f64; 2] {
        [self.left.x - step() * down, self.left.y + down]
    }

    fn right(&self, down: f64) -> [f64; 2] {
        [self.right.x + step() * down, self.right.y + down]
    }
}

/// How much further out a straight row is than the one before it: as much as a turned one is.
fn step() -> f64 {
    ANGLE.to_radians().sin()
}

pub(in crate::layout) fn alice(kind: Kind) -> LayoutFile {
    let mut board = LayoutBuilder::new(kind.name());
    let turned = Turned::both(kind.has_arrows(), kind.is_iso());
    for block in &turned {
        block.lay(&mut board);
    }

    // A foot is smaller than its key. With half of the air added to it, two that are as close as
    // they may be touch.
    let foot = ProfileId::Cherry.profile().foot_half(1.0, 1.0).x;
    let smaller = (PITCH / 2.0 - foot - AIR / 2.0) / PITCH;
    let rows = straight(kind);
    let sides = Sides::beside(&turned, &rows, kind, smaller);
    let of_both = rows[0].iter().zip(&rows[1]);
    for (((left, right), sculpt), n) in of_both.zip([R1, R2, R3, R4]).zip(0..) {
        lay(&mut board, sides.left(f64::from(n)), sculpt, left);
        lay(&mut board, sides.right(f64::from(n)), sculpt, right);
    }
    lay_the_rest(&mut board, &sides, kind);

    let mut board = board.build();
    move_back(&mut board, &turned, smaller);
    if kind.has_f_row() {
        const F_ROW_WIDTH: f64 = 14.5;
        let (min_x, max_x, min_y) = board_bounds(&board);
        let fx = (min_x + max_x - F_ROW_WIDTH) / 2.0;
        let fy = min_y - 1.35;
        let mut f_row = LayoutBuilder::new(kind.name());
        f_row
            .row(fx, fy, R1)
            .keys(["Esc"])
            .gap(0.5)
            .keys(["F1", "F2", "F3", "F4"])
            .gap(0.5)
            .keys(["F5", "F6", "F7", "F8"])
            .gap(0.5)
            .keys(["F9", "F10", "F11", "F12"]);
        board.seats.extend(f_row.build().seats);
    }
    settle(&mut board);
    board
}

fn board_bounds(board: &LayoutFile) -> (f64, f64, f64) {
    let mut min_x = f64::INFINITY;
    let mut max_x = f64::NEG_INFINITY;
    let mut min_y = f64::INFINITY;
    for seat in &board.seats {
        let turn =
            Affine::rotate_about(seat.rotation_deg.to_radians(), Point::new(seat.rx, seat.ry));
        for (across, down) in [(0.0, 0.0), (seat.w, 0.0), (seat.w, seat.h), (0.0, seat.h)] {
            let corner = turn * Point::new(seat.x + across, seat.y + down);
            min_x = min_x.min(corner.x);
            max_x = max_x.max(corner.x);
            min_y = min_y.min(corner.y);
        }
    }
    (min_x, max_x, min_y)
}

/// Everything round the straight blocks: the keys in front of them, the column and the arrows. And
/// the ISO Enter, which is in two rows.
fn lay_the_rest(board: &mut LayoutBuilder, sides: &Sides, kind: Kind) {
    let is_plain = !kind.has_arrows();
    let (left, right) = (sides.left(3.0), sides.right(3.0));
    let in_front = |[x, y]: [f64; 2], down: f64| [x, y + down];
    let bottom = if is_plain {
        wide(0.0, [(1.5, "Ctrl")])
    } else {
        wide(0.0, [(1.25, "Ctrl"), (1.25, "Win")])
    };
    lay(board, in_front(left, 1.0), R4, &bottom);
    if is_plain {
        let ctrl = wide(RIGHT_ROW - 1.5, [(1.5, "Ctrl")]);
        lay_right_of_space(board, in_front(right, 1.0), &ctrl);
    } else {
        let up = wide(RIGHT_ROW - 1.0 + BESIDE, [(1.0, "Up")]);
        lay(board, in_front(right, BESIDE), R4, &up);
        let others = ARROWS.map(|legend| (1.0, legend));
        let others = wide(RIGHT_ROW - 2.0 + BESIDE, others);
        lay(board, in_front(right, 1.0 + BESIDE), R4, &others);
    }

    let first = if is_plain { "Esc" } else { "Delete" };
    let column = [first, "Page Up", "Page Down"].into_iter();
    // The ISO Enter is a step further out than its first row, and there is a gap beside it too.
    let enter = if kind.is_iso() { step() } else { 0.0 };
    for ((legend, sculpt), n) in column.zip([R1, R2, R3]).zip(0..) {
        let (at, from) = if is_plain {
            (sides.left(f64::from(n)), -1.0 - BESIDE)
        } else {
            (sides.right(f64::from(n)), RIGHT_ROW + BESIDE + enter)
        };
        lay(board, at, sculpt, &wide(from, [(1.0, legend)]));
    }

    if kind.is_iso() {
        // It ends with the home row, which its lower part is in.
        let [x, y] = sides.right(2.0);
        let mut row = board.row(x + RIGHT_ROW - 1.5, y - 1.0, R3);
        row.add("Enter", |seat| {
            (seat.w, seat.h, seat.shape) = (1.5, 2.0, Some(CapShape::Iso));
        });
    }
}

/// Move the keys next to the turned ones in the row of the digits back until they clear the turned
/// row in front of them.
fn move_back(board: &mut LayoutFile, [left, right]: &[Turned; 2], smaller: f64) {
    for (legend, block) in [("2", left), ("-", right)] {
        let in_front = block.outlines(1..2, smaller).into_iter();
        let turned_over = in_front.map(|corners| corners.map(|at| Point::new(at.y, at.x)));
        let turned_over: Vec<_> = turned_over.collect();
        for seat in &mut board.seats {
            if seat.accepted_legends[0] == legend {
                let clear = leftmost(&turned_over, [seat.x + smaller, seat.x + 1.0 - smaller]);
                seat.y = seat.y.min(clear + smaller - 1.0);
            }
        }
    }
}

/// Move a board so that it begins at the origin, and round its places.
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
