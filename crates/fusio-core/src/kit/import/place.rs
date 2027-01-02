//! What the place of a key says about it: its sculpt row, its legend if that is not known, and
//! whether it is on a numpad, beside an ISO Shift, a spacebar or right of one.

use kurbo::{Point, Rect, Size};

use super::{Key, Turn};
use crate::profile::CapShape;
use crate::profile::SculptRow::{self, R1, R2, R3, R4};

/// How far places can be apart that are in line, in units.
const IN_LINE: f64 = 0.1;

/// The middle of a key's lower row: that is the row a key two rows high is sculpted for.
fn middle(key: &Key) -> Point {
    Point::new(key.rect.center().x, key.rect.y1 - 0.5)
}

// --------------------------------------------------------------------------------------- rows

/// A home row, or a column's part of one where columns are staggered.
#[derive(Debug, Clone, PartialEq)]
struct Home {
    turn: Turn,
    y: f64,
    left: f64,
    right: f64,
}

impl Home {
    /// How far a place is beside it and below it, as it lies.
    fn distance(&self, turn: Turn, at: Point) -> (f64, f64) {
        let at = if turn == self.turn {
            at
        } else {
            self.turn.affine().inverse() * (turn.affine() * at)
        };
        let beside = (self.left - at.x).max(at.x - self.right).max(0.0);
        (beside, at.y - self.y)
    }
}

/// The sculpt rows of keys that have these legends, by where they are.
///
/// Three rows of letters are R2, R3 and R4 whatever the letters are. All above them is R1 and all
/// below R4. A board without them is counted from its bottom row up: R4, R4, R3, R2, then R1.
pub fn rows(keys: &[(&Key, &str)]) -> Vec<SculptRow> {
    let homes = homes(keys);
    let from_bottom = if homes.is_empty() {
        count_from_bottom(keys)
    } else {
        Vec::new()
    };
    let from_home = |(key, _): &(&Key, &str)| {
        let distances = homes
            .iter()
            .map(|home| home.distance(key.turn, middle(key)));
        // Keys that are turned like it go first: they are on the same part of the board.
        let nearest = homes.iter().zip(distances).min_by(|(a, x), (b, y)| {
            let other = |home: &Home| home.turn != key.turn;
            let by_turn = other(a).cmp(&other(b));
            by_turn
                .then(x.0.total_cmp(&y.0))
                .then(x.1.abs().total_cmp(&y.1.abs()))
        });
        nearest.map(|(_, (_, below))| match below {
            below if below < -1.5 => R1,
            below if below < -0.5 => R2,
            below if below <= 0.5 => R3,
            _ => R4,
        })
    };
    let keys = keys.iter().enumerate();
    keys.map(|(index, key)| from_home(key).unwrap_or_else(|| from_bottom[index]))
        .collect()
}

/// The home rows of a board, one for each part of it that is turned by itself.
fn homes(keys: &[(&Key, &str)]) -> Vec<Home> {
    let mut parts: Vec<(Turn, Vec<Point>)> = Vec::new();
    for (key, legend) in keys {
        if !is_in_letter_rows(legend) {
            continue;
        }
        let at = middle(key);
        match parts.iter_mut().find(|(turn, _)| *turn == key.turn) {
            Some((_, places)) => places.push(at),
            None => parts.push((key.turn, vec![at])),
        }
    }
    parts
        .into_iter()
        .flat_map(|(turn, places)| {
            if let [_, home, _] = in_line(&places, |at| at.y).as_slice() {
                return vec![home_of(turn, home)];
            }
            // Staggered columns: each has a home key of its own.
            let columns = in_line(&places, |at| at.x);
            let homes = columns.into_iter().filter_map(|mut column| {
                column.sort_by(|a, b| a.y.total_cmp(&b.y));
                let [_, home, _] = column.as_slice() else {
                    return None;
                };
                Some(home_of(turn, &[*home]))
            });
            homes.collect()
        })
        .collect()
}

fn home_of(turn: Turn, places: &[Point]) -> Home {
    let xs = places.iter().map(|at| at.x);
    Home {
        turn,
        y: places[0].y,
        left: xs.clone().fold(f64::INFINITY, f64::min),
        right: xs.fold(f64::NEG_INFINITY, f64::max),
    }
}

/// Whether a key is in the three rows of letters on most layouts: a letter, or one of the signs that
/// some layouts have between them.
fn is_in_letter_rows(legend: &str) -> bool {
    matches!(
        legend.as_bytes(),
        [b'A'..=b'Z' | b';' | b'\'' | b',' | b'.' | b'/']
    )
}

/// Places in groups that share one coordinate, in its order.
fn in_line(places: &[Point], along: impl Fn(&Point) -> f64) -> Vec<Vec<Point>> {
    let mut places = places.to_vec();
    places.sort_by(|a, b| along(a).total_cmp(&along(b)));
    let groups = places.chunk_by(|a, b| along(b) - along(a) < IN_LINE);
    groups.map(<[Point]>::to_vec).collect()
}

fn count_from_bottom(keys: &[(&Key, &str)]) -> Vec<SculptRow> {
    let heights: Vec<f64> = keys
        .iter()
        .map(|(key, _)| (key.turn.affine() * middle(key)).y)
        .collect();
    let mut order: Vec<usize> = (0..keys.len()).collect();
    order.sort_by(|&a, &b| heights[b].total_cmp(&heights[a]));
    let mut rows = vec![R1; keys.len()];
    let mut line = 0;
    let mut start = order.first().map_or(0.0, |&lowest| heights[lowest]);
    for index in order {
        if start - heights[index] > 0.5 {
            line += 1;
            start = heights[index];
        }
        rows[index] = [R4, R4, R3, R2].get(line).copied().unwrap_or(R1);
    }
    rows
}

// ------------------------------------------------------------------------------------- legends

/// Where a numpad is: how it is turned, and the middle of its 5.
struct Numpad {
    turn: Turn,
    five: Point,
}

impl Numpad {
    /// Whether a place is on it. It has three columns of digits and one of signs (on the right for
    /// standard numpads, or on the left for southpaw), a row above the digits, which can have a gap
    /// under it, and one below them.
    fn has(&self, turn: Turn, at: Point) -> bool {
        let Point { x, y } = self.five;
        turn == self.turn && Rect::new(x - 2.6, y - 2.4, x + 2.6, y + 2.4).contains(at)
    }
}

/// The legends of these keys, by where the keys are: digits, signs and Enter are the numpad's on a
/// numpad.
pub fn on_numpads(keys: &[(&Key, &str)]) -> Vec<Option<String>> {
    let numpads = numpads(keys);
    let on_one = |(key, legend): &(&Key, &str)| {
        let is_on = |pad: &Numpad| pad.has(key.turn, middle(key));
        let has = matches!(
            legend.as_bytes(),
            [b'0'..=b'9' | b'.' | b',' | b'/' | b'-' | b'=']
        ) || *legend == "Enter";
        (has && numpads.iter().any(is_on)).then(|| format!("Num {legend}"))
    };
    keys.iter().map(on_one).collect()
}

/// Where a 5 is between 4 and 6, and between 8 and 2 whichever is above. On the number row it is
/// not.
fn numpads(keys: &[(&Key, &str)]) -> Vec<Numpad> {
    let digits: Vec<(&Key, &str)> = keys
        .iter()
        .map(|(key, legend)| (*key, legend.strip_prefix("Num ").unwrap_or(legend)))
        .filter(|(_, legend)| matches!(legend.as_bytes(), [b'1'..=b'9']))
        .collect();
    let fives = digits.iter().filter(|(_, digit)| *digit == "5");
    let numpad = |(five, _): &(&Key, &str)| {
        let beside = |x: f64, y: f64| {
            let at = middle(five) + (x, y);
            let there = digits.iter().filter(|(key, _)| key.turn == five.turn);
            let mut there = there.filter(|(key, _)| (middle(key) - at).hypot() < IN_LINE);
            there.next().map_or("", |(_, digit)| *digit)
        };
        let is_one = beside(-1.0, 0.0) == "4"
            && beside(1.0, 0.0) == "6"
            && matches!(
                (beside(0.0, -1.0), beside(0.0, 1.0)),
                ("8", "2") | ("2", "8")
            );
        is_one.then(|| Numpad {
            turn: five.turn,
            five: middle(five),
        })
    };
    fives.filter_map(numpad).collect()
}

/// What the keys print whose form and place leave no doubt about it, whatever their legends are: an
/// ISO Enter, a 2.25u Enter right after the `'`, a 2u Backspace right after the `=`, and the two tall
/// keys right of a numpad's digits.
pub fn without_doubt(keys: &[(&Key, &str)]) -> Vec<Option<&'static str>> {
    let numpads = numpads(keys);
    let is_after = |key: &Key, sign: &str| {
        let start = Point::new(key.rect.x0, middle(key).y);
        keys.iter().any(|(other, legend)| {
            let end = Point::new(other.rect.x1, middle(other).y);
            *legend == sign && other.turn == key.turn && (end - start).hypot() < IN_LINE
        })
    };
    let legend = |(key, _): &(&Key, &str)| {
        let is_size =
            |w: f64, h: f64| (key.rect.size() - Size::new(w, h)).to_vec2().hypot() < IN_LINE;
        let is_ansi_enter = is_size(2.25, 1.0) && is_after(key, "'");
        if key.shape == CapShape::Iso || is_ansi_enter {
            Some("Enter")
        } else if is_size(2.0, 1.0) && is_after(key, "=") {
            Some("Backspace")
        } else if is_size(1.0, 2.0) {
            numpads.iter().find_map(|pad| {
                let is_at = |x: f64, y: f64| {
                    pad.turn == key.turn && (middle(key) - (pad.five + (x, y))).hypot() < IN_LINE
                };
                match () {
                    () if is_at(2.0, 0.0) => Some("Num +"),
                    () if is_at(2.0, 2.0) => Some("Num Enter"),
                    () => None,
                }
            })
        } else {
            None
        }
    };
    keys.iter().map(legend).collect()
}

/// Whether the key at `index` is right before a letter in its row. Only ISO's extra key is that has
/// a backslash.
pub fn is_before_letter(keys: &[(&Key, &str)], index: usize) -> bool {
    let (key, _) = keys[index];
    let next = Point::new(key.rect.x1, middle(key).y);
    keys.iter().any(|(other, legend)| {
        let start = Point::new(other.rect.x0, middle(other).y);
        other.turn == key.turn
            && (start - next).hypot() < IN_LINE
            && matches!(legend.as_bytes(), [b'A'..=b'Z'])
    })
}

/// Whether the key at `index` is immediately left of an ISO Enter's lower leg.
pub fn is_before_iso_enter(keys: &[(&Key, &str)], index: usize) -> bool {
    let (key, _) = keys[index];
    let next = Point::new(key.rect.x1, middle(key).y);
    keys.iter().any(|(other, _)| {
        let lower_left = Point::new(other.rect.x0 + 0.25, other.rect.y1 - 0.5);
        other.shape == CapShape::Iso
            && other.turn == key.turn
            && (lower_left - next).hypot() < IN_LINE
    })
}

/// Whether a key without labels is long enough for a spacebar, where it is.
pub fn is_spacebar(keys: &[(&Key, &str)], index: usize) -> bool {
    /// No other key is as long.
    const LONG: f64 = 3.0;
    /// In the bottom row of a labelled board, neither is any other without a label.
    const SHORT: f64 = 2.0;
    let (key, _) = keys[index];
    if key.rect.height() > 1.0 + IN_LINE || key.rect.width() < SHORT {
        return false;
    }
    let part = || keys.iter().filter(|(other, _)| other.turn == key.turn);
    let is_lowest = part().all(|(other, _)| other.rect.y1 < key.rect.y1 + 0.5);
    let is_labelled = part().any(|(_, legend)| *legend != "Blank");
    key.rect.width() >= LONG || (is_lowest && is_labelled)
}

/// Whether the key at `index` is right of a spacebar and in its row, which can be bent or have steps
/// of less than a key.
pub fn is_right_of_space(keys: &[(&Key, &str)], index: usize) -> bool {
    let (key, _) = keys[index];
    let mut spaces = keys.iter().filter(|(_, legend)| *legend == "Space");
    spaces.any(|(space, _)| {
        // Keys that are turned alike are in line as they were before.
        let [from, to] = if space.turn == key.turn {
            [middle(space), middle(key)]
        } else {
            [*space, key].map(|key| key.turn.affine() * middle(key))
        };
        to.x > from.x && (to.y - from.y).abs() < 1.0 - IN_LINE
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::kit::import::Key;
    use kurbo::Rect;

    fn key(x: f64, y: f64, w: f64, h: f64) -> Key {
        Key {
            rect: Rect::new(x, y, x + w, y + h),
            turn: Turn::default(),
            shape: CapShape::Plain,
            row: None,
            homing: false,
            path: crate::JsonPath::root(),
        }
    }

    #[test]
    fn southpaw_numpad_relabels_left_side_signs_without_touching_main_block() {
        let items = [
            (key(0.0, 1.0, 1.0, 2.0), "Enter"),
            (key(1.0, 1.0, 1.0, 1.0), "7"),
            (key(2.0, 1.0, 1.0, 1.0), "8"),
            (key(3.0, 1.0, 1.0, 1.0), "9"),
            (key(1.0, 2.0, 1.0, 1.0), "4"),
            (key(2.0, 2.0, 1.0, 1.0), "5"),
            (key(3.0, 2.0, 1.0, 1.0), "6"),
            (key(1.0, 3.0, 1.0, 1.0), "1"),
            (key(2.0, 3.0, 1.0, 1.0), "2"),
            (key(3.0, 3.0, 1.0, 1.0), "3"),
            (key(0.0, 3.0, 1.0, 2.0), "Enter"),
            (key(-1.25, 2.0, 2.25, 1.0), "Enter"),
        ];
        let pairs: Vec<(&Key, &str)> = items.iter().map(|(k, l)| (k, *l)).collect();
        let renamed = on_numpads(&pairs);
        assert_eq!(renamed[0].as_deref(), Some("Num Enter"));
        assert_eq!(renamed[5].as_deref(), Some("Num 5"));
        assert_eq!(renamed[10].as_deref(), Some("Num Enter"));
        assert_eq!(
            renamed[11], None,
            "adjacent main Enter stays outside x - 2.6"
        );
    }
}
