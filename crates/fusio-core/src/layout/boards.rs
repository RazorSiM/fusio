//! The example boards that are laid out row by row, and the builder that does it.
//!
//! There is one for each common shape. All of them are standard layouts: which keys there are and
//! where, and nothing of what a maker puts round them. The Alices have turned keys, whose places are
//! worked out in `alice`.

pub(super) mod alice;

mod split;

use super::body::Design;
use crate::kit::import::{accepted, accepted_right_of_space};
use crate::profile::SculptRow::{self, R1, R2, R3, R4};
use crate::schema::{LayoutFile, SchemaVersion, SeatEntry};

const DIGITS: &str = "1234567890-=";
const ARROWS: [&str; 3] = ["Left", "Down", "Right"];

/// Lays out a layout file row by row, each key where the one before it ends.
///
/// A seat accepts what an [import](crate::kit::import) lets it accept: other names for its legend,
/// and right of a Space in its row also the other modifiers.
///
/// ```
/// use fusio_core::layout::boards::LayoutBuilder;
/// use fusio_core::profile::SculptRow;
///
/// let mut layout = LayoutBuilder::new("Two halves");
/// layout
///     .row(0.0, 0.0, SculptRow::R4)
///     .wide(1.25, "Ctrl")
///     .wide(2.0, "Space")
///     .keys(["Fn"]);
/// // From here on, all is turned clockwise about the place (6, 0).
/// layout.turned(12.0, [6.0, 0.0]);
/// layout.row(6.0, 0.0, SculptRow::R4).wide(2.0, "Space");
/// let seats = layout.build().seats;
/// assert_eq!((seats[2].x, seats[3].rotation_deg), (3.25, 12.0));
/// assert_eq!(seats[2].accepted_legends, ["Fn", "Alt", "Win", "Menu", "Ctrl"]);
/// ```
#[derive(Debug, Clone)]
pub struct LayoutBuilder {
    layout: LayoutFile,
    /// How far keys are turned, in degrees clockwise from above, and about which place.
    turn: (f64, [f64; 2]),
}

impl LayoutBuilder {
    /// A layout without keys, which leans as far as is usual.
    #[must_use]
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            layout: LayoutFile {
                schema: None,
                schema_version: SchemaVersion,
                name: name.into(),
                typing_angle_deg: Design::default().typing_angle_deg,
                case: None,
                seats: Vec::new(),
            },
            turn: (0.0, [0.0; 2]),
        }
    }

    /// Turn the rows from here on by this many degrees clockwise about a place in units. Their own
    /// places are those from before that.
    pub fn turned(&mut self, degrees: f64, about: [f64; 2]) -> &mut Self {
        // Not turned is the same about any place.
        let about = if degrees == 0.0 { [0.0; 2] } else { about };
        self.turn = (degrees, about);
        self
    }

    /// Start a row of keys with its left end at `x` and its back edge at `y`, in units.
    pub fn row(&mut self, x: f64, y: f64, row: SculptRow) -> SeatRow<'_> {
        SeatRow {
            turn: self.turn,
            seats: &mut self.layout.seats,
            x,
            y,
            row,
            after_space: false,
        }
    }

    /// The layout file. [`schema::write`](crate::schema::write) turns it into text.
    #[must_use]
    pub fn build(self) -> LayoutFile {
        self.layout
    }
}

/// A row that keys are added to from left to right.
#[derive(Debug)]
pub struct SeatRow<'a> {
    seats: &'a mut Vec<SeatEntry>,
    turn: (f64, [f64; 2]),
    x: f64,
    y: f64,
    row: SculptRow,
    /// Whether there is a Space before the next key.
    after_space: bool,
}

impl SeatRow<'_> {
    /// Take the keys from here on for right of a Space that is not in this row.
    pub fn right_of_space(&mut self) -> &mut Self {
        self.after_space = true;
        self
    }

    /// Leave a gap, in units.
    pub fn gap(&mut self, width: f64) -> &mut Self {
        self.x += width;
        self
    }

    /// Add 1u keys with these legends.
    pub fn keys<L: Into<String>>(&mut self, legends: impl IntoIterator<Item = L>) -> &mut Self {
        for legend in legends {
            self.wide(1.0, legend);
        }
        self
    }

    /// Add a key of a width.
    pub fn wide(&mut self, width: f64, legend: impl Into<String>) -> &mut Self {
        self.add(legend, |seat| seat.w = width)
    }

    /// Add a key and change whatever is special about it. The next key starts where it ends.
    pub fn add(
        &mut self,
        legend: impl Into<String>,
        change: impl FnOnce(&mut SeatEntry),
    ) -> &mut Self {
        let legend = legend.into();
        let accepted_legends = if self.after_space {
            accepted_right_of_space(&legend)
        } else {
            accepted(&legend)
        };
        self.after_space |= legend == "Space";
        let (rotation_deg, [rx, ry]) = self.turn;
        let mut seat = SeatEntry {
            accepted_legends,
            rotation_deg,
            rx,
            ry,
            ..SeatEntry::new(self.x, self.y, self.row, legend)
        };
        change(&mut seat);
        self.x += seat.w;
        self.seats.push(seat);
        self
    }
}

// ------------------------------------------------------------------------------------- boards

/// Five rows of 15u.
pub(super) fn sixty() -> LayoutFile {
    let mut board = LayoutBuilder::new("60 ANSI");
    letters(&mut board, 0.0, "Esc", 2.75);
    full_bottom_row(&mut board, 4.0);
    board.build()
}

/// Five rows of 16u, with a gap before the arrows.
pub(super) fn sixty_five() -> LayoutFile {
    let mut board = LayoutBuilder::new("65 ANSI");
    letters(&mut board, 0.0, "Esc", 1.75);
    bottom_row(&mut board, 4.0)
        .wide(1.25, "Alt")
        .wide(1.25, "Fn")
        .gap(0.5)
        .keys(ARROWS);
    board.row(14.0, 3.0, R4).keys(["Up"]);
    side_column(
        &mut board,
        15.0,
        0.0,
        ["Delete", "Page Up", "Page Down", "End"],
    );
    board.build()
}

/// Six rows. The arrows and the keys at the right stand by themselves.
pub(super) fn seventy_five() -> LayoutFile {
    let mut board = LayoutBuilder::new("75 ANSI");
    let mut row = function_keys(&mut board, 0.25, 0.25);
    row.gap(0.25).keys(["Print Screen"]);
    row.gap(0.5).keys(["Delete"]);
    letters(&mut board, 1.25, "`", 1.75);
    bottom_row(&mut board, 5.25).keys(["Alt", "Fn", "Ctrl"]);
    side_column(
        &mut board,
        15.5,
        1.25,
        ["Home", "Page Up", "Page Down", "End"],
    );
    arrows(&mut board, 13.25, 4.5);
    board.build()
}

/// Six rows, with the navigation keys at the right.
pub(super) fn tenkeyless() -> LayoutFile {
    let mut board = LayoutBuilder::new("TKL ANSI");
    six_rows(&mut board);
    board.build()
}

/// The same with a numpad.
pub(super) fn full() -> LayoutFile {
    let mut board = LayoutBuilder::new("Full ANSI");
    six_rows(&mut board);
    numpad(&mut board, 18.5, 1.25);
    board.build()
}

/// Four rows of twelve, in line from front to back.
pub(super) fn ortho() -> LayoutFile {
    let mut board = LayoutBuilder::new("Ortho 4x12");
    board
        .row(0.0, 0.0, R2)
        .keys(["Tab"])
        .keys("QWERTYUIOP".chars())
        .keys(["Backspace"]);
    board
        .row(0.0, 1.0, R3)
        .keys(["Esc"])
        .keys("ASDFGHJKL;'".chars());
    board
        .row(0.0, 2.0, R4)
        .keys(["Shift"])
        .keys("ZXCVBNM,./".chars())
        .keys(["Enter"]);
    board
        .row(0.0, 3.0, R4)
        .keys(["Fn", "Ctrl", "Alt", "Win", "Lower"])
        .wide(2.0, "Space")
        .keys(["Raise", "Left", "Down", "Up", "Right"]);
    board.build()
}

/// Four rows of 12.75u.
pub(super) fn forty() -> LayoutFile {
    let mut board = LayoutBuilder::new("40 staggered");
    board
        .row(0.0, 0.0, R2)
        .keys(["Esc"])
        .keys("QWERTYUIOP".chars())
        .wide(1.75, "Backspace");
    board
        .row(0.0, 1.0, R3)
        .wide(1.25, "Tab")
        .keys("ASDFGHJKL;".chars())
        .wide(1.5, "Enter");
    board
        .row(0.0, 2.0, R4)
        .wide(1.75, "Shift")
        .keys("ZXCVBNM,./".chars())
        .keys(["Shift"]);
    board
        .row(0.0, 3.0, R4)
        .wide(1.25, "Ctrl")
        .keys(["Win"])
        .wide(1.25, "Alt")
        .wide(6.25, "Space")
        .keys(["Alt", "Fn", "Ctrl"]);
    board.build()
}

pub(super) use split::three_by_six;

// -------------------------------------------------------------------------- what they share

/// Esc and the function keys in groups of four, with a gap after Esc and one between the groups.
fn function_keys(board: &mut LayoutBuilder, after_esc: f64, between: f64) -> SeatRow<'_> {
    let mut row = board.row(0.0, 0.0, R1);
    row.keys(["Esc"])
        .gap(after_esc)
        .keys(["F1", "F2", "F3", "F4"])
        .gap(between)
        .keys(["F5", "F6", "F7", "F8"])
        .gap(between)
        .keys(["F9", "F10", "F11", "F12"]);
    row
}

/// The number row and the three rows of letters, from their first key on. The right Shift has this
/// width.
fn letters(board: &mut LayoutBuilder, y: f64, first: &str, right_shift: f64) {
    board
        .row(0.0, y, R1)
        .keys([first])
        .keys(DIGITS.chars())
        .wide(2.0, "Backspace");
    board
        .row(0.0, y + 1.0, R2)
        .wide(1.5, "Tab")
        .keys("QWERTYUIOP[]".chars())
        .wide(1.5, "\\");
    board
        .row(0.0, y + 2.0, R3)
        .wide(1.75, "Caps Lock")
        .keys("ASDFGHJKL;'".chars())
        .wide(2.25, "Enter");
    board
        .row(0.0, y + 3.0, R4)
        .wide(2.25, "Shift")
        .keys("ZXCVBNM,./".chars())
        .wide(right_shift, "Shift");
}

/// The bottom row up to the Space.
fn bottom_row(board: &mut LayoutBuilder, y: f64) -> SeatRow<'_> {
    let mut row = board.row(0.0, y, R4);
    row.wide(1.25, "Ctrl")
        .wide(1.25, "Win")
        .wide(1.25, "Alt")
        .wide(6.25, "Space");
    row
}

/// The bottom row with four more keys, 15u wide.
fn full_bottom_row(board: &mut LayoutBuilder, y: f64) {
    bottom_row(board, y)
        .wide(1.25, "Alt")
        .wide(1.25, "Win")
        .wide(1.25, "Menu")
        .wide(1.25, "Ctrl");
}

/// Four keys under each other, beside the number row and the letters.
fn side_column(board: &mut LayoutBuilder, x: f64, y: f64, legends: [&str; 4]) {
    for ((legend, row), down) in legends
        .into_iter()
        .zip([R1, R2, R3, R4])
        .zip([0.0, 1.0, 2.0, 3.0])
    {
        board.row(x, y + down, row).keys([legend]);
    }
}

fn arrows(board: &mut LayoutBuilder, x: f64, y: f64) {
    board.row(x + 1.0, y, R4).keys(["Up"]);
    board.row(x, y + 1.0, R4).keys(ARROWS);
}

/// All of a tenkeyless board.
fn six_rows(board: &mut LayoutBuilder) {
    function_keys(board, 1.0, 0.5)
        .gap(0.25)
        .keys(["Print Screen", "Scroll Lock", "Pause"]);
    letters(board, 1.25, "`", 2.75);
    full_bottom_row(board, 5.25);
    let right = 15.25;
    board
        .row(right, 1.25, R1)
        .keys(["Insert", "Home", "Page Up"]);
    board
        .row(right, 2.25, R2)
        .keys(["Delete", "End", "Page Down"]);
    arrows(board, right, 4.25);
}

fn numpad(board: &mut LayoutBuilder, x: f64, y: f64) {
    board
        .row(x, y, R1)
        .keys(["Num Lock", "Num /", "Num *", "Num -"]);
    board
        .row(x, y + 1.0, R2)
        .keys(["Num 7", "Num 8", "Num 9"])
        // A cap two rows high has the sculpt of the lower one.
        .add("Num +", |seat| (seat.h, seat.row) = (2.0, R3));
    board.row(x, y + 2.0, R3).keys(["Num 4", "Num 5", "Num 6"]);
    board
        .row(x, y + 3.0, R4)
        .keys(["Num 1", "Num 2", "Num 3"])
        .add("Num Enter", |seat| seat.h = 2.0);
    board.row(x, y + 4.0, R4).wide(2.0, "Num 0").keys(["Num ."]);
}
