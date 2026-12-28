//! A profile's design numbers, from which the rules build every cap.
//!
//! All lengths are millimetres and all slopes are millimetres per millimetre.

use glam::DVec2;

use super::params::{Bow, Capsule, Corners, Dish, Edges, Sides};
use super::{Homing, SculptRow};

/// The design numbers of a keycap profile.
#[derive(Debug, Clone, PartialEq)]
pub struct Profile {
    /// Key pitch: the distance between the centres of neighbouring 1u keys.
    pub unit: f64,
    /// Space between the feet of neighbouring caps.
    pub gap: f64,
    /// Radius of the foot's corners.
    pub foot_radius: f64,
    /// How far the top outline sits in from the foot at the left and the right.
    pub side: f64,
    /// How far the walls at the left and the right bulge, see [`Sculpt::bulge`].
    pub side_bulge: f64,
    /// How far the rounding of the top edge reaches down the wall and into the dish.
    pub bevel: f64,
    /// How much further back a wide cap's front top edge sits, times the widening.
    pub front_gain: f64,
    /// How strongly the back top edge bows, relative to a planar back wall (1).
    pub back_bow: f64,
    /// The hollow of the top.
    pub dish: DishRule,
    /// The top outline's corners.
    pub corner: TopCorners,
    /// The sculpt rows, in the order of [`SculptRow::ALL`]. `None`: the profile has no such row.
    pub rows: [Option<Row>; 6],
    /// The row that the keys in front of the lower letters have, and the spacebar.
    pub bottom_row: SculptRow,
    /// The homing that F, J and the numpad's 5 usually have.
    pub homing: Homing,
    /// Where standard legends are on its tops.
    pub legends: LegendStyle,
    /// Convex spacebars.
    pub convex: Convex,
    /// The scooped homing dish.
    pub scoop: Scoop,
    /// The homing bar.
    pub bar: Bump,
    /// The homing nub.
    pub nub: Bump,
    /// Stepped Caps Lock.
    pub stepped: Stepped,
    /// ISO Enter.
    pub iso: LShape,
    /// Big-Ass Enter.
    pub big_enter: LShape,
    /// Relegendable cap.
    pub releg: Releg,
    /// Indicator window.
    pub window: Window,
    /// What a hollow cap is like from below.
    pub underside: UndersideRule,
}

/// Where a profile's standard legends are.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LegendStyle {
    /// Letters at the back left, and words at the left.
    Corner,
    /// Everything in the middle, and words in capitals, as spherical caps have it.
    Centred,
}

/// What kind of hollow a profile's tops have.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum DishRule {
    /// A scoop across x: a cylinder's.
    Cylindrical(ScoopRule),
    /// A sphere's. A longer top has the one of a 1u cap, stretched to its length, so it is as deep.
    /// Its four walls are alike: the edges at the sides follow it as those at the front and the back
    /// do.
    Spherical {
        /// The radius of the sphere.
        radius: f64,
    },
}

/// How a row's scoop is shaped, and how it changes with width.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ScoopRule {
    /// The scoop's section at 1u: its height is `s0 u^2 + s1 u^4 + s2 u^6` times its depth, with u
    /// from 0 in the middle to 1 at the sides of the top outline.
    pub shape_1u: [f64; 3],
    /// The same from 1.5u up. Between 1u and 1.5u the one eases into the other.
    pub shape_wide: [f64; 3],
    /// The share of its depth the scoop loses, times the widening.
    pub flatten: f64,
    /// How much lower the dish's middle settles between 1u and 1.5u.
    pub settle: f64,
}

/// The top outline's corners: quarter ellipses, their radii along x and y.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TopCorners {
    /// Radii of the back corners at 1u.
    pub back: DVec2,
    /// What they grow by, times the widening.
    pub back_gain: DVec2,
    /// The front corners' radius along x at 1u. Along y it is the row's own.
    pub front_x: f64,
    /// What the front corners' radii grow by, times the widening.
    pub front_gain: DVec2,
}

/// One sculpt row.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Row {
    /// Its 1u cap.
    pub sculpt: Sculpt,
    /// How much higher a wide cap's dish sits, times the widening.
    pub rise: f64,
    /// The sculpt of caps taller than 1u, where the row has one of its own.
    pub tall: Option<Sculpt>,
}

/// The height, tilt and top edge of a row's caps.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Sculpt {
    /// Height of the dish over the middle of the foot.
    pub height: f64,
    /// Slope of the dish towards the back.
    pub tilt: f64,
    /// Relative change of the scoop's depth per millimetre towards the back. Only of a cylindrical
    /// dish.
    pub kappa: f64,
    /// Depth of the scoop: its rise from the middle to the sides of the top outline. Only of a
    /// cylindrical dish, as a sphere has it from its radius.
    pub depth: f64,
    /// How far the front top edge sits in from the foot.
    pub front: f64,
    /// How far the back top edge sits in from the foot.
    pub back: f64,
    /// How far the front and the back wall are out from a straight one half way up. 0: straight.
    pub bulge: Edges<f64>,
    /// The front top corners' radius along y.
    pub corner_y: f64,
}

/// A convex spacebar: flat across, arched from front to back, the same at every width.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Convex {
    /// Height along y: the coefficients of `1, y, y^2, y^3, y^4`.
    pub arc: [f64; 5],
    /// How far the top outline sits in from the foot at the sides.
    pub side: f64,
    /// ... and at the front.
    pub front: f64,
    /// ... and at the back.
    pub back: f64,
    /// How far all its walls bulge, see [`Sculpt::bulge`].
    pub bulge: f64,
    /// The top edge's rounding, down the wall and into the top.
    pub bevel: f64,
    /// Radii of the back top corners.
    pub corner_back: DVec2,
    /// Radii of the front top corners.
    pub corner_front: DVec2,
}

/// A scooped homing cap: the row's cap with a deeper dish cut into the same walls.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Scoop {
    /// How many times deeper the scoop is.
    pub deepen: f64,
    /// How much lower its middle sits.
    pub drop: f64,
}

/// A homing bar or nub: a capsule lying across the dish and sunk into it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Bump {
    /// Where its middle is in plan.
    pub at: DVec2,
    /// Half the length of its axis, without the round ends. 0 makes it a sphere.
    pub half: f64,
    /// Radius of its section and of its round ends.
    pub radius: f64,
    /// How far its axis is over the dish.
    pub lift: f64,
}

impl Bump {
    /// Its solid, sunk into a cap's dish.
    #[must_use]
    pub fn on(&self, dish: &Dish) -> Capsule {
        Capsule {
            centre: self.at.extend(dish.z(self.at) + self.lift),
            half: self.half,
            radius: self.radius,
        }
    }
}

/// A stepped Caps Lock: the row's cap, narrower and flush left, and a low ledge on its right.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Stepped {
    /// How much narrower than the foot the raised part is, in units.
    pub step: f64,
    /// How far the raised part's top outline sits in from its foot on the side of the ledge.
    pub right: f64,
    /// Radii of the raised part's back top corner on the side of the ledge.
    pub corner_back: DVec2,
    /// ... and of its front one.
    pub corner_front: DVec2,
    /// The low part.
    pub ledge: Ledge,
}

/// The ledge of a stepped cap: flat, with the row's tilt. Its front and back walls continue the
/// raised part's.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Ledge {
    /// Height of its top over the middle of the foot.
    pub height: f64,
    /// How far its top outline sits in from its foot at the left, inside the raised part.
    pub left: f64,
    /// ... and at the right.
    pub right: f64,
    /// Radii of its back right top corner.
    pub corner_back: DVec2,
    /// Radii of its front right top corner.
    pub corner_front: DVec2,
    /// How far its wall at the right bulges, see [`Sculpt::bulge`].
    pub bulge: f64,
    /// How far the rounding of its top edge reaches down the wall.
    pub bevel_wall: f64,
    /// ... and into the top.
    pub bevel_top: f64,
}

/// An L-shaped Enter: two rows high, both rows flush right. It has a dish of its own, and the walls
/// bulge as those at the sides of other caps.
///
/// Its six corners are numbered counter-clockwise from the front left; side `i` runs from corner
/// `i` to the next one.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LShape {
    /// The one row it is named by.
    pub row: SculptRow,
    /// Width of its upper row, in units.
    pub upper: f64,
    /// Width of its lower row, in units.
    pub lower: f64,
    /// How far each side of the top outline sits in from the foot.
    pub insets: [f64; 6],
    /// Radii of the top corners that differ from the profile's: always the concave one.
    pub corners: [Option<DVec2>; 6],
    /// Radius of the foot's concave corner. Walls that bulge into it need more room there.
    pub foot_notch: f64,
    /// The front top corners' radius along y.
    pub corner_y: f64,
    /// The top edge's rounding, down the wall and into the dish.
    pub bevel: f64,
    /// Height of the dish over the middle of the foot's bounding box.
    pub height: f64,
    /// Slope of the dish towards the back.
    pub tilt: f64,
    /// The scoop of a cylindrical dish. `None`: it is spherical.
    pub scoop: Option<LScoop>,
}

/// The scoop of an L-shaped Enter.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LScoop {
    /// Relative change of its depth per millimetre towards the back.
    pub kappa: f64,
    /// Its depth at the sides of the top.
    pub depth: f64,
    /// Its section, see [`ScoopRule::shape_1u`].
    pub shape: [f64; 3],
    /// How the dish curves from front to back: the coefficients of `y^2, y^3, y^4`.
    pub arc: [f64; 3],
}

impl LShape {
    /// Its size in units: the wider row by two.
    #[must_use]
    pub fn size(&self) -> [f64; 2] {
        [self.upper.max(self.lower), 2.0]
    }
}

/// A relegendable cap: a base with a boss that carries the legend under a clear snap-on lid.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Releg {
    /// The row whose walls it has, whichever row it is used in.
    pub row: SculptRow,
    /// Height of the lid's flat top.
    pub top: f64,
    /// The lid's slope towards the back.
    pub tilt: f64,
    /// The rounding of the lid's top edge.
    pub bevel: f64,
    /// Height of the base's shoulder, where the lid sits.
    pub shoulder: f64,
    /// The rounding of the shoulder's outer edge.
    pub shoulder_bevel: f64,
    /// Space between the lid and the base, all round.
    pub gap: f64,
    /// The rounding of the lid's lower edge.
    pub rim_bevel: f64,
    /// Where to pry the lid off.
    pub notch: Notch,
    /// What holds the lid on.
    pub snap: Snap,
    /// What the legend is printed on.
    pub boss: Boss,
}

/// The slots under a relegendable cap's lid, one in each side, to pry it off with.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Notch {
    /// How far in from the foot it reaches.
    pub inset: f64,
    /// Its middle along y.
    pub y: f64,
    /// Half its length along y.
    pub half: f64,
    /// Radius of its inner corners.
    pub radius: f64,
    /// Height of its floor.
    pub floor: f64,
}

/// What holds a relegendable cap's lid: pockets in the boss's sides, and a tab on the lid in each.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Snap {
    /// The middles of a side's two pockets along y.
    pub y: [f64; 2],
    /// Half a pocket's length along y.
    pub half: f64,
    /// How deep a pocket is.
    pub depth: f64,
    /// Height of its ceiling.
    pub ceiling: f64,
    /// How far in from the foot the tabs reach.
    pub tab: f64,
}

/// The block on a relegendable cap's base. It is a cap itself, whose walls start at z = 0 but show
/// from the shoulder up.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Boss {
    /// How far its foot sits in from the cap's.
    pub foot_inset: Sides,
    /// Radius of its foot's corners.
    pub foot_radius: f64,
    /// How far its top outline sits in from its foot.
    pub top_inset: Sides,
    /// Height of its flat top.
    pub height: f64,
    /// The rounding of its top edge.
    pub bevel: f64,
    /// Radii of its top corners.
    pub corners: Corners<DVec2>,
    /// How its front and back top edges bow.
    pub bow: Edges<Bow>,
}

/// An indicator window: a slot from the middle of the top over the front edge and down the front
/// wall, filled by a clear insert that is flush with the cap.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Window {
    /// Half its width.
    pub half: f64,
    /// Where on the top it starts, along y.
    pub back: f64,
    /// Radius of its two corners on the top.
    pub back_radius: f64,
    /// Height of its lower edge on the front wall.
    pub bottom: f64,
    /// Radius of its two corners on the front wall.
    pub bottom_radius: f64,
    /// Space between the insert and the slot.
    pub gap: f64,
}

/// A hollow cap from below: how thick it is, what stands in it, and where its plastics meet.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct UndersideRule {
    /// Thickness of the walls, in plan.
    pub wall: f64,
    /// Thickness of the top.
    pub roof: f64,
    /// Height from which a legend's plastic lines the walls. The rim under it is the cap's.
    pub lining: f64,
    /// What a cap sits on a switch or a stabiliser with.
    pub stem: Stem,
    /// What stiffens the stems.
    pub rib: Ribs,
    /// Where stabilisers are.
    pub stabilisers: Stabilisers,
}

/// A stem: round, with a cross through it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Stem {
    /// Height of its lower end.
    pub foot: f64,
    pub radius: f64,
    /// Half the length of the cross's arms, tip to tip, and half their width.
    pub cross: DVec2,
}

/// The ribs between stems and walls.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Ribs {
    /// Height of their lower edge.
    pub foot: f64,
    /// Half their thickness.
    pub half: f64,
}

/// Which caps have stems for a stabiliser, and how far those are from the middle.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Stabilisers {
    /// The least size with any, in units.
    pub from: f64,
    /// How far from the middle they are in short caps.
    pub short_reach: f64,
    /// The size from which they are half a unit in from the ends of the cap, in units.
    pub long: f64,
    /// The size from which they no longer move out, in units.
    pub longest: f64,
}
