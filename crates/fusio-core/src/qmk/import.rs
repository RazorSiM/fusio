//! A keyboard of QMK as a layout of Fusio's.
//!
//! QMK says where a board's keys are, and its keymaps what they do. The rest goes by where the keys
//! are, as for [every import](crate::kit::import).

use glam::DVec2;
use kurbo::{Affine, Point, Rect, Vec2};

use super::archive::Archive;
use super::board::{Board, BoardKey, BoardLayout, loosened};
use super::keymap::{KeyLegend, legends};
use crate::kit::import::{self, LayoutImport, Note, PlacedKey};
use crate::layout::body::ANGLES;
use crate::layout::halves::Halves;
use crate::profile::spec::CapSpec;
use crate::profile::{CapShape, ProfileId, SculptRow};
use crate::schema::{CaseEntry, CaseOptions};
use crate::{Diagnostic, ValidationError};

/// How far keys of one row can be apart that are in line, in units. The smallest step that QMK's
/// Alices are drawn with is 0.1.
const IN_LINE: f64 = 0.05;

/// How far the middles of two thumb keys that are side by side can be apart from left to right, in
/// units.
const BESIDE: f64 = 1.6;

/// How far the halves of a split are apart at least, in units. That is more than a case round each
/// needs.
const APART: f64 = 2.0;

/// One of a board's layouts as that of a keyboard that leans towards the typist by this angle.
///
/// It has the board's name, with the layout's if the board has several. Besides the notes of
/// [`import::layout`] it can have three of its own:
///
/// | Code | What |
/// | --- | --- |
/// | `no-cap-fits` | A key has a size that no cap has, and is left out. |
/// | `angles-lost` | The board's keys are probably turned, and QMK draws them straight. |
/// | `halves-moved` | The halves of a split are drawn too close, and the right one is moved. |
///
/// A split has a case round each half.
///
/// Some layouts of QMK have several options drawn on each other. They are written as they are, and
/// a [`Layout`](crate::layout::model::Layout) cannot be made of them.
///
/// It is an error if no cap fits any key (`no-keys`).
pub fn layout(
    archive: &Archive,
    board: &Board,
    layout: &BoardLayout,
    typing_angle_deg: f64,
) -> Result<LayoutImport, ValidationError> {
    let legends = legends(archive, board, layout)?;
    let mut notes = Vec::new();
    let lost_angles = lost_angles(board, layout, &legends);
    let mut keys = Vec::with_capacity(layout.keys.len());
    for (key, legend) in layout.keys.iter().zip(legends) {
        if let Some(reason) = without_cap(key) {
            let message = format!("left out the key at x {}, y {}: {reason}", key.x, key.y);
            notes.push(Note::new(None, "", "no-cap-fits", message));
        } else {
            keys.push(Drawn {
                key: placed(key, legend),
                row: key.matrix.map(|[row, _]| row),
            });
        }
    }
    if keys.is_empty() {
        let mut reasons = layout.keys.iter().filter_map(without_cap);
        let reason = reasons.next().unwrap_or_else(|| "it has none".to_owned());
        let (board, layout) = (&board.name, &layout.name);
        let message = format!("no cap fits any key of '{board}' ({layout}): {reason}");
        return Err(Diagnostic::new("", "", "no-keys", message).into());
    }
    if let Some(reason) = lost_angles {
        let message = format!("{reason}. The layout has them straight, as QMK does");
        notes.push(Note::new(None, "", "angles-lost", message));
    }
    // Without a case for each, the halves can stay as close as they are drawn.
    let is_split = board.is_split(layout)
        && ANGLES.contains(&typing_angle_deg)
        && halves_apart(board, &mut keys, &mut notes);
    let keys: Vec<PlacedKey> = keys.into_iter().map(|drawn| drawn.key).collect();
    let name = match board.layouts.len() {
        1 => board.name.clone(),
        _ => format!("{} {}", board.name, layout.name),
    };
    let mut import = import::layout(&keys, "", &name, typing_angle_deg)?;
    notes.append(&mut import.notes);
    if is_split {
        import.layout.case = Some(CaseEntry::Made(CaseOptions {
            split: true,
            ..CaseOptions::default()
        }));
    }
    Ok(LayoutImport { notes, ..import })
}

/// A key of the import.
#[derive(Debug, Clone)]
struct Drawn {
    key: PlacedKey,
    /// Its row in the circuit, if QMK says so.
    row: Option<u32>,
}

/// Move the right half of a split until it is far enough from the left one. Returns whether the keys
/// are in two halves that a layout finds by itself. If not, they stay where they are.
fn halves_apart(board: &Board, keys: &mut Vec<Drawn>, notes: &mut Vec<Note>) -> bool {
    let corners_of = |keys: &[Drawn]| -> Vec<Vec<DVec2>> {
        keys.iter().map(|drawn| corners(&drawn.key)).collect()
    };
    let corners = corners_of(keys);
    let halves = match sides_of(board, keys) {
        Some([left, right]) if left.is_empty() || right.is_empty() => return false,
        Some(sides) => Some(from_the_left(&corners, sides)).filter(|halves| halves.gap > -1.0),
        None => None,
    };
    let Some(Halves { sides, gap }) = halves.or_else(|| Halves::find(&corners)) else {
        return false;
    };
    // In hundredths, so that places stay easy to read.
    let by = (((APART - gap) * 100.0 - 1e-6).ceil() / 100.0).max(0.0);
    let mut moved = keys.clone();
    for &key in &sides[1] {
        let PlacedKey { rect, pivot, .. } = &mut moved[key].key;
        *rect = *rect + Vec2::new(by, 0.0);
        pivot.x += by;
    }
    let is_same = |found: Halves| {
        let [mut left, mut own] = [found.sides[0].clone(), sides[0].clone()];
        left.sort_unstable();
        own.sort_unstable();
        left == own
    };
    if !Halves::find(&corners_of(&moved)).is_some_and(is_same) {
        return false;
    }
    *keys = moved;
    if by > 0.0 {
        let drawn = if gap < 0.01 {
            "without a gap".to_owned()
        } else {
            format!("only {}u apart", (gap * 100.0).round() / 100.0)
        };
        let message = format!(
            "QMK draws the halves {drawn}. The right one is moved by {by}u, so that there is room \
             for a case round each"
        );
        notes.push(Note::new(None, "", "halves-moved", message));
    }
    true
}

/// The keys of the two sides as the circuit has them: QMK gives the first half of all rows to one,
/// and the others to the other. One is empty if a layout has only one half. `None` if a board does
/// not say.
fn sides_of(board: &Board, keys: &[Drawn]) -> Option<[Vec<usize>; 2]> {
    if !board.split {
        return None;
    }
    let all = board.layouts.iter().flat_map(|layout| &layout.keys);
    let rows = all.map(|key| key.matrix.map(|[row, _]| row + 1));
    let rows = rows.reduce(|a, b| Some(a?.max(b?)))??;
    if !rows.is_multiple_of(2) {
        return None;
    }
    let sides = [0, 1].map(|side| {
        let keys = keys.iter().enumerate();
        let keys = keys.filter(|(_, key)| key.row.is_some_and(|row| row / (rows / 2) == side));
        keys.map(|(key, _)| key).collect()
    });
    Some(sides)
}

/// Halves with these keys on their sides, whichever is the left one.
fn from_the_left(corners: &[Vec<DVec2>], [one, other]: [Vec<usize>; 2]) -> Halves {
    let middle = |side: &[usize]| {
        let xs = side.iter().flat_map(|key| &corners[*key]).map(|at| at.x);
        xs.sum::<f64>() / side.len() as f64
    };
    let sides = if middle(&one) <= middle(&other) {
        [one, other]
    } else {
        [other, one]
    };
    Halves::of(corners, sides)
}

/// The corners of the box round a key, turned as the key is.
fn corners(key: &PlacedKey) -> Vec<DVec2> {
    let turn = Affine::rotate_about(key.rotation_deg.to_radians(), key.pivot);
    let Rect { x0, y0, x1, y1 } = key.rect;
    let corners = [(x0, y0), (x1, y0), (x1, y1), (x0, y1)];
    let corners = corners.map(|corner| turn * Point::from(corner));
    corners.map(|at| DVec2::new(at.x, at.y)).into()
}

fn placed(key: &BoardKey, legend: Option<KeyLegend>) -> PlacedKey {
    PlacedKey {
        rect: Rect::new(key.x, key.y, key.x + key.w, key.y + key.h),
        rotation_deg: key.r,
        pivot: Point::new(key.rx, key.ry),
        shape: if key.iso_enter {
            CapShape::Iso
        } else {
            CapShape::Plain
        },
        legend: legend.map(|legend| legend.legend),
    }
}

/// Why there is no cap for a key, if there is none. An ISO Enter always has one.
fn without_cap(key: &BoardKey) -> Option<String> {
    if key.iso_enter {
        return None;
    }
    let (profile, row) = (ProfileId::default(), SculptRow::R4);
    let cap = CapSpec::new(profile, row, [key.w, key.h], CapShape::Plain, None, false);
    cap.err().map(|error| error.to_string())
}

/// Why a board's keys are probably turned though QMK draws all of them straight, if they are.
///
/// QMK draws rows that rise to the middle in steps, so that letters of one row are not in line. A
/// split has that too, but there each column is only moved. What is turned there are the thumb keys,
/// and they are in steps.
fn lost_angles(
    board: &Board,
    layout: &BoardLayout,
    legends: &[Option<KeyLegend>],
) -> Option<&'static str> {
    if layout.keys.iter().any(|key| key.r != 0.0) {
        return None;
    }
    if loosened(&layout.name).contains("alice") {
        return Some("the keys of an Alice are turned, and QMK does not say how far");
    }
    let is_letter = |legend: &Option<KeyLegend>| {
        let legend = legend.as_ref().map(|legend| legend.legend.as_bytes());
        matches!(legend, Some([b'A'..=b'Z']))
    };
    let letters = layout.keys.iter().zip(legends);
    let letters = letters.filter(|(_, legend)| is_letter(legend));
    let mut heights: Vec<f64> = letters.map(|(key, _)| key.y).collect();
    heights.sort_by(f64::total_cmp);
    let is_step = |by: f64| (IN_LINE..1.0 - IN_LINE).contains(&by);
    if board.is_split(layout) {
        let thumbs = heights.last().map(|front| thumb_keys(&layout.keys, *front));
        let has_steps = thumbs.is_some_and(|thumbs| {
            let pairs = thumbs
                .iter()
                .flat_map(|a| thumbs.iter().map(move |b| *b - *a));
            pairs
                .into_iter()
                .any(|by| by.x.abs() < BESIDE && is_step(by.y))
        });
        return has_steps
            .then_some("QMK draws the thumb keys in steps, so they are probably turned");
    }
    let has_steps = heights.windows(2).any(|pair| is_step(pair[1] - pair[0]));
    has_steps.then_some("QMK draws the rows of letters in steps, so the keys are probably turned")
}

/// The middles of the keys that thumbs are on: in front of the letters, whose last row is at
/// `front`, and not in line with the keys behind them.
fn thumb_keys(keys: &[BoardKey], front: f64) -> Vec<Point> {
    let middle = |key: &BoardKey| Point::new(key.x + key.w / 2.0, key.y + key.h / 2.0);
    let is_whole = |units: f64| (units - units.round()).abs() < IN_LINE;
    let in_column = |key: &BoardKey| {
        keys.iter().any(|other| {
            let down = key.y - other.y;
            (key.x - other.x).abs() < IN_LINE
                && down > 0.5
                && is_whole(down)
                && (key.h - other.h).abs() < IN_LINE
        })
    };
    let thumbs = keys.iter().filter(|key| middle(key).y > front + 0.9);
    thumbs.filter(|key| !in_column(key)).map(middle).collect()
}
