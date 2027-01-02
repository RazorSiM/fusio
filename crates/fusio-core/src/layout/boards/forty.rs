//! Staggered 40%, sub-40%, 45% and ortholinear example boards.

use super::{ARROWS, LayoutBuilder};
use crate::profile::SculptRow::{R1, R2, R3, R4};
use crate::schema::LayoutFile;

/// Four rows of twelve, in line from front to back.
pub(in crate::layout) fn ortho() -> LayoutFile {
    let mut board = LayoutBuilder::new("Ortho 4x12");
    ortho_4x12_upper(&mut board);
    board
        .row(0.0, 3.0, R4)
        .keys(["Fn", "Ctrl", "Alt", "Win", "Lower"])
        .wide(2.0, "Space")
        .keys(["Raise", "Left", "Down", "Up", "Right"]);
    board.build()
}

/// Four rows of twelve, all 1u keys.
pub(in crate::layout) fn ortho_4x12_grid() -> LayoutFile {
    let mut board = LayoutBuilder::new("Ortho 4x12 Grid");
    ortho_4x12_upper(&mut board);
    board.row(0.0, 3.0, R4).keys([
        "Fn", "Ctrl", "Alt", "Win", "Lower", "Space", "Space", "Raise", "Left", "Down", "Up",
        "Right",
    ]);
    board.build()
}

/// Four rows of twelve with dual 2u spacebars.
pub(in crate::layout) fn ortho_4x12_2x2u() -> LayoutFile {
    let mut board = LayoutBuilder::new("Ortho 4x12 2x2u");
    ortho_4x12_upper(&mut board);
    board
        .row(0.0, 3.0, R4)
        .keys(["Fn", "Ctrl", "Alt", "Lower"])
        .wide(2.0, "Space")
        .wide(2.0, "Space")
        .keys(["Raise"])
        .keys(ARROWS);
    board.build()
}

/// Five rows of twelve, in line from front to back, with a 2u spacebar.
pub(in crate::layout) fn ortho_5x12() -> LayoutFile {
    let mut board = LayoutBuilder::new("Ortho 5x12");
    ortho_5x12_upper(&mut board);
    board
        .row(0.0, 4.0, R4)
        .keys(["Fn", "Ctrl", "Alt", "Win", "Lower"])
        .wide(2.0, "Space")
        .keys(["Raise", "Left", "Down", "Up", "Right"]);
    board.build()
}

/// Five rows of twelve, all 1u keys.
pub(in crate::layout) fn ortho_5x12_grid() -> LayoutFile {
    let mut board = LayoutBuilder::new("Ortho 5x12 Grid");
    ortho_5x12_upper(&mut board);
    board.row(0.0, 4.0, R4).keys([
        "Fn", "Ctrl", "Alt", "Win", "Lower", "Space", "Space", "Raise", "Left", "Down", "Up",
        "Right",
    ]);
    board.build()
}

/// Five rows of fifteen ortholinear keys with a center navigation block.
pub(in crate::layout) fn ortho_5x15() -> LayoutFile {
    let mut board = LayoutBuilder::new("Ortho 5x15");
    board
        .row(0.0, 0.0, R1)
        .keys(["Esc"])
        .keys("12345".chars())
        .keys(["Insert", "Home", "Page Up"])
        .keys("67890".chars())
        .keys(["Backspace"]);
    board
        .row(0.0, 1.0, R2)
        .keys(["Tab"])
        .keys("QWERT".chars())
        .keys(["Delete", "End", "Page Down"])
        .keys("YUIOP[".chars());
    board
        .row(0.0, 2.0, R3)
        .keys(["Caps Lock"])
        .keys("ASDFG".chars())
        .keys(["Home", "Page Down", "End"])
        .keys("HJKL;'".chars());
    board
        .row(0.0, 3.0, R4)
        .keys(["Shift"])
        .keys("ZXCVB".chars())
        .keys(["Delete", "Up", "Page Down"])
        .keys("NM,./".chars())
        .keys(["Enter"]);
    board
        .row(0.0, 4.0, R4)
        .keys(["Ctrl", "Win", "Alt", "Fn", "Lower", "Space"])
        .keys(ARROWS)
        .keys(["Space", "Raise", "Alt", "Win", "Menu", "Ctrl"]);
    board.build()
}

/// Four rows of 12.75u.
pub(in crate::layout) fn forty_staggered() -> LayoutFile {
    let mut board = LayoutBuilder::new("40 staggered");
    forty_staggered_upper(&mut board);
    board
        .row(0.0, 3.0, R4)
        .wide(1.25, "Ctrl")
        .keys(["Win"])
        .wide(1.25, "Alt")
        .wide(6.25, "Space")
        .keys(["Alt", "Fn", "Ctrl"]);
    board.build()
}

/// Four rows of 12.75u with split spacebars.
pub(in crate::layout) fn forty_split_space() -> LayoutFile {
    let mut board = LayoutBuilder::new("40 Split Space");
    forty_staggered_upper(&mut board);
    board
        .row(0.0, 3.0, R4)
        .wide(1.25, "Ctrl")
        .keys(["Win"])
        .wide(1.25, "Alt")
        .wide(2.25, "Space")
        .wide(1.25, "Fn")
        .wide(2.75, "Space")
        .keys(["Alt", "Fn", "Ctrl"]);
    board.build()
}

/// Compact 12u staggered 40% with 2u+2.25u split spacebars and inline arrows.
pub(in crate::layout) fn forty_12u_split() -> LayoutFile {
    let mut board = LayoutBuilder::new("40 12u Split");
    board
        .row(0.0, 0.0, R2)
        .keys(["Esc"])
        .keys("QWERTYUIOP".chars())
        .keys(["Backspace"]);
    board
        .row(0.0, 1.0, R3)
        .wide(1.25, "Tab")
        .keys("ASDFGHJKL".chars())
        .wide(1.75, "Enter");
    board
        .row(0.0, 2.0, R4)
        .wide(1.75, "Shift")
        .keys("ZXCVBNM,.".chars())
        .wide(1.25, "Shift");
    board
        .row(0.0, 3.0, R4)
        .wide(1.25, "Ctrl")
        .keys(["Alt"])
        .wide(2.0, "Space")
        .wide(2.25, "Space")
        .wide(1.5, "Raise")
        .keys(["Left", "Down", "Up", "Right"]);
    board.build()
}

/// Staggered 13u 40% featuring a 3u spacebar alongside a 2u bar.
pub(in crate::layout) fn forty_13u_3u() -> LayoutFile {
    let mut board = LayoutBuilder::new("40 13u 3u");
    board
        .row(0.0, 0.0, R2)
        .wide(1.25, "Tab")
        .keys("QWERTYUIOP".chars())
        .wide(1.75, "Backspace");
    board
        .row(0.0, 1.0, R3)
        .wide(1.25, "Ctrl")
        .keys("ASDFGHJKL;".chars())
        .wide(1.75, "Enter");
    board
        .row(0.0, 2.0, R4)
        .wide(1.75, "Shift")
        .keys("ZXCVBNM,./".chars())
        .wide(1.25, "Shift");
    board
        .row(0.0, 3.0, R4)
        .wide(1.25, "Ctrl")
        .keys(["Win"])
        .wide(1.25, "Alt")
        .wide(2.0, "Space")
        .keys(["Lower"])
        .wide(3.0, "Space")
        .keys(["Raise"])
        .wide(1.25, "Alt")
        .wide(1.25, "Ctrl");
    board.build()
}

/// Staggered 45% (13.75u wide) with dedicated arrows and split spacebars.
pub(in crate::layout) fn forty_five_13u_arrows() -> LayoutFile {
    let mut board = LayoutBuilder::new("45 13u Arrows");
    board
        .row(0.0, 0.0, R2)
        .wide(1.25, "Tab")
        .keys("QWERTYUIOP[".chars())
        .wide(1.5, "Backspace");
    board
        .row(0.0, 1.0, R3)
        .wide(1.25, "Ctrl")
        .keys("ASDFGHJKL;'".chars())
        .wide(1.5, "Enter");
    board
        .row(0.0, 2.0, R4)
        .wide(1.75, "Shift")
        .keys("ZXCVBNM,./".chars())
        .keys(["Up", "Shift"]);
    board
        .row(0.0, 3.0, R4)
        .wide(1.25, "Ctrl")
        .keys(["Win"])
        .wide(1.25, "Alt")
        .wide(2.25, "Space")
        .wide(1.25, "Lower")
        .wide(2.75, "Space")
        .keys(["Fn"])
        .keys(ARROWS);
    board.build()
}

/// Compact 10u staggered sub-40% layout with split spacebars.
pub(in crate::layout) fn thirty_five_10u_staggered() -> LayoutFile {
    let mut board = LayoutBuilder::new("35 10u Staggered");
    board.row(0.0, 0.0, R2).keys("QWERTYUIOP".chars());
    board
        .row(0.25, 1.0, R3)
        .keys("ASDFGHJKL".chars())
        .keys(["Enter"]);
    board
        .row(0.0, 2.0, R4)
        .wide(1.25, "Shift")
        .keys("ZXCVBNM,".chars())
        .keys(["Shift"]);
    board
        .row(0.0, 3.0, R4)
        .wide(1.25, "Ctrl")
        .keys(["Alt"])
        .wide(2.0, "Space")
        .keys(["Lower"])
        .wide(2.75, "Space")
        .keys(["Raise"])
        .wide(1.25, "Ctrl");
    board.build()
}

/// The upper three rows of a 12-column ortholinear 40% board.
fn ortho_4x12_upper(board: &mut LayoutBuilder) {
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
}

/// The upper four rows of a 12-column ortholinear 50% board.
fn ortho_5x12_upper(board: &mut LayoutBuilder) {
    board
        .row(0.0, 0.0, R1)
        .keys(["`"])
        .keys("1234567890".chars())
        .keys(["Backspace"]);
    board
        .row(0.0, 1.0, R2)
        .keys(["Tab"])
        .keys("QWERTYUIOP".chars())
        .keys(["Delete"]);
    board
        .row(0.0, 2.0, R3)
        .keys(["Esc"])
        .keys("ASDFGHJKL;'".chars());
    board
        .row(0.0, 3.0, R4)
        .keys(["Shift"])
        .keys("ZXCVBNM,./".chars())
        .keys(["Enter"]);
}

/// The upper three rows of a staggered 40% board.
fn forty_staggered_upper(board: &mut LayoutBuilder) {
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
}
