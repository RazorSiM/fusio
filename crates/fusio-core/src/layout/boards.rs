//! The example boards, and the builder that lays out a board row by row.
//!
//! There is one for each common shape. All of them are standard layouts: which keys there are and
//! where, and nothing of what a maker puts round them. A board that a starter kit is made for has a
//! seat for each of its keys, in the same places, so that the two cannot drift apart. The Alices
//! have turned keys, whose places are worked out in `alice`.

pub(super) mod alice;
pub(super) mod ergo;
pub(super) mod forty;
pub(super) mod split;

use super::body::Design;
use crate::kit::import::{accepted, accepted_right_of_space};
use crate::profile::CapShape;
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
    bottom_row(&mut board, 4.0)
        .wide(1.25, "Alt")
        .wide(1.25, "Win")
        .wide(1.25, "Menu")
        .wide(1.25, "Ctrl");
    board.build()
}

/// Five rows of 15u, ISO.
pub(super) fn sixty_iso() -> LayoutFile {
    let mut board = LayoutBuilder::new("60 ISO");
    letters_iso(&mut board, 0.0, "Esc", 2.75);
    bottom_row(&mut board, 4.0)
        .wide(1.25, "AltGr")
        .wide(1.25, "Win")
        .wide(1.25, "Menu")
        .wide(1.25, "Ctrl");
    board.build()
}

/// Five rows of 15u with a 7u Tsangan bottom row.
pub(super) fn sixty_tsangan() -> LayoutFile {
    let mut board = LayoutBuilder::new("60 Tsangan");
    letters(&mut board, 0.0, "Esc", 2.75);
    tsangan_bottom_row(&mut board, 4.0);
    board.build()
}

/// Five rows of 15u, winkeyless with a 7u spacebar.
pub(super) fn sixty_wkl() -> LayoutFile {
    let mut board = LayoutBuilder::new("60 WKL");
    letters(&mut board, 0.0, "Esc", 2.75);
    wkl_bottom_row(&mut board, 4.0).gap(1.0).wide(1.5, "Ctrl");
    board.build()
}

/// Five rows of 15u, ISO with a 7u Tsangan bottom row.
pub(super) fn sixty_iso_tsangan() -> LayoutFile {
    let mut board = LayoutBuilder::new("60 ISO Tsangan");
    letters_iso(&mut board, 0.0, "Esc", 2.75);
    board
        .row(0.0, 4.0, R4)
        .wide(1.5, "Ctrl")
        .keys(["Win"])
        .wide(1.5, "Alt")
        .wide(7.0, "Space")
        .wide(1.5, "AltGr")
        .keys(["Win"])
        .wide(1.5, "Ctrl");
    board.build()
}

/// Five rows of 15u with a 2u left Shift, 1u right Shift and dedicated arrows.
pub(super) fn sixty_2u_shift() -> LayoutFile {
    let mut board = LayoutBuilder::new("60 2u Shift");
    board
        .row(0.0, 0.0, R1)
        .keys(["Esc"])
        .keys(DIGITS.chars())
        .wide(2.0, "Backspace");
    board
        .row(0.0, 1.0, R2)
        .wide(1.5, "Tab")
        .keys("QWERTYUIOP[]".chars())
        .wide(1.5, "\\");
    board
        .row(0.0, 2.0, R3)
        .wide(1.75, "Caps Lock")
        .keys("ASDFGHJKL;'".chars())
        .wide(2.25, "Enter");
    board
        .row(0.0, 3.0, R4)
        .wide(2.0, "Shift")
        .keys("ZXCVBNM,./".chars())
        .keys(["Shift", "Up", "Delete"]);
    bottom_row(&mut board, 4.0).keys(["Alt", "Fn"]).keys(ARROWS);
    board.build()
}

/// Five rows of 15u with 2.25u/1.25u/2.75u split spacebars.
pub(super) fn sixty_split_space() -> LayoutFile {
    let mut board = LayoutBuilder::new("60 Split Space");
    letters(&mut board, 0.0, "Esc", 2.75);
    board
        .row(0.0, 4.0, R4)
        .wide(1.25, "Ctrl")
        .wide(1.25, "Win")
        .wide(1.25, "Alt")
        .wide(2.25, "Space")
        .wide(1.25, "Fn")
        .wide(2.75, "Space")
        .wide(1.25, "Alt")
        .wide(1.25, "Win")
        .wide(1.25, "Menu")
        .wide(1.25, "Ctrl");
    board.build()
}

/// Five rows of 15u with a 7u Tsangan bottom row split into 3u + 1u + 3u.
pub(in crate::layout) fn sixty_split_7u() -> LayoutFile {
    let mut board = LayoutBuilder::new("60 Split 7u");
    letters(&mut board, 0.0, "Esc", 2.75);
    board
        .row(0.0, 4.0, R4)
        .wide(1.5, "Ctrl")
        .keys(["Win"])
        .wide(1.5, "Alt")
        .wide(3.0, "Space")
        .keys(["Fn"])
        .wide(3.0, "Space")
        .wide(1.5, "Alt")
        .keys(["Win"])
        .wide(1.5, "Ctrl");
    board.build()
}

/// Five rows of 15u with split backspace and split right shift.
pub(super) fn sixty_ansi_split() -> LayoutFile {
    let mut board = LayoutBuilder::new("60 ANSI Split");
    board
        .row(0.0, 0.0, R1)
        .keys(["Esc"])
        .keys(DIGITS.chars())
        .keys(["Backspace", "Delete"]);
    board
        .row(0.0, 1.0, R2)
        .wide(1.5, "Tab")
        .keys("QWERTYUIOP[]".chars())
        .wide(1.5, "\\");
    board
        .row(0.0, 2.0, R3)
        .wide(1.75, "Caps Lock")
        .keys("ASDFGHJKL;'".chars())
        .wide(2.25, "Enter");
    board
        .row(0.0, 3.0, R4)
        .wide(2.25, "Shift")
        .keys("ZXCVBNM,./".chars())
        .wide(1.75, "Shift")
        .keys(["Fn"]);
    bottom_row(&mut board, 4.0)
        .wide(1.25, "Alt")
        .wide(1.25, "Win")
        .wide(1.25, "Menu")
        .wide(1.25, "Ctrl");
    board.build()
}

/// Five rows of 15u with dedicated arrows and a 1.75u right shift.
pub(super) fn sixty_ansi_arrows() -> LayoutFile {
    let mut board = LayoutBuilder::new("60 ANSI Arrows");
    board
        .row(0.0, 0.0, R1)
        .keys(["Esc"])
        .keys(DIGITS.chars())
        .wide(2.0, "Backspace");
    board
        .row(0.0, 1.0, R2)
        .wide(1.5, "Tab")
        .keys("QWERTYUIOP[]".chars())
        .wide(1.5, "\\");
    board
        .row(0.0, 2.0, R3)
        .wide(1.75, "Caps Lock")
        .keys("ASDFGHJKL;'".chars())
        .wide(2.25, "Enter");
    board
        .row(0.0, 3.0, R4)
        .wide(2.25, "Shift")
        .keys("ZXCVBNM,.".chars())
        .wide(1.75, "Shift")
        .keys(["Up", "/"]);
    bottom_row(&mut board, 4.0).keys(["Alt", "Fn"]).keys(ARROWS);
    board.build()
}

/// Five rows of 16u, with a gap before the arrows.
pub(super) fn sixty_five() -> LayoutFile {
    let mut board = LayoutBuilder::new("65 ANSI");
    sixty_five_upper(&mut board);
    bottom_row(&mut board, 4.0)
        .wide(1.25, "Alt")
        .wide(1.25, "Fn")
        .gap(0.5)
        .keys(ARROWS);
    board.build()
}

/// Five rows of 16u, ISO, with a gap before the arrows.
pub(super) fn sixty_five_iso() -> LayoutFile {
    let mut board = LayoutBuilder::new("65 ISO");
    letters_iso(&mut board, 0.0, "Esc", 1.75);
    board.row(15.0, 0.0, R1).keys(["Delete"]);
    board.row(15.0, 1.0, R2).keys(["Page Up"]);
    board.row(15.0, 2.0, R3).keys(["Page Down"]);
    board.row(14.0, 3.0, R4).keys(["Up", "End"]);
    bottom_row(&mut board, 4.0)
        .wide(1.25, "AltGr")
        .wide(1.25, "Fn")
        .gap(0.5)
        .keys(ARROWS);
    board.build()
}

/// Five rows of 16u without a gap before the arrows.
pub(super) fn sixty_five_ansi_compact() -> LayoutFile {
    let mut board = LayoutBuilder::new("65 ANSI Compact");
    sixty_five_upper(&mut board);
    bottom_row(&mut board, 4.0)
        .keys(["Alt", "Fn", "Ctrl"])
        .keys(ARROWS);
    board.build()
}

/// Five rows of 16u with a 7u Tsangan bottom row and a gap before the arrows.
pub(super) fn sixty_five_tsangan() -> LayoutFile {
    let mut board = LayoutBuilder::new("65 Tsangan");
    sixty_five_upper(&mut board);
    board
        .row(0.0, 4.0, R4)
        .wide(1.5, "Ctrl")
        .keys(["Win"])
        .wide(1.5, "Alt")
        .wide(7.0, "Space")
        .wide(1.5, "Alt")
        .gap(0.5)
        .keys(ARROWS);
    board.build()
}

/// Five rows of 16u, winkeyless with a 7u spacebar and a gap before the arrows.
pub(super) fn sixty_five_wkl() -> LayoutFile {
    let mut board = LayoutBuilder::new("65 WKL");
    sixty_five_upper(&mut board);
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

/// Five rows of 16u with split backspace and stepped Caps Lock.
pub(super) fn sixty_five_split_bs() -> LayoutFile {
    let mut board = LayoutBuilder::new("65 Split BS");
    board
        .row(0.0, 0.0, R1)
        .keys(["Esc"])
        .keys(DIGITS.chars())
        .keys(["Backspace", "\\", "Delete"]);
    board
        .row(0.0, 1.0, R2)
        .wide(1.5, "Tab")
        .keys("QWERTYUIOP[]".chars())
        .wide(1.5, "\\")
        .keys(["Page Up"]);
    board
        .row(0.0, 2.0, R3)
        .add("Caps Lock", |seat| {
            seat.w = 1.75;
            seat.shape = Some(CapShape::Stepped);
        })
        .keys("ASDFGHJKL;'".chars())
        .wide(2.25, "Enter")
        .keys(["Page Down"]);
    board
        .row(0.0, 3.0, R4)
        .wide(2.25, "Shift")
        .keys("ZXCVBNM,./".chars())
        .wide(1.75, "Shift")
        .keys(["Up", "End"]);
    bottom_row(&mut board, 4.0)
        .wide(1.25, "Alt")
        .wide(1.25, "Fn")
        .gap(0.5)
        .keys(ARROWS);
    board.build()
}

/// 65% ANSI with a 2x5 left XT function column (F1-F10).
pub(super) fn sixty_five_xt() -> LayoutFile {
    let mut board = LayoutBuilder::new("65 XT");
    board.row(0.0, 0.0, R1).keys(["F1", "F2"]);
    board.row(0.0, 1.0, R2).keys(["F3", "F4"]);
    board.row(0.0, 2.0, R3).keys(["F5", "F6"]);
    board.row(0.0, 3.0, R4).keys(["F7", "F8"]);
    board.row(0.0, 4.0, R4).keys(["F9", "F10"]);
    let base = sixty_five();
    let mut built = board.build();
    for mut seat in base.seats {
        seat.x += 2.25;
        built.seats.push(seat);
    }
    built
}

/// Six rows, ISO. The arrows and the keys at the right stand by themselves.
pub(super) fn seventy_five_iso() -> LayoutFile {
    let mut board = LayoutBuilder::new("75 ISO");
    seventy_five_upper_with(&mut board, true);
    bottom_row(&mut board, 5.25).keys(["AltGr", "Fn", "Ctrl"]);
    board.build()
}

/// Six rows without gaps, ANSI.
pub(super) fn seventy_five_compact() -> LayoutFile {
    let mut board = LayoutBuilder::new("75 Compact");
    board
        .row(0.0, 0.0, R1)
        .keys(["Esc"])
        .keys([
            "F1", "F2", "F3", "F4", "F5", "F6", "F7", "F8", "F9", "F10", "F11", "F12",
        ])
        .keys(["Print Screen", "Pause", "Delete"]);
    letters(&mut board, 1.0, "`", 1.75);
    board.row(15.0, 1.0, R1).keys(["Home"]);
    board.row(15.0, 2.0, R2).keys(["Page Up"]);
    board.row(15.0, 3.0, R3).keys(["Page Down"]);
    board.row(14.0, 4.0, R4).keys(["Up", "End"]);
    bottom_row(&mut board, 5.0)
        .keys(["Alt", "Fn", "Ctrl"])
        .keys(ARROWS);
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
    seventy_five_upper_with(board, false);
}

fn seventy_five_upper_with(board: &mut LayoutBuilder, iso: bool) {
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
    if iso {
        letters_iso(board, 1.25, "`", 1.75);
    } else {
        letters(board, 1.25, "`", 1.75);
    }
    board.row(15.5, 1.25, R1).keys(["Home"]);
    board.row(15.5, 2.25, R2).keys(["Page Up"]);
    board.row(15.5, 3.25, R3).keys(["Page Down"]);
    board.row(15.5, 4.25, R4).keys(["End"]);
    board.row(14.25, 4.5, R4).keys(["Up"]);
    board.row(13.25, 5.5, R4).keys(ARROWS);
}

/// Six rows, with the navigation keys at the right.
pub(super) fn tenkeyless() -> LayoutFile {
    let mut board = LayoutBuilder::new("TKL ANSI");
    tkl_rows(&mut board, false, true, true);
    board.build()
}

/// Six rows, ISO, with the navigation keys at the right.
pub(super) fn tenkeyless_iso() -> LayoutFile {
    let mut board = LayoutBuilder::new("TKL ISO");
    tkl_rows(&mut board, true, true, true);
    board.build()
}

/// Six rows, ANSI, with a 7u Tsangan bottom row and the navigation keys at the right.
pub(super) fn tenkeyless_tsangan() -> LayoutFile {
    let mut board = LayoutBuilder::new("TKL Tsangan");
    tkl_rows(&mut board, false, true, false);
    tsangan_bottom_row(&mut board, 5.25).gap(0.25).keys(ARROWS);
    board.build()
}

/// Six rows, winkeyless with a 7u spacebar and the navigation keys at the right.
pub(super) fn tenkeyless_wkl() -> LayoutFile {
    let mut board = LayoutBuilder::new("TKL WKL");
    tkl_rows(&mut board, false, true, false);
    wkl_bottom_row(&mut board, 5.25)
        .gap(1.0)
        .wide(1.5, "Ctrl")
        .gap(0.25)
        .keys(ARROWS);
    board.build()
}

/// Six rows with F13, ANSI.
pub(super) fn tkl_f13_ansi() -> LayoutFile {
    let mut board = LayoutBuilder::new("TKL F13 ANSI");
    tkl_f13_row(&mut board);
    tkl_rows(&mut board, false, false, true);
    board.build()
}

/// Six rows with F13, winkeyless with a 7u spacebar.
pub(super) fn tkl_f13_wkl() -> LayoutFile {
    let mut board = LayoutBuilder::new("TKL F13 WKL");
    tkl_f13_row(&mut board);
    tkl_rows(&mut board, false, false, false);
    wkl_bottom_row(&mut board, 5.25)
        .gap(1.0)
        .wide(1.5, "Ctrl")
        .gap(0.25)
        .keys(ARROWS);
    board.build()
}

/// Six rows with F13, ISO.
pub(super) fn tkl_f13_iso() -> LayoutFile {
    let mut board = LayoutBuilder::new("TKL F13 ISO");
    tkl_f13_row(&mut board);
    tkl_rows(&mut board, true, false, true);
    board.build()
}

fn tkl_f13_row(board: &mut LayoutBuilder) {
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
        .keys(["F13"])
        .gap(0.25)
        .keys(["Print Screen", "Scroll Lock", "Pause"]);
}

/// Compact 1800 layout with a numpad and dropped arrow cluster.
pub(super) fn compact_1800() -> LayoutFile {
    compact_1800_with("1800 ANSI", false)
}

/// Compact 1800 layout, ISO, with a numpad and dropped arrow cluster.
pub(super) fn compact_1800_iso() -> LayoutFile {
    compact_1800_with("1800 ISO", true)
}

/// Five rows, F-rowless tenkeyless ANSI.
pub(super) fn tkl_frl() -> LayoutFile {
    let mut board = LayoutBuilder::new("TKL FRL");
    letters(&mut board, 0.0, "Esc", 2.75);
    board
        .row(15.25, 0.0, R1)
        .keys(["Insert", "Home", "Page Up"]);
    board
        .row(15.25, 1.0, R2)
        .keys(["Delete", "End", "Page Down"]);
    board.row(16.25, 3.0, R4).keys(["Up"]);
    bottom_row(&mut board, 4.0)
        .wide(1.25, "Alt")
        .wide(1.25, "Win")
        .wide(1.25, "Menu")
        .wide(1.25, "Ctrl")
        .gap(0.25)
        .keys(ARROWS);
    board.build()
}

fn compact_1800_with(name: &str, iso: bool) -> LayoutFile {
    let mut board = LayoutBuilder::new(name);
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
    if iso {
        letters_iso(&mut board, 1.25, "`", 1.75);
    } else {
        letters(&mut board, 1.25, "`", 1.75);
    }
    bottom_row(&mut board, 5.25).keys([if iso { "AltGr" } else { "Alt" }, "Fn", "Ctrl"]);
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

/// Compact 1800 layout with the numpad on the left side (southpaw).
pub(super) fn compact_1800_southpaw() -> LayoutFile {
    let mut board = LayoutBuilder::new("1800 Southpaw");
    board
        .row(0.0, 0.0, R1)
        .keys(["Insert", "Home", "Page Up", "Delete"]);
    numpad_seats(&mut board, [0.0, 1.25]);
    board
        .row(4.5, 0.0, R1)
        .keys(["Esc"])
        .gap(0.5)
        .keys(["F1", "F2", "F3", "F4"])
        .gap(0.25)
        .keys(["F5", "F6", "F7", "F8"])
        .gap(0.25)
        .keys(["F9", "F10", "F11", "F12"]);
    let mut main = LayoutBuilder::new("1800 Southpaw");
    letters(&mut main, 1.25, "`", 1.75);
    bottom_row(&mut main, 5.25).keys(["Alt", "Fn", "Ctrl"]);
    let mut built = board.build();
    for mut seat in main.build().seats {
        seat.x += 4.5;
        built.seats.push(seat);
    }
    let mut arrows = LayoutBuilder::new("1800 Southpaw");
    arrows.row(18.75, 4.5, R4).keys(["Up"]);
    arrows.row(17.75, 5.5, R4).keys(ARROWS);
    built.seats.extend(arrows.build().seats);
    built
}

/// Standalone 17-key numpad (2u 0, 1x2u + and Enter).
pub(super) fn numpad() -> LayoutFile {
    let mut board = LayoutBuilder::new("Numpad");
    numpad_seats(&mut board, [0.0, 0.0]);
    board.build()
}

/// Compact 96% layout with a numpad and no gaps, ANSI.
pub(super) fn ninety_six_ansi() -> LayoutFile {
    let mut board = LayoutBuilder::new("96 ANSI");
    board
        .row(0.0, 0.0, R1)
        .keys(["Esc"])
        .keys([
            "F1", "F2", "F3", "F4", "F5", "F6", "F7", "F8", "F9", "F10", "F11", "F12",
        ])
        .keys([
            "Print Screen",
            "Scroll Lock",
            "Delete",
            "Insert",
            "Home",
            "Page Up",
        ]);
    letters(&mut board, 1.0, "`", 1.75);
    board.row(14.0, 4.0, R4).keys(["Up"]);
    board
        .row(15.0, 1.0, R1)
        .keys(["Num Lock", "Num /", "Num *", "Num -"]);
    board
        .row(15.0, 2.0, R2)
        .keys(["Num 7", "Num 8", "Num 9"])
        .add("Num +", |seat| (seat.h, seat.row) = (2.0, R3));
    board.row(15.0, 3.0, R3).keys(["Num 4", "Num 5", "Num 6"]);
    board
        .row(15.0, 4.0, R4)
        .keys(["Num 1", "Num 2", "Num 3"])
        .add("Num Enter", |seat| seat.h = 2.0);
    bottom_row(&mut board, 5.0)
        .keys(["Alt", "Fn", "Ctrl"])
        .keys(ARROWS)
        .keys(["Num 0", "Num ."]);
    board.build()
}

/// The same with a numpad.
pub(super) fn full() -> LayoutFile {
    let mut board = LayoutBuilder::new("Full ANSI");
    tkl_rows(&mut board, false, true, true);
    numpad_seats(&mut board, [18.5, 1.25]);
    board.build()
}

/// Full size, ISO, with a numpad.
pub(super) fn full_iso() -> LayoutFile {
    let mut board = LayoutBuilder::new("Full ISO");
    tkl_rows(&mut board, true, true, true);
    numpad_seats(&mut board, [18.5, 1.25]);
    board.build()
}

// -------------------------------------------------------------------------- what they share

/// The first four rows of a 65% board, with the right column.
fn sixty_five_upper(board: &mut LayoutBuilder) {
    board
        .row(0.0, 0.0, R1)
        .keys(["Esc"])
        .keys(DIGITS.chars())
        .wide(2.0, "Backspace")
        .keys(["Delete"]);
    board
        .row(0.0, 1.0, R2)
        .wide(1.5, "Tab")
        .keys("QWERTYUIOP[]".chars())
        .wide(1.5, "\\")
        .keys(["Page Up"]);
    board
        .row(0.0, 2.0, R3)
        .wide(1.75, "Caps Lock")
        .keys("ASDFGHJKL;'".chars())
        .wide(2.25, "Enter")
        .keys(["Page Down"]);
    board
        .row(0.0, 3.0, R4)
        .wide(2.25, "Shift")
        .keys("ZXCVBNM,./".chars())
        .wide(1.75, "Shift")
        .keys(["Up", "End"]);
}

/// The rows of a tenkeyless board, optionally without the function row or bottom row.
fn tkl_rows(board: &mut LayoutBuilder, iso: bool, include_f_row: bool, include_bottom: bool) {
    if include_f_row {
        board
            .row(0.0, 0.0, R1)
            .keys(["Esc"])
            .gap(1.0)
            .keys(["F1", "F2", "F3", "F4"])
            .gap(0.5)
            .keys(["F5", "F6", "F7", "F8"])
            .gap(0.5)
            .keys(["F9", "F10", "F11", "F12"])
            .gap(0.25)
            .keys(["Print Screen", "Scroll Lock", "Pause"]);
    }
    if iso {
        letters_iso(board, 1.25, "`", 2.75);
    } else {
        letters(board, 1.25, "`", 2.75);
    }
    board
        .row(15.25, 1.25, R1)
        .keys(["Insert", "Home", "Page Up"]);
    board
        .row(15.25, 2.25, R2)
        .keys(["Delete", "End", "Page Down"]);
    board.row(16.25, 4.25, R4).keys(["Up"]);
    if include_bottom {
        bottom_row(board, 5.25)
            .wide(1.25, if iso { "AltGr" } else { "Alt" })
            .wide(1.25, "Win")
            .wide(1.25, "Menu")
            .wide(1.25, "Ctrl")
            .gap(0.25)
            .keys(ARROWS);
    }
}

/// The 17 seats of a standard numpad (2u 0), placed at `[ox, oy]`.
fn numpad_seats(board: &mut LayoutBuilder, [ox, oy]: [f64; 2]) {
    board
        .row(ox, oy, R1)
        .keys(["Num Lock", "Num /", "Num *", "Num -"]);
    board
        .row(ox, oy + 1.0, R2)
        .keys(["Num 7", "Num 8", "Num 9"])
        .add("Num +", |seat| (seat.h, seat.row) = (2.0, R3));
    board
        .row(ox, oy + 2.0, R3)
        .keys(["Num 4", "Num 5", "Num 6"]);
    board
        .row(ox, oy + 3.0, R4)
        .keys(["Num 1", "Num 2", "Num 3"])
        .add("Num Enter", |seat| seat.h = 2.0);
    board
        .row(ox, oy + 4.0, R4)
        .wide(2.0, "Num 0")
        .keys(["Num ."]);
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

/// The number row and the three rows of letters, ISO, from their first key on. The right Shift has
/// this width.
fn letters_iso(board: &mut LayoutBuilder, y: f64, first: &str, right_shift: f64) {
    board
        .row(0.0, y, R1)
        .keys([first])
        .keys(DIGITS.chars())
        .wide(2.0, "Backspace");
    board
        .row(0.0, y + 1.0, R2)
        .wide(1.5, "Tab")
        .keys("QWERTYUIOP[]".chars())
        .add("Enter", |seat| {
            (seat.w, seat.h, seat.row) = (1.5, 2.0, R3);
            seat.shape = Some(CapShape::Iso);
        });
    board
        .row(0.0, y + 2.0, R3)
        .wide(1.75, "Caps Lock")
        .keys("ASDFGHJKL;'".chars())
        .keys(["ISO #"]);
    board
        .row(0.0, y + 3.0, R4)
        .wide(1.25, "Shift")
        .keys(["ISO \\"])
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

/// A 7u Tsangan bottom row.
fn tsangan_bottom_row(board: &mut LayoutBuilder, y: f64) -> SeatRow<'_> {
    let mut row = board.row(0.0, y, R4);
    row.wide(1.5, "Ctrl")
        .keys(["Win"])
        .wide(1.5, "Alt")
        .wide(7.0, "Space")
        .wide(1.5, "Alt")
        .keys(["Win"])
        .wide(1.5, "Ctrl");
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
