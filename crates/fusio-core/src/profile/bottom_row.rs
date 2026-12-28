//! The keys in front of the lower letters, which some profiles sculpt otherwise.
//!
//! On Cherry profile caps they are R4: the row of the lower letters goes on to the front edge. On SA
//! caps they are usually level, and so R3, but some makers have an R4 there as well. So a keyset can
//! say it: its [`Rows`].
//!
//! Ready-made kits and guessed rows call these keys R4. Whoever makes caps of them changes that by
//! [`sculpted`]. A layout can be written for any caps, so on its seats [`on_seats`] goes by where they
//! are.

use kurbo::{Affine, Point, Rect};

use super::spec::SpecError;
use super::{ProfileId, SculptRow};

/// The lower letters' row, in every profile.
const LOWER: SculptRow = SculptRow::R4;

/// What the rows of a keyset's caps are: those of its profile, and the one that it has in front of the
/// lower letters.
///
/// A profile is this as well, with the row that is usual there.
///
/// ```
/// use fusio_core::profile::bottom_row::Rows;
/// use fusio_core::profile::{ProfileId, SculptRow};
///
/// assert_eq!(Rows::from(ProfileId::Sa).bottom, SculptRow::R3);
/// let rows = Rows::new(ProfileId::Sa, Some(SculptRow::R4))?;
/// assert_eq!(rows.bottom, SculptRow::R4);
/// # Ok::<(), fusio_core::profile::spec::SpecError>(())
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rows {
    pub profile: ProfileId,
    /// The row of the caps in front of the lower letters.
    pub bottom: SculptRow,
}

impl From<ProfileId> for Rows {
    fn from(profile: ProfileId) -> Self {
        Self {
            profile,
            bottom: profile.profile().bottom_row,
        }
    }
}

impl Rows {
    /// Those of a profile, with this row at the bottom if it has it. `None`: the usual one.
    pub fn new(profile: ProfileId, bottom: Option<SculptRow>) -> Result<Self, SpecError> {
        let usual = Self::from(profile);
        match bottom {
            Some(row) if profile.profile().row(row).is_none() => {
                Err(SpecError::NoSuchRow { profile, row })
            }
            Some(bottom) => Ok(Self { profile, bottom }),
            None => Ok(usual),
        }
    }

    /// The row at the bottom, if it is not the usual one.
    #[must_use]
    pub fn own_bottom(self) -> Option<SculptRow> {
        (self != Self::from(self.profile)).then_some(self.bottom)
    }
}

/// A key of a keyboard: where it is, and the row it has there.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Place {
    /// The box round it before it is turned, in units (y down).
    pub rect: Rect,
    /// How it is turned.
    pub turn: Affine,
    pub row: SculptRow,
}

/// The rows of these keys as such caps. Those of the lower letters' row that stand in front of others
/// of it get the one at the bottom.
#[must_use]
pub fn sculpted(rows: Rows, keys: &[Place]) -> Vec<SculptRow> {
    let Rows { bottom, .. } = rows;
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

/// The rows of a layout's seats for such caps. The layout can be for others, so whichever row it has in
/// front of the lower letters, it is the one at the bottom.
#[must_use]
pub fn on_seats(rows: Rows, seats: &[Place]) -> Vec<SculptRow> {
    let lower = || seats.iter().filter(|seat| seat.row == LOWER);
    // The rows that people have there. The home row is an R3 as well, but behind the lower letters,
    // also where halves or columns that are shifted have some of those behind it.
    let can_be_at_the_bottom = |seat: &Place| match seat.row {
        SculptRow::R3 => !lower().any(|lower| seat.is_behind(lower)),
        SculptRow::R4 | SculptRow::R5 => true,
        SculptRow::R0 | SculptRow::R1 | SculptRow::R2 => false,
    };
    let mut left: Vec<usize> = (0..seats.len())
        .filter(|&seat| can_be_at_the_bottom(&seats[seat]))
        .collect();
    let mut sculpted: Vec<SculptRow> = seats.iter().map(|seat| seat.row).collect();
    // There can be more than one such row, each in front of the last.
    let mut behind: Vec<Place> = lower().copied().collect();
    while let Some(other) = behind.pop() {
        left.retain(|&seat| {
            let is_in_front = other.is_behind(&seats[seat]);
            if is_in_front {
                sculpted[seat] = rows.bottom;
                behind.push(seats[seat]);
            }
            !is_in_front
        });
    }
    sculpted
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
    use SculptRow::{R2, R3, R4, R5};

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
        let sa = [R3, R4, R4, R4, R3, R3, R3];
        let as_they_are = keys.map(|key| key.row);
        for (rows, expected) in [
            (ProfileId::Sa.into(), sa),
            (Rows::new(ProfileId::Sa, Some(R4)).unwrap(), as_they_are),
            (ProfileId::Cherry.into(), as_they_are),
        ] {
            assert_eq!(sculpted(rows, &keys), expected);
            // A layout is good for all, whichever caps it was written for.
            for written in [as_they_are, sa] {
                let mut seats = keys;
                for (seat, row) in seats.iter_mut().zip(written) {
                    seat.row = row;
                }
                assert_eq!(on_seats(rows, &seats), expected, "{written:?}");
            }
        }
    }

    #[test]
    fn a_layout_can_have_two_rows_in_front_of_the_lower_letters() {
        let seats = [
            key(0.0, 1.0, 1.0, R2),
            key(0.0, 2.0, 1.0, R3),
            key(0.0, 3.0, 1.0, R4),
            key(0.0, 4.0, 1.0, R3),
            key(0.0, 5.0, 1.0, R5),
        ];
        let rows = Rows::new(ProfileId::Cherry, Some(R5)).unwrap();
        assert_eq!(on_seats(rows, &seats), [R2, R3, R4, R5, R5]);
        // Without lower letters there is nothing in front of them.
        let level = seats.map(|seat| Place { row: R3, ..seat });
        assert_eq!(on_seats(rows, &level), [R3; 5]);
    }

    /// On boards whose sides are shifted, a home key can have lower letters behind it at its side.
    #[test]
    fn a_home_row_is_no_bottom_row() {
        let seats = [
            key(0.0, 2.9, 1.0, R3),
            key(0.0, 3.9, 1.0, R4),
            key(1.0, 2.0, 1.0, R4),
        ];
        assert!(seats[2].is_behind(&seats[0]));
        assert_eq!(on_seats(ProfileId::Cherry.into(), &seats)[0], R3);
    }

    #[test]
    fn a_keyset_can_only_have_a_row_of_its_profile_at_the_bottom() {
        assert!(Rows::new(ProfileId::Cherry, Some(R5)).is_ok());
        let error = Rows::new(ProfileId::Sa, Some(R5)).unwrap_err();
        assert_eq!(error.code(), "row-not-in-profile");
        assert_eq!(
            Rows::new(ProfileId::Sa, Some(R3)).unwrap().own_bottom(),
            None
        );
        assert_eq!(
            Rows::new(ProfileId::Sa, Some(R4)).unwrap().own_bottom(),
            Some(R4)
        );
    }

    #[test]
    fn columns_that_are_staggered_stay_one_row() {
        let keys = [
            key(0.0, 2.4, 1.0, R4),
            key(1.0, 2.1, 1.0, R4),
            key(2.0, 2.0, 1.0, R4),
            key(4.0, 3.3, 1.0, R4),
        ];
        assert_eq!(sculpted(ProfileId::Sa.into(), &keys), [R4, R4, R4, R3]);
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
        assert_eq!(sculpted(ProfileId::Sa.into(), &halves), [R4, R3, R4, R3]);
    }
}
