//! What kind of keyboard a layout is, by the shape of it.

use kurbo::Rect;

use crate::layout::model::{Layout, Seat};
use crate::registry::registry;

registry! {
    /// What kind of keyboard a layout is for.
    pub enum Family ("family") {
        /// Five rows, up to 15.3u wide.
        Sixty = "60",
        /// Five rows, up to 17.4u wide.
        SixtyFive = "65",
        /// As wide as a 65, with a function row.
        SeventyFive = "75",
        /// Up to 19.7u wide with at most 93 keys, so without a numpad.
        Tkl = "tkl",
        /// A numpad close to the other keys: up to 21.6u wide.
        NinetySix = "96",
        /// Wider than all others.
        FullSize = "full-size",
        /// A standalone numeric keypad.
        Numpad = "numpad",
        /// Four rows, up to 14.3u wide.
        Forty = "40",
        /// Keys in straight columns: only 1u keys above the last row.
        Ortho = "ortho",
        /// A bottom row in two parts, each with a spacebar.
        Alice = "alice",
        /// A unibody angled columnar ergonomic keyboard.
        Ergo = "ergo",
        /// Two halves.
        Split = "split",
        /// None of these.
        Other = "other",
    }
}

/// How far apart keys of one row can be, in units.
const IN_LINE: f64 = 0.12;

/// The fewest keys of a turned block with letters: three rows of four.
const BLOCK: usize = 12;

/// The kind of keyboard that a layout is for.
///
/// Rows that are shorter than 8u, or than 55 % of a narrow board, do not count: they are arrows or
/// keys of their own.
pub fn family(layout: &Layout, is_split: bool) -> Family {
    if is_split {
        return Family::Split;
    }
    if is_turned_alice(&layout.seats) {
        return Family::Alice;
    }
    // Turned keys have no rows that could be counted.
    if layout.seats.iter().any(|seat| seat.rotation_deg != 0.0) {
        return Family::Other;
    }
    let mut keys: Vec<Rect> = layout.seats.iter().map(|seat| seat.rect).collect();
    keys.sort_by(|a, b| a.y0.total_cmp(&b.y0).then(a.x0.total_cmp(&b.x0)));
    let left = keys.iter().map(|key| key.x0).fold(f64::INFINITY, f64::min);
    let right = keys.iter().map(|key| key.x1).fold(left, f64::max);
    let width = right - left;
    if is_straight_alice(&keys, width) {
        return Family::Alice;
    }

    let mut rows: Vec<Vec<Rect>> = Vec::new();
    for key in keys {
        match rows.last_mut() {
            Some(row) if key.y0 - row[0].y0 < IN_LINE => row.push(key),
            _ => rows.push(vec![key]),
        }
    }
    let least = (width * 0.55).min(8.0);
    rows.retain(|row| row.iter().map(Rect::width).sum::<f64>() >= least);
    let [above @ .., _] = rows.as_slice() else {
        return Family::Other;
    };
    if above.len() < 2 {
        return Family::Other;
    }
    let in_columns = |key: &Rect| {
        let column = key.x0 - left;
        (key.width() - 1.0).abs() < 0.1 && (column - column.round()).abs() < 0.05
    };
    if above.iter().flatten().all(in_columns) {
        return Family::Ortho;
    }
    let has_function_row = rows.len() >= 6 || rows[1][0].y0 - rows[0][0].y0 > 1.1;
    match width {
        _ if rows.len() <= 4 && width <= 14.3 => Family::Forty,
        ..=15.3 => Family::Sixty,
        ..=17.4 if has_function_row => Family::SeventyFive,
        ..=17.4 => Family::SixtyFive,
        ..=19.7 if layout.seats.len() <= 93 => Family::Tkl,
        ..=21.6 => Family::NinetySix,
        _ => Family::FullSize,
    }
}

/// Whether these are the seats of an Alice with its angles: a block of keys that is turned clockwise
/// and one to the right of it that is turned as far the other way, each with a spacebar.
///
/// The thumb keys of a split are fewer, and blocks of straight columns have no key that is so wide.
fn is_turned_alice(seats: &[Seat]) -> bool {
    // Where the middle of the block is that is turned so far, if there is one.
    let block = |degrees: f64| {
        let is_in = |seat: &&Seat| (seat.rotation_deg - degrees).abs() < 0.1;
        let keys: Vec<Rect> = seats.iter().filter(is_in).map(|seat| seat.rect).collect();
        let has_bar = keys.iter().any(|key| (1.9..=3.1).contains(&key.width()));
        let middle = keys.iter().map(|key| key.center().x).sum::<f64>() / keys.len() as f64;
        (keys.len() >= BLOCK && has_bar).then_some(middle)
    };
    let angles = seats.iter().map(|seat| seat.rotation_deg);
    let mut clockwise = angles.filter(|degrees| *degrees > 0.0);
    clockwise.any(|degrees| {
        let blocks = block(degrees).zip(block(-degrees));
        blocks.is_some_and(|(left, right)| left < right)
    })
}

/// Whether these keys are those of an Alice that is drawn straight: in the row of its spacebars there
/// are two, and a gap to the left of the first.
fn is_straight_alice(keys: &[Rect], width: f64) -> bool {
    if !(58..=95).contains(&keys.len()) || !(16.0..=21.5).contains(&width) {
        return false;
    }
    let bars = keys.iter().filter(|key| key.width() >= 1.9);
    let Some(low) = bars.map(|key| key.y0).max_by(f64::total_cmp) else {
        return false;
    };
    let is_in_row = |key: &&Rect| (key.y0 - low).abs() < 0.45 && key.height() < 1.4;
    let mut row: Vec<&Rect> = keys.iter().filter(is_in_row).collect();
    row.sort_by(|a, b| a.x0.total_cmp(&b.x0));
    let bars: Vec<&&Rect> = row.iter().filter(|key| key.width() >= 1.9).collect();
    let [first, second] = bars.as_slice() else {
        return false;
    };
    let is_bar = |key: &Rect| key.width() <= 3.1;
    let to_first = row.iter().take_while(|key| key.x0 <= first.x0);
    let to_first: Vec<&&Rect> = to_first.collect();
    let has_gap = to_first
        .windows(2)
        .any(|pair| pair[1].x0 - pair[0].x1 >= 0.4);
    is_bar(first) && is_bar(second) && has_gap
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::layout::ExampleBoard;
    use crate::profile::ProfileId;

    #[test]
    fn new_example_boards_classify_into_expected_families() {
        let of = |board: ExampleBoard| {
            let layout = Layout::new(&board.layout(), "test.json", ProfileId::Cherry).unwrap();
            family(&layout, false)
        };
        assert_eq!(of(ExampleBoard::SixtyIso), Family::Sixty);
        assert_eq!(of(ExampleBoard::SixtyTsangan), Family::Sixty);
        assert_eq!(of(ExampleBoard::SixtyWkl), Family::Sixty);
        assert_eq!(of(ExampleBoard::SixtyAnsiSplit), Family::Sixty);
        assert_eq!(of(ExampleBoard::SixtyAnsiArrows), Family::Sixty);
        assert_eq!(of(ExampleBoard::SixtyFiveIso), Family::SixtyFive);
        assert_eq!(of(ExampleBoard::SixtyFiveAnsiCompact), Family::SixtyFive);
        assert_eq!(of(ExampleBoard::SixtyFiveTsangan), Family::SixtyFive);
        assert_eq!(of(ExampleBoard::SixtyFiveWkl), Family::SixtyFive);
        assert_eq!(of(ExampleBoard::SeventyFiveIso), Family::SeventyFive);
        assert_eq!(of(ExampleBoard::SeventyFiveCompact), Family::SeventyFive);
        assert_eq!(of(ExampleBoard::SeventyFiveWkl), Family::SeventyFive);
        assert_eq!(of(ExampleBoard::TklIso), Family::Tkl);
        assert_eq!(of(ExampleBoard::TklTsangan), Family::Tkl);
        assert_eq!(of(ExampleBoard::TklWkl), Family::Tkl);
        assert_eq!(of(ExampleBoard::TklF13Ansi), Family::Tkl);
        assert_eq!(of(ExampleBoard::TklF13Wkl), Family::Tkl);
        assert_eq!(of(ExampleBoard::TklF13Iso), Family::Tkl);
        assert_eq!(of(ExampleBoard::Compact1800), Family::NinetySix);
        assert_eq!(of(ExampleBoard::Compact1800Iso), Family::NinetySix);
        assert_eq!(of(ExampleBoard::NinetySixAnsi), Family::NinetySix);
        assert_eq!(of(ExampleBoard::FullIso), Family::FullSize);
        assert_eq!(of(ExampleBoard::Ortho4x12Grid), Family::Ortho);
        assert_eq!(of(ExampleBoard::Ortho5x12), Family::Ortho);
        assert_eq!(of(ExampleBoard::FortySplitSpace), Family::Forty);
        assert_eq!(of(ExampleBoard::AliceSplitBs), Family::Alice);
    }
}
