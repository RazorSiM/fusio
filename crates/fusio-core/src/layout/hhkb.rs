//! The example board, an HHKB 60% with a 7u spacebar.

use super::body::Design;
use crate::kit::templates::KitPreset;
use crate::schema::{LayoutFile, SchemaVersion, SeatEntry};

/// Its seats: one for each key of the kit that is made for it, in the same places.
#[must_use]
pub fn layout() -> LayoutFile {
    let seats = KitPreset::Hhkb.kit().keys.into_iter().map(|key| {
        let mut seat = SeatEntry::new(key.x, key.y, key.row, key.legend);
        (seat.w, seat.h, seat.shape) = (key.w, key.h, key.shape);
        if seat.accepted_legends == ["Win"] {
            seat.accepted_legends.push("Super".to_owned());
        }
        seat
    });
    LayoutFile {
        schema: None,
        schema_version: SchemaVersion,
        name: "HHKB 7u".to_owned(),
        typing_angle_deg: Design::default().typing_angle_deg,
        case: None,
        seats: seats.collect(),
    }
}
