//! The example boards, and the builder that lays out a board row by row.
//!
//! There is one for each common shape. All of them are standard layouts: which keys there are and
//! where, and nothing of what a maker puts round them. A board that a starter kit is made for has a
//! seat for each of its keys, in the same places, so that the two cannot drift apart. The Alices
//! have turned keys, whose places are worked out in `alice`.

pub(super) mod alice;

mod split;

use super::body::Design;
use crate::kit::import::{accepted, accepted_right_of_space};
use crate::kit::templates::{KitPreset, numpad_board, sixty_five_board};
use crate::profile::SculptRow::{self, R1, R2, R3, R4};
use crate::schema::{KeyEntry, LayoutFile, SchemaVersion, SeatEntry};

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

    /// Add a seat for each of these keys of a kit, which are moved by so many units.
    fn keys_of_kit(&mut self, keys: Vec<KeyEntry>, [right, down]: [f64; 2]) {
        // The row whose Space is before the next key.
        let mut space = None;
        for key in keys {
            let mut row = self.row(right + key.x, down + key.y, key.row);
            row.after_space = space == Some(key.y);
            row.add(key.legend, |seat| {
                (seat.w, seat.h, seat.shape) = (key.w, key.h, key.shape);
            });
            if row.after_space {
                space = Some(key.y);
            }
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
    bottom_row(&mut board, 4.0)
        .wide(1.25, "Alt")
        .wide(1.25, "Win")
        .wide(1.25, "Menu")
        .wide(1.25, "Ctrl");
    board.build()
}

/// Five rows of 15u, winkeyless with a 7u spacebar.
pub(super) fn sixty_wkl() -> LayoutFile {
    let mut board = LayoutBuilder::new("60 WKL");
    letters(&mut board, 0.0, "Esc", 2.75);
    wkl_bottom_row(&mut board, 4.0).gap(1.0).wide(1.5, "Ctrl");
    board.build()
}

/// Five rows of 16u, with a gap before the arrows.
pub(super) fn sixty_five() -> LayoutFile {
    let mut board = LayoutBuilder::new("65 ANSI");
    // The starter kit has a few more keys, for other boards.
    board.keys_of_kit(sixty_five_board().build().keys, [0.0, 0.0]);
    board.build()
}

/// Five rows of 16u, winkeyless with a 7u spacebar and a gap before the arrows.
pub(super) fn sixty_five_wkl() -> LayoutFile {
    let mut board = LayoutBuilder::new("65 WKL");
    let top: Vec<_> = sixty_five_board()
        .build()
        .keys
        .into_iter()
        .filter(|key| key.y < 4.0)
        .collect();
    board.keys_of_kit(top, [0.0, 0.0]);
    wkl_bottom_row(&mut board, 4.0).gap(0.5).keys(ARROWS);
    board.build()
}

/// Six rows. The arrows and the keys at the right stand by themselves.
pub(super) fn seventy_five() -> LayoutFile {
    let mut board = LayoutBuilder::new("75 ANSI");
    seventy_five_upper(&mut board);
    bottom_row(&mut board, 5.25).keys(["Alt", "Fn", "Ctrl"]);
    board.build()
}

/// Six rows, winkeyless with a 7u spacebar and dropped arrows.
pub(super) fn seventy_five_wkl() -> LayoutFile {
    let mut board = LayoutBuilder::new("75 WKL");
    seventy_five_upper(&mut board);
    wkl_bottom_row(&mut board, 5.25);
    board.build()
}

fn seventy_five_upper(board: &mut LayoutBuilder) {
    board
        .row(0.0, 0.0, R1)
        .keys(["Esc"])
        .gap(0.25)
        .keys(["F1", "F2", "F3", "F4"])
        .gap(0.25)
        .keys(["F5", "F6", "F7", "F8"])
        .gap(0.25)
        .keys(["F9", "F10", "F11", "F12"])
        .gap(0.25)
        .keys(["Print Screen"])
        .gap(0.5)
        .keys(["Delete"]);
    letters(board, 1.25, "`", 1.75);
    board.row(15.5, 1.25, R1).keys(["Home"]);
    board.row(15.5, 2.25, R2).keys(["Page Up"]);
    board.row(15.5, 3.25, R3).keys(["Page Down"]);
    board.row(15.5, 4.25, R4).keys(["End"]);
    board.row(14.25, 4.5, R4).keys(["Up"]);
    board.row(13.25, 5.5, R4).keys(ARROWS);
}

/// Six rows, with the navigation keys at the right.
pub(super) fn tenkeyless() -> LayoutFile {
    of_kits("TKL ANSI", &[(KitPreset::TklBase, [0.0, 0.0])])
}

/// Six rows, ISO, with the navigation keys at the right.
pub(super) fn tenkeyless_iso() -> LayoutFile {
    of_kits("TKL ISO", &[(KitPreset::Iso, [0.0, 0.0])])
}

/// Six rows, ANSI, with a 7u Tsangan bottom row and the navigation keys at the right.
pub(super) fn tenkeyless_tsangan() -> LayoutFile {
    let mut board = LayoutBuilder::new("TKL Tsangan");
    let top: Vec<_> = KitPreset::TklBase
        .kit()
        .keys
        .into_iter()
        .filter(|key| key.y < 5.0)
        .collect();
    board.keys_of_kit(top, [0.0, 0.0]);
    board
        .row(0.0, 5.25, R4)
        .wide(1.5, "Ctrl")
        .keys(["Win"])
        .wide(1.5, "Alt")
        .wide(7.0, "Space")
        .wide(1.5, "Alt")
        .keys(["Win"])
        .wide(1.5, "Ctrl")
        .gap(0.25)
        .keys(ARROWS);
    board.build()
}

/// Six rows, winkeyless with a 7u spacebar and the navigation keys at the right.
pub(super) fn tenkeyless_wkl() -> LayoutFile {
    let mut board = LayoutBuilder::new("TKL WKL");
    let top: Vec<_> = KitPreset::TklBase
        .kit()
        .keys
        .into_iter()
        .filter(|key| key.y < 5.0)
        .collect();
    board.keys_of_kit(top, [0.0, 0.0]);
    wkl_bottom_row(&mut board, 5.25)
        .gap(1.0)
        .wide(1.5, "Ctrl")
        .gap(0.25)
        .keys(ARROWS);
    board.build()
}

/// Compact 1800 layout with a numpad and dropped arrow cluster.
pub(super) fn compact_1800() -> LayoutFile {
    let mut board = LayoutBuilder::new("1800 ANSI");
    board
        .row(0.0, 0.0, R1)
        .keys(["Esc"])
        .gap(0.5)
        .keys(["F1", "F2", "F3", "F4"])
        .gap(0.25)
        .keys(["F5", "F6", "F7", "F8"])
        .gap(0.25)
        .keys(["F9", "F10", "F11", "F12"])
        .gap(1.5)
        .keys(["Insert", "Home", "Page Up", "Delete"]);
    letters(&mut board, 1.25, "`", 1.75);
    bottom_row(&mut board, 5.25).keys(["Alt", "Fn", "Ctrl"]);
    board.row(14.25, 4.5, R4).keys(["Up"]);
    board.row(13.25, 5.5, R4).keys(ARROWS);
    board
        .row(15.5, 1.25, R1)
        .keys(["Num Lock", "Num /", "Num *", "Num -"]);
    board
        .row(15.5, 2.25, R2)
        .keys(["Num 7", "Num 8", "Num 9"])
        .add("Num +", |seat| (seat.h, seat.row) = (2.0, R3));
    board.row(15.5, 3.25, R3).keys(["Num 4", "Num 5", "Num 6"]);
    board
        .row(15.5, 4.25, R4)
        .keys(["Num 1", "Num 2", "Num 3"])
        .add("Num Enter", |seat| seat.h = 2.0);
    board.row(16.5, 5.25, R4).keys(["Num 0", "Num ."]);
    board.build()
}

/// The same with a numpad.
pub(super) fn full() -> LayoutFile {
    let mut board = LayoutBuilder::new("Full ANSI");
    board.keys_of_kit(KitPreset::TklBase.kit().keys, [0.0, 0.0]);
    board.keys_of_kit(numpad_board().build().keys, [18.5, 1.25]);
    board.build()
}

/// Four rows of twelve, in line from front to back.
pub(super) fn ortho() -> LayoutFile {
    of_kits("Ortho 4x12", &[(KitPreset::Forty, [0.0, 0.0])])
}

/// Four rows of 12.75u.
pub(super) fn forty_staggered() -> LayoutFile {
    of_kits("40 staggered", &[(KitPreset::FortyStaggered, [0.0, 0.0])])
}

pub(super) use split::three_by_six;

// -------------------------------------------------------------------------- what they share

/// A board with a seat for each key of these starter kits, which are moved by so many units.
fn of_kits(name: &str, kits: &[(KitPreset, [f64; 2])]) -> LayoutFile {
    let mut board = LayoutBuilder::new(name);
    for (preset, by) in kits {
        board.keys_of_kit(preset.kit().keys, *by);
    }
    board.build()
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

/// A winkeyless 7u bottom row through the right Alt (leaving a 1u blocked gap for Win).
fn wkl_bottom_row(board: &mut LayoutBuilder, y: f64) -> SeatRow<'_> {
    let mut row = board.row(0.0, y, R4);
    row.wide(1.5, "Ctrl")
        .gap(1.0)
        .wide(1.5, "Alt")
        .wide(7.0, "Space")
        .wide(1.5, "Alt");
    row
}
