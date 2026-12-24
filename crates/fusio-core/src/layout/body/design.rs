//! The numbers that a body is designed with.

use std::f64::consts::FRAC_PI_2;

use crate::colour::HexColour;

/// Every number of a body's design, in millimetres and degrees. Change one here and the solid
/// follows: nothing about its looks is written down anywhere else.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Design {
    /// How far the plate leans towards the typist. The layout has the same angle.
    pub typing_angle_deg: f64,

    /// The width of the frame from above, from an opening's wall to the outer edge: in front,
    /// behind and at both sides.
    pub front: f64,
    pub back: f64,
    pub side: f64,
    /// The radius of the upright corners.
    pub corner_radius: f64,

    /// How high the desk leaves the upper front edge: the height that the hands get to know. It is
    /// higher where the switches' pins would come out of the underside.
    pub front_height: f64,
    /// How far the frame stands over the plate. A cap's foot is 6.6 above the plate, so more than
    /// that hides it.
    pub rim: f64,

    /// How far the walls lean inwards from the vertical on their way down, in front, behind and at
    /// both sides. It keeps them in their own shade and makes the body look thinner.
    pub front_tuck_deg: f64,
    pub back_tuck_deg: f64,
    pub side_tuck_deg: f64,

    /// The bevel round the top of the frame.
    pub top_edge: Edge,
    /// The bevel between the walls and the underside.
    pub lower_edge: Edge,
    /// The bevel round an opening, and round an island in it.
    pub field_edge: Edge,

    /// The gap between the feet of the caps and the frame, the same all round and at the blocks.
    pub clearance: f64,
    /// The radius of an opening's corners.
    pub field_radius: f64,
    /// The radius of the corners where a block of body reaches into an opening. More than the field
    /// edge is wide.
    pub block_radius: f64,

    /// The plinth that a body stands on: how high it lifts the underside, and how far it is set
    /// back from the lower bevel. All that shows of it is the line of shade that it leaves on the
    /// desk. A body round a single key has room for up to 9 mm.
    pub plinth_height: f64,
    pub plinth_inset: f64,

    /// The colour of the body, and how matt it is, from 0 to 1.
    pub colour: HexColour,
    pub roughness: f64,
}

/// A bevel along an edge, with a rounding where it meets either face.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Edge {
    /// How much of the level face it takes.
    pub width: f64,
    /// How much of the upright face it takes.
    pub height: f64,
    /// The radius of its two roundings. A large one leaves next to nothing of the straight bevel
    /// between them, and makes it one soft curve.
    pub softness: f64,
}

impl Edge {
    /// The angle from the level face to its straight part, in radians.
    pub(super) fn slope(&self) -> f64 {
        self.height.atan2(self.width)
    }

    /// The radius that its two roundings have. There is always some of them, and some straight bevel
    /// between the two.
    pub(super) fn radius(&self) -> f64 {
        let slope = self.slope();
        let most = self.width.hypot(self.height)
            / (rounding_reach(slope) + rounding_reach(FRAC_PI_2 - slope));
        self.softness.clamp(0.02 * most, 0.98 * most)
    }

    /// How far it goes into the level face, with the rounding between the two.
    pub(super) fn reach(&self) -> f64 {
        self.width + self.radius() * rounding_reach(self.slope())
    }

    /// How far it goes down the upright face, with the rounding between the two.
    pub(super) fn drop(&self) -> f64 {
        self.height + self.radius() * rounding_reach(FRAC_PI_2 - self.slope())
    }
}

/// How far a rounding of radius 1 reaches along the faces next to it, if it turns by this.
fn rounding_reach(turn: f64) -> f64 {
    (turn / 2.0).tan()
}

impl Default for Design {
    fn default() -> Self {
        Self {
            typing_angle_deg: 6.0,
            front: 8.0,
            back: 8.0,
            side: 8.0,
            corner_radius: 7.0,
            front_height: 18.5,
            rim: 8.2,
            front_tuck_deg: 6.0,
            back_tuck_deg: 2.0,
            side_tuck_deg: 2.0,
            top_edge: Edge {
                width: 2.8,
                height: 1.6,
                softness: 1.2,
            },
            lower_edge: Edge {
                width: 3.0,
                height: 5.0,
                softness: 1.6,
            },
            field_edge: Edge {
                width: 0.5,
                height: 0.5,
                softness: 0.4,
            },
            clearance: 0.8,
            field_radius: 1.2,
            block_radius: 1.2,
            plinth_height: 1.4,
            plinth_inset: 2.5,
            colour: HexColour::new(0xCF, 0xCA, 0xC0),
            roughness: 0.55,
        }
    }
}
