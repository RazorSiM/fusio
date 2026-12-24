//! Where a keyboard's caps are in space.
//!
//! There are two frames, both in millimetres and right-handed, x to the right, y to the back and z
//! up:
//!
//! - **The plate's.** z = 0 is the top face of the plate that holds the switches, and z leaves it at
//!   a right angle: nothing leans here. The origin is the layout file's, so what a file has at
//!   `(x, y)` units is at `(19.05 x, -19.05 y, 0)`. An unpressed cap's foot is [`SEAT`] above the
//!   plate. A body is modelled in this frame too.
//! - **The desk's.** z = 0 is the desk. The keyboard stands on it and leans by its typing angle: the
//!   back is up, and the plate faces the typist. The middle of the seats is over the origin. This
//!   is the frame of a manifest's [`PlacedLayout`](crate::schema::PlacedLayout).
//!
//! [`Layout::stand`] leads from the plate's frame to the desk's and [`Seat::on_plate`] from a cap
//! mesh's to the plate's, so a cap is where `stand * seat.on_plate()` takes its mesh. A body is
//! where `stand` takes it.

use glam::{DAffine3, DVec3};
use kurbo::Point;

use super::model::{Layout, Seat};

/// A layout's unit: from the middle of a key to that of the next, in millimetres.
pub const PITCH: f64 = 19.05;

/// How far the foot of an unpressed cap is above the plate, in millimetres: level with the top of
/// an MX switch's housing, which is as much above the plate.
pub const SEAT: f64 = 6.6;

/// How far an MX switch reaches below the top of the plate, in millimetres: 5 to the circuit board
/// and 3.3 through it.
const PINS: f64 = 8.3;

/// The decimals of a matrix in a file. Beyond them is only what computing with angles leaves.
const DECIMALS: f64 = 1e9;

/// A place in units, this high over the plate.
pub(super) fn on_plate(at: Point, height: f64) -> DVec3 {
    DVec3::new(at.x * PITCH, -at.y * PITCH, height)
}

impl Seat {
    /// From the frame of its cap's mesh, whose foot is on z = 0 round the origin, to the plate's.
    #[must_use]
    pub fn on_plate(&self) -> DAffine3 {
        // Clockwise from above is against the sense of z.
        let turn = -self.rotation_deg.to_radians();
        DAffine3::from_translation(on_plate(self.rect.center(), SEAT))
            * DAffine3::from_rotation_z(turn)
    }
}

impl Layout {
    /// From the plate's frame to the desk's, for a keyboard that stands on the lowest of these
    /// points once it leans. They are in the plate's frame: the corners of its body's mesh, or
    /// [`Layout::pins`] if it has none.
    #[must_use]
    pub fn stand(&self, on: impl IntoIterator<Item = DVec3>) -> DAffine3 {
        let lean = DAffine3::from_rotation_x(self.typing_angle_deg.to_radians());
        let heights = on.into_iter().map(|point| lean.transform_point3(point).z);
        let lowest = heights.reduce(f64::min).unwrap_or_default();
        let middle = lean.transform_point3(on_plate(self.bounds().center(), 0.0));
        DAffine3::from_translation(DVec3::new(-middle.x, -middle.y, -lowest)) * lean
    }

    /// What a keyboard without a body stands on: the corners of its circuit board, as low as the
    /// ends of the switches' pins. That is as low as a plate can be over a desk.
    #[must_use]
    pub fn pins(&self) -> [DVec3; 4] {
        let board = self.bounds();
        let corners = [
            (board.x0, board.y0),
            (board.x1, board.y0),
            (board.x1, board.y1),
            (board.x0, board.y1),
        ];
        corners.map(|corner| on_plate(corner.into(), -PINS))
    }
}

/// A matrix as a manifest has it: a list of rows, the translation in the last column.
#[must_use]
pub fn rows(matrix: DAffine3) -> [[f64; 4]; 4] {
    // Without a negative zero.
    let tidy = |number: f64| (number * DECIMALS).round() / DECIMALS + 0.0;
    let DAffine3 {
        matrix3,
        translation,
    } = matrix;
    let row = |n: usize| {
        let row = matrix3.row(n).extend(translation[n]);
        row.to_array().map(tidy)
    };
    [row(0), row(1), row(2), [0.0, 0.0, 0.0, 1.0]]
}
