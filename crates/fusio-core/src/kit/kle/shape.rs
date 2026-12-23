//! The caps that KLE's two rectangles draw.

use kurbo::Rect;

use crate::profile::CapShape;
use crate::profile::design::{LShape, Profile};

/// How far apart places can be that are the same, in units.
const TOLERANCE: f64 = 1e-4;

/// What a key's rectangles draw.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Drawn {
    pub shape: CapShape,
    /// The box round them.
    pub rect: Rect,
    /// Whether the file leaves open where a stepped key has its step.
    pub guessed: bool,
}

/// The cap that two rectangles draw, one of which can be the same as or inside the other, or why
/// there is none.
pub fn drawn(profile: &Profile, cells: [Rect; 2], stepped: bool) -> Result<Drawn, String> {
    let rect = cells[0].union(cells[1]);
    let drawn = |shape| Drawn {
        shape,
        rect,
        guessed: false,
    };
    let is_l = |shape: &CapShape| profile.l_shape(*shape).is_some_and(|l| draws(cells, l));
    if let Some(shape) = CapShape::ALL.iter().copied().find(is_l) {
        return Ok(drawn(shape));
    }
    if !cells.iter().any(|cell| same(*cell, rect)) {
        return Err(format!(
            "no cap has the outline of {} with {} (there are ISO and Big-Ass Enters)",
            size(cells[0]),
            size(cells[1])
        ));
    }
    if !stepped {
        return Ok(drawn(CapShape::Plain));
    }
    // The editor draws the raised part first and what is under it second. Some files have it the
    // other way round.
    let [a, b] = cells;
    let step = profile.stepped.step;
    let raised = if a.width() < b.width() { a } else { b };
    let as_made = Rect::new(rect.x0, rect.y0, rect.x1 - step, rect.y1);
    if same(a, b) || same(raised, as_made) {
        Ok(Drawn {
            guessed: same(a, b),
            ..drawn(CapShape::Stepped)
        })
    } else {
        Err(format!(
            "a stepped cap has its raised part on the left and {step}u narrower, not {} on {}",
            size(raised),
            size(rect)
        ))
    }
}

/// Whether two rectangles draw an L: whichever of them is the wide one, its two rows are as wide as
/// they should be, and flush right.
fn draws(cells: [Rect; 2], l: &LShape) -> bool {
    let rect = cells[0].union(cells[1]);
    let row_width = |row: f64| {
        let (top, bottom) = (rect.y0 + row, rect.y0 + row + 1.0);
        let in_row = cells
            .into_iter()
            .filter(|cell| cell.y0 <= top + TOLERANCE && cell.y1 >= bottom - TOLERANCE);
        let row = in_row.reduce(|a, b| a.union(b))?;
        near(row.x1, rect.x1).then_some(row.width())
    };
    let rows = [(0.0, l.upper), (1.0, l.lower)];
    let is_wide = |(row, width)| row_width(row).is_some_and(|drawn| near(drawn, width));
    near(rect.height(), 2.0) && rows.into_iter().all(is_wide)
}

fn near(a: f64, b: f64) -> bool {
    (a - b).abs() < TOLERANCE
}

fn same(a: Rect, b: Rect) -> bool {
    near(a.x0, b.x0) && near(a.y0, b.y0) && near(a.x1, b.x1) && near(a.y1, b.y1)
}

fn size(rect: Rect) -> String {
    let [w, h] = [rect.width(), rect.height()].map(|length| {
        let text = format!("{length:.4}");
        text.trim_end_matches('0').trim_end_matches('.').to_owned()
    });
    format!("{w}x{h}u")
}
