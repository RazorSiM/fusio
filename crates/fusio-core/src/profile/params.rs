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
    pub(crate) fn all(distance: f64) -> Self {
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

/// How a left or right edge leaves its straight line: x moves by `s0 Y + s1 Y^2 + s2 Y^3 + s3 Y^4`,
/// with `Y = y - centre.y` in the dish's [`Frame`].
pub type Sway = [f64; 4];

/// One value for the left edge and one for the right edge.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Flanks<T> {
    pub left: T,
    pub right: T,
}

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

/// A hollow like that of a sphere. A longer top has the same hollow, stretched to its length.
///
/// It rises over its lowest point by `R (1 - sqrt(1 - U^2 - V^2))`, with
/// `U = (x - centre.x) / (R stretch.x)` and `V = (y - centre.y - middle) / (R stretch.y)` in the
/// dish's [`Frame`]. A sphere that is tilted is a sphere all the same: a tilt only moves its lowest
/// point.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Bowl {
    /// How far its lowest point is behind the frame's centre.
    pub middle: f64,
    /// The radius of the sphere.
    pub radius: f64,
    /// How many times longer than that of a sphere it is, along x and along y.
    pub stretch: DVec2,
}

impl Bowl {
    /// `U` and `V` of a place in plan, from the frame's centre.
    pub(crate) fn share(&self, off: DVec2) -> DVec2 {
        (off - DVec2::Y * self.middle) / (self.stretch * self.radius)
    }

    /// How far it rises over its lowest point.
    fn rise(&self, off: DVec2) -> f64 {
        self.radius * (1.0 - (1.0 - self.share(off).length_squared()).sqrt())
    }
}

/// The surface of a cap's top, as a height over the plan:
///
/// `z = a0 + a1 Y + a2 Y^2 + a3 Y^3 + a4 Y^4 + c0 N^2 + c1 N^4 + c2 N^6 + t N^2 Y`
///
/// where `Y = y - centre.y` and `N = (x - centre.x) / half`, and over that its [`Bowl`], if it has
/// one. Measuring x in half widths keeps the coefficients of a similar size from 1u to 10u.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Dish {
    pub frame: Frame,
    /// `a0..a4`: the section from front to back.
    pub along: [f64; 5],
    /// `c0..c2`: the scoop across.
    pub across: [f64; 3],
    /// `t`: the scoop's change of depth towards the back.
    pub twist: f64,
    /// The hollow of a spherical top.
    pub bowl: Option<Bowl>,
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
            bowl: None,
        }
    }

    /// A spherical hollow that is stretched along x and y, with a height and a slope towards the back
    /// over the frame's centre.
    pub(super) fn spherical(
        frame: Frame,
        height: f64,
        tilt: f64,
        radius: f64,
        stretch: DVec2,
    ) -> Self {
        // The slope is that of a circle at the angle whose sine is V, `stretch.y` times flatter.
        let rise = tilt * stretch.y;
        let bowl = Bowl {
            middle: -radius * stretch.y * rise / rise.hypot(1.0),
            radius,
            stretch,
        };
        Self {
            bowl: Some(bowl),
            ..Self::plane(frame, height - bowl.rise(DVec2::ZERO), 0.0)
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

    /// The slope towards the back over the frame's centre.
    pub(super) fn tilt(&self) -> f64 {
        let bowl = self.bowl.map_or(0.0, |bowl| {
            let v = bowl.share(DVec2::ZERO).y;
            v / ((1.0 - v * v).sqrt() * bowl.stretch.y)
        });
        self.along[1] + bowl
    }

    /// The same dish, deeper and lower.
    pub(super) fn deepened(&self, scoop: &Scoop) -> Self {
        if let Some(bowl) = self.bowl {
            return Self::spherical(
                self.frame,
                self.z(self.frame.centre) - scoop.drop,
                self.tilt(),
                bowl.radius / scoop.deepen,
                bowl.stretch,
            );
        }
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
        let z = a0
            + y * (a1 + y * (a2 + y * (a3 + y * a4)))
            + n2 * (c0 + n2 * (c1 + n2 * c2) + self.twist * y);
        match &self.bowl {
            Some(bowl) => z + bowl.rise(at - self.frame.centre),
            None => z,
        }
    }

    /// The height on the middle line, x = `centre.x`.
    #[must_use]
    pub fn middle_z(&self, y: f64) -> f64 {
        self.z(DVec2::new(self.frame.centre.x, y))
    }

    /// Where a front or back wall meets the dish on the middle line, from a `guess` of that place.
    ///
    /// The dish is nearly level and the wall nearly upright, so each round divides the error by
    /// about 20: four rounds turn a guess that is 0.2 mm off into a place that is 1 nm off.
    pub(super) fn meets(&self, wall: &Wall, guess: f64) -> f64 {
        (0..4).fold(guess, |y, _| wall.at(self.middle_z(y)))
    }

    /// The bow of a front or back top edge at `edge_y` on this wall: where the dish is higher than in
    /// the middle, the wall has come further. `gain` scales it. The edge reaches to `half` a width on
    /// either side.
    pub(super) fn bow(&self, wall: &Wall, edge_y: f64, half: f64, gain: f64) -> Bow {
        let lean = gain * wall.lean_at_top();
        if self.bowl.is_some() {
            let centre = self.frame.centre.x;
            let middle = self.middle_z(edge_y);
            // As a polynomial through three places. In between it is within a micron.
            return through([1.0, 2.0, 3.0].map(|third| {
                let off = half * third / 3.0;
                let n2 = (off / self.frame.half).powi(2);
                let rise = self.z(DVec2::new(centre + off, edge_y)) - middle;
                (n2, lean * rise / n2)
            }));
        }
        let [c0, c1, c2] = self.across;
        let y = edge_y - self.frame.centre.y;
        [lean * (c0 + self.twist * y), lean * c1, lean * c2]
    }

    /// The sway of a left or right top edge at `edge_x` on this wall, from where the edge is over the
    /// frame's centre line. It reaches to `half` a length to the front and to the back.
    pub(super) fn sway(&self, wall: &Wall, edge_x: f64, half: f64) -> Sway {
        let lean = wall.lean_at_top();
        let centre = self.frame.centre.y;
        let z = |off: f64| self.z(DVec2::new(edge_x, centre + off));
        let middle = z(0.0);
        // Through the ends and half way to them: what the two sides share, and what sets them apart.
        let [near, far] = [half / 2.0, half].map(|off| {
            let [back, front] = [z(off), z(-off)].map(|z| lean * (z - middle));
            let square = off * off;
            let even = f64::midpoint(back, front) / square;
            let odd = (back - front) / 2.0 / off;
            (square, even, odd)
        });
        let slope = |near_value: f64, far_value: f64| (far_value - near_value) / (far.0 - near.0);
        let (even, odd) = (slope(near.1, far.1), slope(near.2, far.2));
        [near.2 - odd * near.0, near.1 - even * near.0, odd, even]
    }
}

/// How far an edge sways at a place along it, from the frame's centre.
pub(crate) fn swayed([s0, s1, s2, s3]: &Sway, y: f64) -> f64 {
    y * (s0 + y * (s1 + y * (s2 + y * s3)))
}

/// The coefficients of `c0 + c1 t + c2 t^2` through three places, each `t` and the value there.
fn through([(t0, v0), (t1, v1), (t2, v2)]: [(f64, f64); 3]) -> [f64; 3] {
    let first = (v1 - v0) / (t1 - t0);
    let second = ((v2 - v1) / (t2 - t1) - first) / (t2 - t0);
    [
        v0 - first * t0 + second * t0 * t1,
        first - second * (t0 + t1),
        second,
    ]
}

/// A wall in section on its middle line: a place along x or y for every height.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Wall {
    /// Where it stands.
    pub(super) foot: f64,
    /// How far the straight line from its foot to its top edge goes for each millimetre of height.
    pub(super) lean: f64,
    /// The height of its top edge.
    pub(super) top: f64,
    /// How far it is from that line half way up. Positive to the back or to the right.
    pub(super) bulge: f64,
}

impl Wall {
    /// The wall from a foot to a top edge at a height.
    pub(super) fn new(foot: f64, edge: f64, top: f64, bulge: f64) -> Self {
        Self {
            foot,
            lean: (edge - foot) / top,
            top,
            bulge,
        }
    }

    /// Where it is at a height.
    pub(super) fn at(&self, z: f64) -> f64 {
        let share = z / self.top;
        self.foot + self.lean * z + bulged(share) * self.bulge
    }

    /// How it leans at its top edge.
    pub(super) fn lean_at_top(&self) -> f64 {
        self.lean - 4.0 * self.bulge / self.top
    }

    /// How far its part up to a height bulges.
    pub(super) fn bulge_up_to(&self, z: f64) -> f64 {
        self.bulge * (z / self.top).powi(2)
    }
}

/// How much of its bulge a wall has at a share of its height: all of it half way up, none at the
/// ends. That is within 0.02 mm of an arc.
pub(crate) fn bulged(share: f64) -> f64 {
    4.0 * share * (1.0 - share)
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
/// included, are bowed in the dish's [`Frame`], and so do its sides sway.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RectOutline {
    pub sides: Sides,
    /// Radii along x and y.
    pub corners: Corners<DVec2>,
    pub bow: Edges<Bow>,
    pub sway: Flanks<Sway>,
}

impl RectOutline {
    /// One with straight edges.
    pub(super) fn straight(sides: Sides, corners: Corners<DVec2>) -> Self {
        Self {
            sides,
            corners,
            bow: Edges::default(),
            sway: Flanks::default(),
        }
    }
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
    /// The sway of the side to the next corner. Always 0 on a side along x.
    pub sway: Sway,
}

/// An L in plan: six corners, counter-clockwise from the front left, joined by sides along x and y.
/// A corner bows and sways with the sides that it belongs to.
pub type PolyOutline = [PolyVertex; 6];

/// A cap as a loft: walls from a foot outline at z = 0 to a top outline that lies on the dish, with
/// the top edge rounded. The walls are straight, or bulge a little on their way up.
#[derive(Debug, Clone, PartialEq)]
pub struct Loft<Outline> {
    pub foot: Outline,
    pub top: Outline,
    pub dish: Dish,
    /// How far the walls on each side are out from a straight one half way up. 0: straight.
    pub bulge: Sides,
    /// The rounding of the top edge.
    pub bevel: Bevel,
    /// The rounding of the foot edge, up the wall and into the underside. 0: sharp.
    pub foot_bevel: f64,
    /// How far up the finished solid is moved. The dish's heights do not include it.
    pub lift: f64,
}

impl<Outline> Loft<Outline> {
    /// A loft with straight walls and a sharp foot edge, standing on z = 0.
    pub(super) fn new(foot: Outline, top: Outline, dish: Dish, bevel: Bevel) -> Self {
        Self {
            foot,
            top,
            dish,
            bulge: Sides::all(0.0),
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
    /// The walls cut at height `z`, as an outline. For caps whose edges and walls are straight.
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
        RectOutline::straight(
            foot.sides.lerp(top.sides, t),
            Corners {
                back_right: from.back_right.lerp(to.back_right, t),
                back_left: from.back_left.lerp(to.back_left, t),
                front_left: from.front_left.lerp(to.front_left, t),
                front_right: from.front_right.lerp(to.front_right, t),
            },
        )
    }

    /// The box round the top outline: its own sides, and as far as those sway out.
    #[must_use]
    pub fn top_box(&self) -> Rect {
        let sides = self.top_rect().inflate(self.bevel.dish, self.bevel.dish);
        if self.top.sway == Flanks::default() {
            return sides;
        }
        let Sides {
            left,
            right,
            front,
            back,
        } = self.top.sides;
        let Flanks { left: l, right: r } = &self.top.sway;
        let at = |sway, y: f64| swayed(sway, y - self.dish.frame.centre.y);
        [front, back]
            .iter()
            .map(|&y| Rect::new(left + at(l, y), y, right + at(r, y), y))
            .fold(sides, |all, end| all.union(end))
    }

    /// How far the sides of the top sway inwards at the most.
    #[must_use]
    pub fn narrowing(&self) -> f64 {
        let Flanks { left, right } = &self.top.sway;
        let centre = self.dish.frame.centre.y;
        let ends = [self.top.sides.front, self.top.sides.back].map(|y| y - centre);
        let inwards = ends.map(|y| swayed(left, y).max(-swayed(right, y)));
        inwards.into_iter().fold(0.0, f64::max)
    }

    /// The printed top: the box of the dish inside the rounded edge (mm, y to the back).
    ///
    /// It is the top outline's box less the setback of the bevel. A bow or a steep dish can move
    /// the true surface by a few microns from it. Tops whose sides sway are up to half a millimetre
    /// wider at one end and narrower at the other.
    #[must_use]
    pub fn top_rect(&self) -> Rect {
        self.top
            .sides
            .rect()
            .inflate(-self.bevel.dish, -self.bevel.dish)
    }
}

impl PolyParams {
    /// How far the sides of the top sway inwards at the most.
    pub(crate) fn narrowing(&self) -> f64 {
        let n = self.top.len();
        let centre = self.dish.frame.centre.y;
        let sides = self.top.iter().enumerate();
        let inwards = sides.flat_map(|(i, side)| {
            // Going round counter-clockwise, sides to the back are on the right.
            let next = self.top[(i + 1) % n].at;
            let out = (next.y - side.at.y).signum();
            [side.at.y, next.y].map(|y| -out * swayed(&side.sway, y - centre))
        });
        inwards.fold(0.0, f64::max)
    }

    /// The box round the top outline: its corners, and as far as its sides sway out.
    #[must_use]
    pub fn top_box(&self) -> Rect {
        let sides = self.top_rect().inflate(self.bevel.dish, self.bevel.dish);
        let n = self.top.len();
        let centre = self.dish.frame.centre.y;
        let ends = self.top.iter().enumerate().flat_map(|(i, side)| {
            [side.at, self.top[(i + 1) % n].at]
                .map(|end| (end.x + swayed(&side.sway, end.y - centre), end.y))
        });
        let ends = ends.filter(|(x, _)| *x < sides.x0 || *x > sides.x1);
        ends.map(|end| Rect::from_points(end, end))
            .fold(sides, |all, end| all.union(end))
    }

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
