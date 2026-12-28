//! The keys in front of the lower letters, which some profiles sculpt otherwise.
//!
//! Layouts and ready-made kits call them R4, as they are on Cherry profile caps: the row of the lower
//! letters goes on to the front edge. On SA caps they are level, and so R3. Whoever makes caps of a
//! profile for a keyboard changes the rows by [`sculpted`].

use kurbo::{Affine, Point, Rect};

use super::{ProfileId, SculptRow};

/// A key of a keyboard: where it is, and the row it has there.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Place {
    /// The box round it before it is turned, in units (y down).
    pub rect: Rect,
    /// How it is turned.
    pub turn: Affine,
    pub row: SculptRow,
}

/// The rows of these keys for caps of a profile. Those of the lower letters' row that stand in front
/// of others of it get the row that the profile has there.
#[must_use]
pub fn sculpted(profile: ProfileId, keys: &[Place]) -> Vec<SculptRow> {
    /// The lower letters' row, by the name that it has in layouts.
    const LOWER: SculptRow = SculptRow::R4;
    let bottom = profile.profile().bottom_row;
    let is_in_front = |key: &Place| {
        key.row == LOWER
            && keys
                .iter()
                .any(|other| other.row == LOWER && other.is_behind(key))
    };
    keys.iter()
        .map(|key| {
            if bottom != LOWER && is_in_front(key) {
                bottom
            } else {
                key.row
            }
        })
        .collect()
}

impl Place {
    /// Whether this one is a row behind another, and near: a keyboard's far side may be turned
    /// another way.
    fn is_behind(&self, front: &Self) -> bool {
        /// How far apart rows are at the least. Staggered columns are up to half a unit apart.
        const ROW: f64 = 0.75;
        const NEXT_ROW: f64 = 1.5;
        /// The most room between the two from side to side.
        const NEAR: f64 = 1.5;
        // The middle of its front row, as the other one lies.
        let back = |at: Point| front.turn.inverse() * (self.turn * at);
        let middle = |rect: Rect| Point::new(rect.center().x, rect.y1 - 0.5);
        let (at, before) = (back(middle(self.rect)), middle(front.rect));
        let reach = f64::midpoint(self.rect.width(), front.rect.width());
        let beside = (at.x - before.x).abs() - reach;
        (ROW..NEXT_ROW).contains(&(before.y - at.y)) && beside < NEAR
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use SculptRow::{R3, R4};

    fn key(x: f64, y: f64, width: f64, row: SculptRow) -> Place {
        Place {
            rect: Rect::new(x, y, x + width, y + 1.0),
            turn: Affine::IDENTITY,
            row,
        }
    }

    #[test]
    fn keys_in_front_of_the_lower_letters_are_level_on_sa_caps() {
        let keys = [
            key(1.75, 2.0, 1.0, R3),
            key(2.25, 3.0, 1.0, R4),
            key(12.25, 3.0, 2.75, R4),
            key(16.25, 3.0, 1.0, R4),
            key(3.75, 4.0, 6.25, R4),
            key(15.25, 4.0, 1.0, R4),
            key(17.25, 4.0, 1.0, R4),
        ];
        let rows = sculpted(ProfileId::Sa, &keys);
        assert_eq!(rows, [R3, R4, R4, R4, R3, R3, R3]);
        let as_they_are: Vec<_> = keys.iter().map(|key| key.row).collect();
        assert_eq!(sculpted(ProfileId::Cherry, &keys), as_they_are);
    }

    #[test]
    fn columns_that_are_staggered_stay_one_row() {
        let keys = [
            key(0.0, 2.4, 1.0, R4),
            key(1.0, 2.1, 1.0, R4),
            key(2.0, 2.0, 1.0, R4),
            key(4.0, 3.3, 1.0, R4),
        ];
        assert_eq!(sculpted(ProfileId::Sa, &keys), [R4, R4, R4, R3]);
    }

    #[test]
    fn a_half_that_is_turned_goes_by_itself() {
        let turned = |degrees: f64, key: Place| Place {
            turn: Affine::rotate_about(degrees.to_radians(), Point::new(8.0, 3.0)),
            ..key
        };
        let halves = [
            turned(10.0, key(3.0, 3.0, 1.0, R4)),
            turned(10.0, key(3.0, 4.0, 2.0, R4)),
            turned(-10.0, key(12.0, 3.0, 1.0, R4)),
            turned(-10.0, key(12.0, 4.0, 2.0, R4)),
        ];
        assert_eq!(sculpted(ProfileId::Sa, &halves), [R4, R3, R4, R3]);
    }
}
