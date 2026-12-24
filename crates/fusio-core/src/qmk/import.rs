//! A keyboard of QMK as a layout of Fusio's.
//!
//! QMK says where a board's keys are, and its keymaps what they do. The rest goes by where the keys
//! are, as for [every import](crate::kit::import).

use kurbo::{Point, Rect};

use super::archive::Archive;
use super::board::{Board, BoardKey, BoardLayout, loosened};
use super::keymap::{KeyLegend, legends};
use crate::kit::import::{self, LayoutImport, Note, PlacedKey};
use crate::profile::spec::CapSpec;
use crate::profile::{CapShape, ProfileId, SculptRow};
use crate::{Diagnostic, ValidationError};

/// How far keys of one row can be apart that are in line, in units. The smallest step that QMK's
/// Alices are drawn with is 0.1.
const IN_LINE: f64 = 0.05;

/// One of a board's layouts as that of a keyboard that leans towards the typist by this angle.
///
/// It has the board's name, with the layout's if the board has several. Besides the notes of
/// [`import::layout`] it can have two of its own:
///
/// | Code | What |
/// | --- | --- |
/// | `no-cap-fits` | A key has a size that no cap has, and is left out. |
/// | `angles-lost` | The board's keys are probably turned, and QMK draws them straight. |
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
        match without_cap(key) {
            Some(reason) => {
                let message = format!("left out the key at x {}, y {}: {reason}", key.x, key.y);
                notes.push(Note::new(None, "", "no-cap-fits", message));
            }
            None => keys.push(placed(key, legend)),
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
    let name = match board.layouts.len() {
        1 => board.name.clone(),
        _ => format!("{} {}", board.name, layout.name),
    };
    let mut import = import::layout(&keys, "", &name, typing_angle_deg)?;
    notes.append(&mut import.notes);
    Ok(LayoutImport { notes, ..import })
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
/// split has that too, but there each column is only moved.
fn lost_angles(
    board: &Board,
    layout: &BoardLayout,
    legends: &[Option<KeyLegend>],
) -> Option<&'static str> {
    if board.split || layout.keys.iter().any(|key| key.r != 0.0) {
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
    let is_step = |pair: &[f64]| (IN_LINE..1.0 - IN_LINE).contains(&(pair[1] - pair[0]));
    let has_steps = heights.windows(2).any(is_step);
    has_steps.then_some("QMK draws the rows of letters in steps, so the keys are probably turned")
}
