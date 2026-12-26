//! Resolved cap parameters: one cap's outlines, dish and edges, in exact numbers.
//!
//! All lengths are millimetres; x runs right, y to the back and z up, from the middle of the foot.
//! A cap that is more than one loft is a list of solids joined by boolean operations, see
//! [`ResolvedCap`].

use glam::{DVec2, DVec3};
use kurbo::Rect;

use super::design::Scoop;

/// Four distances or positions, one per side of a rectangle.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Sides {
    pub left: f64,
    pub right: f64,
    pub front: f64,
    pub back: f64,
}

impl Sides {
    /// The sides of a rectangle of this half size, centred on the origin.
    pub(super) fn centred(half: DVec2) -> Self {
        Self {
            left: -half.x,
            right: half.x,
            front: -half.y,
            back: half.y,
        }
    }

    /// These sides, each moved towards the middle by `by`.
    pub(super) fn inset(self, by: Self) -> Self {
        Self {
            left: self.left + by.left,
            right: self.right - by.right,
            front: self.front + by.front,
            back: self.back - by.back,
        }
    }

    /// The same distance on every side.
    pub(super) fn all(distance: f64) -> Self {
        Self {
            left: distance,
            right: distance,
            front: distance,
            back: distance,
        }
    }

    pub(super) fn lerp(self, to: Self, t: f64) -> Self {
        Self {
            left: lerp(self.left, to.left, t),
            right: lerp(self.right, to.right, t),
            front: lerp(self.front, to.front, t),
            back: lerp(self.back, to.back, t),
        }
    }

    pub(super) fn centre(self) -> DVec2 {
        DVec2::new(self.left + self.right, self.front + self.back) / 2.0
    }

    pub(super) fn rect(self) -> Rect {
        Rect::new(self.left, self.front, self.right, self.back)
    }
}

/// One value per corner of a rectangle, counter-clockwise from the end of its right side.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Corners<T> {
    pub back_right: T,
    pub back_left: T,
    pub front_left: T,
    pub front_right: T,
}

impl<T: Copy> Corners<T> {
    /// The same value at the two back corners, and at the two front corners.
    pub(super) fn paired(back: T, front: T) -> Self {
        Self {
            back_right: back,
            back_left: back,
            front_left: front,
            front_right: front,
        }
    }

    pub(super) fn all(value: T) -> Self {
        Self::paired(value, value)
    }
}

/// One value for the front edge and one for the back edge.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Edges<T> {
    pub front: T,
    pub back: T,
}

/// How a front or back edge leaves its straight line: y moves by `b0 N^2 + b1 N^4 + b2 N^6`, with N
/// the x position in the dish's [`Frame`].
pub type Bow = [f64; 3];

pub(super) fn lerp(from: f64, to: f64, t: f64) -> f64 {
    from + (to - from) * t
}

/// Where a dish polynomial is centred in plan, and what it divides x by.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Frame {
    pub centre: DVec2,
    /// Half the foot's width: N = 1 here.
    pub half: f64,
}

/// The surface of a cap's top, as a height over the plan:
///
/// `z = a0 + a1 Y + a2 Y^2 + a3 Y^3 + a4 Y^4 + c0 N^2 + c1 N^4 + c2 N^6 + t N^2 Y`
///
/// where `Y = y - centre.y` and `N = (x - centre.x) / half`. Measuring x in half widths keeps the
/// coefficients of a similar size from 1u to 10u.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Dish {
    pub frame: Frame,
    /// `a0..a4`: the section from front to back.
    pub along: [f64; 5],
    /// `c0..c2`: the scoop across.
    pub across: [f64; 3],
    /// `t`: the scoop's change of depth towards the back.
    pub twist: f64,
}

/// What a scooped dish is made from.
pub(super) struct ScoopSection {
    pub(super) height: f64,
    pub(super) tilt: f64,
    pub(super) kappa: f64,
    pub(super) depth: f64,
    pub(super) shape: [f64; 3],
}

impl Dish {
    /// A plane through the frame's centre at height `z`.
    pub(super) fn plane(frame: Frame, z: f64, tilt: f64) -> Self {
        Self {
            frame,
            along: [z, tilt, 0.0, 0.0, 0.0],
            across: [0.0; 3],
            twist: 0.0,
        }
    }

    /// A scoop whose depth is reached `edge` mm either side of the middle.
    ///
    /// The change of depth along y rides on the N^2 term only. It is exact at the edge and within
    /// microns in between.
    pub(super) fn scooped(frame: Frame, edge: f64, s: &ScoopSection) -> Self {
        let n2 = (frame.half / edge).powi(2);
        Self {
            across: [
                s.depth * s.shape[0] * n2,
                s.depth * s.shape[1] * n2.powi(2),
                s.depth * s.shape[2] * n2.powi(3),
            ],
            twist: s.depth * s.kappa * n2,
            ..Self::plane(frame, s.height, s.tilt)
        }
    }

    /// The same dish, deeper and lower.
    pub(super) fn deepened(&self, scoop: &Scoop) -> Self {
        let mut dish = Self {
            across: self.across.map(|c| c * scoop.deepen),
            twist: self.twist * scoop.deepen,
            ..*self
        };
        dish.along[0] -= scoop.drop;
        dish
    }

    /// The height over a point in plan.
    #[must_use]
    pub fn z(&self, at: DVec2) -> f64 {
        let y = at.y - self.frame.centre.y;
        let n2 = ((at.x - self.frame.centre.x) / self.frame.half).powi(2);
        let [a0, a1, a2, a3, a4] = self.along;
        let [c0, c1, c2] = self.across;
        a0 + y * (a1 + y * (a2 + y * (a3 + y * a4)))
            + n2 * (c0 + n2 * (c1 + n2 * c2) + self.twist * y)
    }

    /// The height on the middle line, x = `centre.x`.
    #[must_use]
    pub fn middle_z(&self, y: f64) -> f64 {
        self.z(DVec2::new(self.frame.centre.x, y))
    }

    /// How a front or back wall that stands on `foot_y` and has its top edge at `edge_y` leans:
    /// millimetres along y per millimetre of height.
    pub(super) fn lean(&self, foot_y: f64, edge_y: f64) -> f64 {
        (edge_y - foot_y) / self.middle_z(edge_y)
    }

    /// Where a front or back wall that stands on `foot_y` and leans by `lean` meets the dish on
    /// the middle line, from a `guess` of that place.
    ///
    /// The dish is nearly level and the wall nearly upright, so each round divides the error by
    /// about 20: four rounds turn a guess that is 0.2 mm off into a place that is 1 nm off.
    pub(super) fn meets_wall(&self, foot_y: f64, lean: f64, guess: f64) -> f64 {
        (0..4).fold(guess, |y, _| foot_y + lean * self.middle_z(y))
    }

    /// The bow of a front or back top edge at `edge_y`, on a planar wall that stands on `foot_y`:
    /// where the dish is higher than in the middle, the wall has come further. `gain` scales it.
    pub(super) fn bow(&self, foot_y: f64, edge_y: f64, gain: f64) -> Bow {
        let lean = gain * self.lean(foot_y, edge_y);
        let [c0, c1, c2] = self.across;
        let y = edge_y - self.frame.centre.y;
        [lean * (c0 + self.twist * y), lean * c1, lean * c2]
    }
}

/// How far an edge's rounding reaches from the sharp edge into the two faces that meet there.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Bevel {
    /// Down the wall, square to the edge.
    pub wall: f64,
    /// Into the dish, in plan.
    pub dish: f64,
}

impl Bevel {
    pub(super) fn even(setback: f64) -> Self {
        Self {
            wall: setback,
            dish: setback,
        }
    }
}

/// A rectangle in plan with a quarter ellipse at each corner. Its front and back edges, corners
/// included, are bowed in the dish's [`Frame`]; its sides are straight.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RectOutline {
    pub sides: Sides,
    /// Radii along x and y.
    pub corners: Corners<DVec2>,
    pub bow: Edges<Bow>,
}

/// One corner of a [`PolyOutline`], and the side that follows it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PolyVertex {
    /// Where its two sides would meet if it were sharp.
    pub at: DVec2,
    /// Radii along x and y of the quarter ellipse that rounds it.
    pub radii: DVec2,
    /// The bow of the side to the next corner. Always 0 on a side along y.
    pub bow: Bow,
}

/// An L in plan: six corners, counter-clockwise from the front left, joined by sides along x and y.
/// A corner bows with the side along x that it belongs to.
pub type PolyOutline = [PolyVertex; 6];

/// A cap as a loft: straight walls from a foot outline at z = 0 to a top outline that lies on the
/// dish, with the top edge rounded.
#[derive(Debug, Clone, PartialEq)]
pub struct Loft<Outline> {
    pub foot: Outline,
    pub top: Outline,
    pub dish: Dish,
    /// The rounding of the top edge.
    pub bevel: Bevel,
    /// The rounding of the foot edge, up the wall and into the underside. 0: sharp.
    pub foot_bevel: f64,
    /// How far up the finished solid is moved. The dish's heights do not include it.
    pub lift: f64,
}

impl<Outline> Loft<Outline> {
    /// A loft with a sharp foot edge, standing on z = 0.
    pub(super) fn new(foot: Outline, top: Outline, dish: Dish, bevel: Bevel) -> Self {
        Self {
            foot,
            top,
            dish,
            bevel,
            foot_bevel: 0.0,
            lift: 0.0,
        }
    }
}

/// A rectangular cap, or a rectangular part of one.
pub type CapParams = Loft<RectOutline>;

/// An L-shaped cap.
pub type PolyParams = Loft<PolyOutline>;

impl CapParams {
    /// The walls cut at height `z`, as an outline. For caps whose edges are straight.
    pub(super) fn section(&self, z: f64) -> RectOutline {
        let (foot, top) = (&self.foot, &self.top);
        let centre = foot.sides.centre();
        // The top edge's height: the mean over the middles of its sides, as a flat top may tilt.
        let edge = [
            DVec2::new(top.sides.left, centre.y),
            DVec2::new(top.sides.right, centre.y),
            DVec2::new(centre.x, top.sides.front),
            DVec2::new(centre.x, top.sides.back),
        ]
        .map(|at| self.dish.z(at))
        .iter()
        .sum::<f64>()
            / 4.0;
        let t = z / edge;
        let (from, to) = (&foot.corners, &top.corners);
        RectOutline {
            sides: foot.sides.lerp(top.sides, t),
            corners: Corners {
                back_right: from.back_right.lerp(to.back_right, t),
                back_left: from.back_left.lerp(to.back_left, t),
                front_left: from.front_left.lerp(to.front_left, t),
                front_right: from.front_right.lerp(to.front_right, t),
            },
            bow: Edges::default(),
        }
    }

    /// The printed top: the box of the dish inside the rounded edge (mm, y to the back).
    ///
    /// It is the top outline's box less the setback of the bevel. A bow or a steep dish can move
    /// the true surface by a few microns from it.
    #[must_use]
    pub fn top_rect(&self) -> Rect {
        self.top
            .sides
            .rect()
            .inflate(-self.bevel.dish, -self.bevel.dish)
    }
}

impl PolyParams {
    /// The printed top's bounding box, see [`CapParams::top_rect`].
    #[must_use]
    pub fn top_rect(&self) -> Rect {
        let at = self.top.map(|v| v.at);
        let (min, max) = at
            .iter()
            .fold((at[0], at[0]), |(lo, hi), p| (lo.min(*p), hi.max(*p)));
        Rect::new(min.x, min.y, max.x, max.y).inflate(-self.bevel.dish, -self.bevel.dish)
    }
}

/// A capsule along x: a cylinder with round ends, or a sphere if `half` is 0.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Capsule {
    pub centre: DVec3,
    /// Half the length of the cylinder.
    pub half: f64,
    pub radius: f64,
}

/// The direction a [`Prism`] runs in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Axis {
    /// Its outline lies in x and z: a "front" corner is one at the bottom.
    Y,
    /// Its outline lies in x and y.
    Z,
}

/// A straight extrusion of a rounded rectangle, used to cut others with.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Prism {
    pub axis: Axis,
    pub x: [f64; 2],
    pub y: [f64; 2],
    pub z: [f64; 2],
    /// The outline's corner radii.
    pub corners: Corners<f64>,
}

impl Prism {
    /// A box with sharp edges. Its x extents may come in either order.
    pub(super) fn block([x0, x1]: [f64; 2], y: [f64; 2], z: [f64; 2]) -> Self {
        Self {
            axis: Axis::Z,
            x: [x0.min(x1), x0.max(x1)],
            y,
            z,
            corners: Corners::all(0.0),
        }
    }
}

/// How a part joins the parts before it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Op {
    Union,
    Difference,
    Intersect,
}

/// A solid that caps are built from.
#[derive(Debug, Clone, PartialEq)]
pub enum Solid {
    Cap(Box<CapParams>),
    Poly(Box<PolyParams>),
    Capsule(Capsule),
    Prism(Prism),
    /// Several solids combined first, in order.
    Tree(Vec<Part>),
}

impl Solid {
    pub(super) fn cap(cap: CapParams) -> Self {
        Self::Cap(Box::new(cap))
    }
}

/// A solid and how it joins the ones before it. The first of a list is a [`Op::Union`].
#[derive(Debug, Clone, PartialEq)]
pub struct Part {
    pub op: Op,
    pub solid: Solid,
}

impl Part {
    pub(super) fn new(op: Op, solid: Solid) -> Self {
        Self { op, solid }
    }

    /// The first of a list, which the others join.
    pub(super) fn base(solid: Solid) -> Self {
        Self::new(Op::Union, solid)
    }
}

/// Everything a cap's mesh is built from: its parts, combined in order into one or two separate
/// pieces.
#[derive(Debug, Clone, PartialEq)]
pub struct ResolvedCap {
    /// The cap. A single part unless it is a compound.
    pub body: Vec<Part>,
    /// The clear second piece: a window's insert or a relegendable cap's lid. Empty without one.
    pub clear: Vec<Part>,
    /// The index in `body` of the part that the legend is printed on.
    pub legend: usize,
    /// The printed top in plan (mm, y to the back): what a legend's coordinates span.
    pub top_rect: Rect,
}

impl ResolvedCap {
    /// The loft whose dish the legend is printed on: a [`Solid::Cap`] or a [`Solid::Poly`].
    #[must_use]
    pub fn printed(&self) -> &Solid {
        let mut solid = &self.body[self.legend].solid;
        while let Solid::Tree(parts) = solid {
            solid = &parts[0].solid;
        }
        solid
    }
}

impl From<PolyParams> for ResolvedCap {
    fn from(cap: PolyParams) -> Self {
        Self {
            top_rect: cap.top_rect(),
            body: vec![Part::base(Solid::Poly(Box::new(cap)))],
            clear: Vec::new(),
            legend: 0,
        }
    }
}

/// What makes a cap hollow, see [`CapSpec::hollow`](super::spec::CapSpec::hollow).
#[derive(Debug, Clone, PartialEq)]
pub struct Hollow {
    /// What there is no plastic in: one for each loft that stands on the foot.
    pub insides: Vec<Inside>,
    /// The stem and, on long caps, those for a stabiliser.
    pub posts: Vec<Post>,
    pub ribs: Vec<Rib>,
}

/// A loft of either kind, which are the solids that can be hollow.
#[derive(Debug, Clone, PartialEq)]
pub enum AnyLoft {
    Cap(Box<CapParams>),
    Poly(Box<PolyParams>),
}

impl AnyLoft {
    /// This solid, if it is a loft.
    pub(super) fn of(solid: &Solid) -> Option<Self> {
        match solid {
            Solid::Cap(cap) => Some(Self::Cap(cap.clone())),
            Solid::Poly(cap) => Some(Self::Poly(cap.clone())),
            Solid::Capsule(_) | Solid::Prism(_) | Solid::Tree(_) => None,
        }
    }
}

/// The inside of a loft.
#[derive(Debug, Clone, PartialEq)]
pub struct Inside {
    /// Its walls and roof, open at the foot.
    pub loft: AnyLoft,
    /// The height from which a legend's plastic lines it.
    pub lining: f64,
    /// Whether its roof is under a legend, whose plastic the cap's own shows through there.
    pub is_under_legend: bool,
}

/// A stem: a round post with a cross through all of it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Post {
    /// Its middle in plan.
    pub at: DVec2,
    /// Height of its lower end.
    pub foot: f64,
    pub radius: f64,
    /// Half the length of the cross's arms, tip to tip, and half their width.
    pub cross: DVec2,
    /// Its upper end follows this, inside the roof.
    pub top: Dish,
}

/// A rib between a stem and a wall, by its corners. Each corner of the top is over that of the foot
/// with the same place in the list, counter-clockwise from above.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Rib {
    pub foot: [DVec3; 4],
    pub top: [DVec3; 4],
}
