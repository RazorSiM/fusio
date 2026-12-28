//! Legends on the two Enters that are an L: in the middle of the narrower row, clear of the corner
//! that they leave out.

use kurbo::Vec2;

use crate::surface::legends::model::{Form, Legend, SpecialCap};

/// How far right of the middle of its box the middle of the narrower row is: the lower one of an ISO
/// Enter, and the upper one of a Big Enter.
pub const ISO_SHIFT: f64 = 2.38;
pub const BIG_ENTER_SHIFT: f64 = 7.14;
/// How wide that row is, in units.
pub const ISO_ROW: f64 = 1.25;
pub const BIG_ENTER_ROW: f64 = 1.5;

/// A legend that is in the middle of every cap: on an Enter, of its narrower row, as on a cap of that
/// width.
pub fn everywhere(legend: impl Into<Legend>) -> Legend {
    let legend = legend.into();
    on_enters(legend.clone(), &legend)
}

/// A legend, and on the two Enters one that is in the middle, of their narrower rows.
pub fn on_enters(legend: Legend, centred: &Legend) -> Legend {
    let row = |units, by| moved(centred.for_width(units).clone(), Vec2::new(by, 0.0));
    legend
        .on(SpecialCap::Iso, row(ISO_ROW, ISO_SHIFT))
        .on(SpecialCap::BigEnter, row(BIG_ENTER_ROW, BIG_ENTER_SHIFT))
}

/// A form with all of its items moved.
pub fn moved(mut form: Form, by: Vec2) -> Form {
    for item in &mut form.items {
        item.offset += by;
    }
    form
}
