//! The surface of a cap as analytic pieces, with exact normals: walls, rounded edges and dish.
//!
//! A [`CapSurface`] is the surface of a [`Loft`]: rulings run from the foot outline up to the top
//! outline, which lies on the dish. They are straight, or bulge outwards on their way. An arc that is
//! tangent to the wall and to the dish rounds the top edge, and one between the wall and the underside
//! rounds a lid's foot edge.
//!
//! Everything is addressed by the way round the outline: a parameter `u` that counts its pieces,
//! counter-clockwise. Corner `i` is `2i..2i + 1`, the side after it `2i + 1..2i + 2`. A rectangle
//! starts at its front left corner and has 8 pieces, an L has 12.
//!
//! [`CapSurface::rib`] works out all that depends on `u` alone, once. The points up a [`Rib`] are
//! then cheap, however many are taken.

use std::f64::consts::FRAC_PI_2;
use std::ops::{Add, Mul, Sub};

use glam::{DVec2, DVec3, FloatExt, Vec3Swizzles};
use kurbo::Rect;

use crate::profile::params::{
    Bevel, Bow, CapParams, Dish, Frame, Loft, PolyParams, PolyVertex, RectOutline, Sides, Sway,
    bulged, swayed,
};

/// A point of a surface.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SurfacePoint {
    pub at: DVec3,
    /// The outward unit normal.
    pub normal: DVec3,
}

/// A value that changes along the outline, with its derivative by `u`.
#[derive(Debug, Clone, Copy)]
struct Moving<T> {
    now: T,
    rate: T,
}

impl<T: Add<Output = T>> Add for Moving<T> {
    type Output = Self;

    fn add(self, other: Self) -> Self {
        Self {
            now: self.now + other.now,
            rate: self.rate + other.rate,
        }
    }
}

impl<T: Sub<Output = T>> Sub for Moving<T> {
    type Output = Self;

    fn sub(self, other: Self) -> Self {
        Self {
            now: self.now - other.now,
            rate: self.rate - other.rate,
        }
    }
}

impl<T: Copy + Add<Output = T> + Mul<f64, Output = T>> Mul<Moving<f64>> for Moving<T> {
    type Output = Self;

    fn mul(self, by: Moving<f64>) -> Self {
        Self {
            now: self.now * by.now,
            rate: self.rate * by.now + self.now * by.rate,
        }
    }
}

impl<T: Copy + Add<Output = T> + Mul<f64, Output = T>> Moving<T> {
    /// The same value with the mean of two rates, for a joint of two pieces.
    fn joined(self, other: Self) -> Self {
        Self {
            now: self.now,
            rate: (self.rate + other.rate) * 0.5,
        }
    }
}

impl Moving<f64> {
    fn fixed(now: f64) -> Self {
        Self { now, rate: 0.0 }
    }
}

impl Moving<DVec3> {
    fn dot(self, other: Self) -> Moving<f64> {
        Moving {
            now: self.now.dot(other.now),
            rate: self.rate.dot(other.now) + self.now.dot(other.rate),
        }
    }

    fn cross(self, other: Self) -> Self {
        Self {
            now: self.now.cross(other.now),
            rate: self.rate.cross(other.now) + self.now.cross(other.rate),
        }
    }

    /// `length / |self|`.
    fn into_length(self, length: f64) -> Moving<f64> {
        let now = length / self.now.length();
        Moving {
            now,
            rate: -now * self.now.dot(self.rate) / self.now.length_squared(),
        }
    }

    fn unit(self) -> Self {
        self * self.into_length(1.0)
    }

    /// Its part in plan.
    fn flat(self) -> Self {
        Self {
            now: self.now.with_z(0.0),
            rate: self.rate.with_z(0.0),
        }
    }
}

/// A place on a curve, with the curve's first two derivatives by `u`.
#[derive(Debug, Clone, Copy)]
struct Jet<T> {
    at: T,
    first: T,
    second: T,
}

impl Jet<DVec3> {
    fn place(self) -> Moving<DVec3> {
        Moving {
            now: self.at,
            rate: self.first,
        }
    }

    /// The unit vector along the curve.
    fn direction(self) -> Moving<DVec3> {
        Moving {
            now: self.first,
            rate: self.second,
        }
        .unit()
    }
}

/// `c0 n^2 + c1 n^4 + c2 n^6` and its first two derivatives by `n`.
fn even_polynomial([c0, c1, c2]: [f64; 3], n: f64) -> [f64; 3] {
    let n2 = n * n;
    [
        n2 * (c0 + n2 * (c1 + n2 * c2)),
        n * (2.0 * c0 + n2 * (4.0 * c1 + n2 * 6.0 * c2)),
        2.0 * c0 + n2 * (12.0 * c1 + n2 * 30.0 * c2),
    ]
}

/// The partial derivatives of a dish's height.
struct Slopes {
    x: f64,
    y: f64,
    xx: f64,
    xy: f64,
    yy: f64,
}

impl Dish {
    fn slopes(&self, at: DVec2) -> Slopes {
        let half = self.frame.half;
        let n = (at.x - self.frame.centre.x) / half;
        let y = at.y - self.frame.centre.y;
        let [_, a1, a2, a3, a4] = self.along;
        let [_, across, across_twice] = even_polynomial(self.across, n);
        let slopes = Slopes {
            x: (across + 2.0 * self.twist * n * y) / half,
            y: a1 + y * (2.0 * a2 + y * (3.0 * a3 + y * 4.0 * a4)) + self.twist * n * n,
            xx: (across_twice + 2.0 * self.twist * y) / (half * half),
            xy: 2.0 * self.twist * n / half,
            yy: 2.0 * a2 + y * (6.0 * a3 + y * 12.0 * a4),
        };
        let Some(bowl) = &self.bowl else {
            return slopes;
        };
        // R (1 - w), with w^2 = 1 - U^2 - V^2.
        let share = bowl.share(at - self.frame.centre);
        let w = (1.0 - share.length_squared()).sqrt();
        let steep = share / (bowl.stretch * w);
        let flat = 1.0 / (bowl.stretch * bowl.stretch * bowl.radius * w);
        Slopes {
            x: slopes.x + steep.x,
            y: slopes.y + steep.y,
            xx: slopes.xx + flat.x + steep.x * steep.x / (bowl.radius * w),
            xy: slopes.xy + steep.x * steep.y / (bowl.radius * w),
            yy: slopes.yy + flat.y + steep.y * steep.y / (bowl.radius * w),
        }
    }

    /// A curve in plan, raised onto the dish.
    fn raise(&self, plan: Jet<DVec2>) -> Jet<DVec3> {
        let slope = self.slopes(plan.at);
        let gradient = DVec2::new(slope.x, slope.y);
        let (d, dd) = (plan.first, plan.second);
        let bend = slope.xx * d.x * d.x + 2.0 * slope.xy * d.x * d.y + slope.yy * d.y * d.y;
        Jet {
            at: plan.at.extend(self.z(plan.at)),
            first: d.extend(gradient.dot(d)),
            second: dd.extend(gradient.dot(dd) + bend),
        }
    }

    /// The place on the dish straight over or under one that moves.
    fn under(&self, place: Moving<DVec3>) -> Moving<DVec3> {
        let plan = Jet {
            at: place.now.xy(),
            first: place.rate.xy(),
            second: DVec2::ZERO,
        };
        self.raise(plan).place()
    }

    /// The upward normal, with no particular length, at a place that moves along the dish.
    fn normal(&self, at: Moving<DVec3>) -> Moving<DVec3> {
        let slope = self.slopes(at.now.xy());
        let (dx, dy) = (at.rate.x, at.rate.y);
        Moving {
            now: DVec3::new(-slope.x, -slope.y, 1.0),
            rate: -DVec3::new(
                slope.xx * dx + slope.xy * dy,
                slope.xy * dx + slope.yy * dy,
                0.0,
            ),
        }
    }
}

/// One piece of an outline in plan, before it is bowed.
#[derive(Debug, Clone, Copy)]
enum Run {
    /// A quarter ellipse: `centre + from cos + to sin`.
    Corner {
        centre: DVec2,
        from: DVec2,
        to: DVec2,
    },
    Side {
        from: DVec2,
        to: DVec2,
    },
}

/// One piece of an outline, and how it is bowed and sways.
#[derive(Debug, Clone, Copy)]
struct Piece {
    run: Run,
    bow: Bow,
    /// How it sways, if it does.
    sway: Option<Swaying>,
}

/// How a corner or a side along y sways.
#[derive(Debug, Clone, Copy)]
struct Swaying {
    by: Sway,
    /// For a side: where it begins and ends along y before its ends are bowed. That is where its
    /// corners sway by.
    span: Option<[f64; 2]>,
}

impl Piece {
    fn jet(&self, t: f64, frame: &Frame) -> Jet<DVec2> {
        let mut jet = match self.run {
            Run::Corner { centre, from, to } => {
                let (sin, cos) = (FRAC_PI_2 * t).sin_cos();
                let arm = from * cos + to * sin;
                Jet {
                    at: centre + arm,
                    first: (to * cos - from * sin) * FRAC_PI_2,
                    second: -arm * FRAC_PI_2 * FRAC_PI_2,
                }
            }
            Run::Side { from, to } => Jet {
                at: from.lerp(to, t),
                first: to - from,
                second: DVec2::ZERO,
            },
        };
        if let Some(Swaying { by, span }) = self.sway {
            // Along y, with its first two derivatives.
            let [y, first, second] = match span {
                Some([from, to]) => [from.lerp(to, t), to - from, 0.0],
                None => [jet.at.y, jet.first.y, jet.second.y],
            };
            let y = y - frame.centre.y;
            let [s0, s1, s2, s3] = by;
            let slope = s0 + y * (2.0 * s1 + y * (3.0 * s2 + y * 4.0 * s3));
            let bend = 2.0 * s1 + y * (6.0 * s2 + y * 12.0 * s3);
            jet.at.x += swayed(&by, y);
            jet.first.x += slope * first;
            jet.second.x += bend * first * first + slope * second;
        }
        let n = (jet.at.x - frame.centre.x) / frame.half;
        let [bow, by_n, by_n_twice] = even_polynomial(self.bow, n);
        let step = jet.first.x / frame.half;
        jet.at.y += bow;
        jet.first.y += by_n * step;
        jet.second.y += by_n_twice * step * step + by_n * jet.second.x / frame.half;
        jet
    }
}

/// The pieces of a closed outline: every corner and the side after it.
fn pieces(outline: &[PolyVertex], frame: &Frame) -> Vec<Piece> {
    let n = outline.len();
    let along = |i: usize| (outline[(i + 1) % n].at - outline[i % n].at).normalize();
    let runs_across = |i: usize| along(i).x.abs() > 0.5;
    let swaying = |i: usize, span| {
        let by = outline[i].sway;
        by.iter()
            .any(|part| *part != 0.0)
            .then_some(Swaying { by, span })
    };
    let corner = |i: usize| {
        let (i, before) = (i % n, (i + n - 1) % n);
        let PolyVertex { at, radii, .. } = outline[i];
        let reach = |direction: DVec2| direction * direction.abs().dot(radii);
        let (arriving, leaving) = (reach(along(before)), reach(along(i)));
        Piece {
            run: Run::Corner {
                centre: at - arriving + leaving,
                from: -leaving,
                to: arriving,
            },
            bow: outline[if runs_across(i) { i } else { before }].bow,
            sway: swaying(if runs_across(i) { before } else { i }, None),
        }
    };
    let straight = |piece: Piece| Piece {
        bow: Bow::default(),
        ..piece
    };
    let side = |i: usize| {
        // A side across is bowed as a whole, between corners that sway. One along y just joins the
        // corners where they are, and sways as a whole.
        let ends = if runs_across(i) {
            [straight(corner(i)), straight(corner(i + 1))]
        } else {
            [corner(i), corner(i + 1)]
        };
        let [from, to] = [ends[0].jet(1.0, frame).at, ends[1].jet(0.0, frame).at];
        let sway = if runs_across(i) {
            None
        } else {
            let plain = |corner: Piece, t| {
                let plain = Piece {
                    sway: None,
                    ..straight(corner)
                };
                plain.jet(t, frame).at
            };
            swaying(i, Some([plain(ends[0], 1.0).y, plain(ends[1], 0.0).y]))
        };
        // What sways starts from the straight side.
        let x = |end: DVec2| {
            if sway.is_some() {
                outline[i].at.x
            } else {
                end.x
            }
        };
        Piece {
            run: Run::Side {
                from: from.with_x(x(from)),
                to: to.with_x(x(to)),
            },
            bow: outline[i].bow,
            sway,
        }
    };
    (0..n).flat_map(|i| [corner(i), side(i)]).collect()
}

/// A rectangle's corners, counter-clockwise from the front left.
fn rect_corners(outline: &RectOutline) -> [PolyVertex; 4] {
    let (sides, corners, bow) = (&outline.sides, &outline.corners, &outline.bow);
    let sway = &outline.sway;
    let vertex = |x, y, radii| PolyVertex {
        at: DVec2::new(x, y),
        radii,
        bow: Bow::default(),
        sway: Sway::default(),
    };
    let across = |bow, vertex| PolyVertex { bow, ..vertex };
    let along = |sway, vertex| PolyVertex { sway, ..vertex };
    [
        across(
            bow.front,
            vertex(sides.left, sides.front, corners.front_left),
        ),
        along(
            sway.right,
            vertex(sides.right, sides.front, corners.front_right),
        ),
        across(
            bow.back,
            vertex(sides.right, sides.back, corners.back_right),
        ),
        along(sway.left, vertex(sides.left, sides.back, corners.back_left)),
    ]
}

/// How far each piece of a wall bulges half way up, and which way: at the start of the piece and at
/// its end. Round a corner it goes from one to the other as the ellipse does. `None` if no wall
/// bulges.
fn bulges(outline: &[PolyVertex], bulge: &Sides) -> Option<Vec<[DVec3; 2]>> {
    if *bulge == Sides::all(0.0) {
        return None;
    }
    let n = outline.len();
    let side = |i: usize| {
        let out = -(outline[(i + 1) % n].at - outline[i % n].at)
            .normalize()
            .perp();
        let by = match (out.x > 0.5, out.x < -0.5, out.y > 0.5) {
            (true, ..) => bulge.right,
            (_, true, _) => bulge.left,
            (_, _, true) => bulge.back,
            _ => bulge.front,
        };
        (out * by).extend(0.0)
    };
    let pieces = (0..n).flat_map(|i| [[side(i + n - 1), side(i)], [side(i); 2]]);
    Some(pieces.collect())
}

/// The rounding of an edge: the conic from one face to the other that leaves both along their
/// tangents, which meet in the sharp edge. A circle's arc if it reaches equally far into both.
#[derive(Debug, Clone, Copy)]
struct Rounding {
    from: Moving<DVec3>,
    edge: Moving<DVec3>,
    to: Moving<DVec3>,
    /// How strongly the edge pulls the arc: the sine of half the angle between the faces.
    pull: Moving<f64>,
}

impl Rounding {
    fn new(from: Moving<DVec3>, edge: Moving<DVec3>, to: Moving<DVec3>) -> Self {
        let cos = (from - edge).unit().dot((to - edge).unit());
        let pull = ((1.0 - cos.now) / 2.0).sqrt();
        Self {
            from,
            edge,
            to,
            pull: Moving {
                now: pull,
                rate: -cos.rate / (4.0 * pull),
            },
        }
    }

    fn joined(self, other: Self) -> Self {
        Self {
            from: self.from.joined(other.from),
            edge: self.edge.joined(other.edge),
            to: self.to.joined(other.to),
            pull: self.pull.joined(other.pull),
        }
    }

    /// The point at `t`, from 0 to 1.
    fn at(&self, t: f64) -> DVec3 {
        let (a, b, c) = (
            (1.0 - t).powi(2),
            2.0 * t * (1.0 - t) * self.pull.now,
            t * t,
        );
        (self.from.now * a + self.edge.now * b + self.to.now * c) / (a + b + c)
    }

    /// The point at `t` and the unit normal there, on the right of the arc for someone who walks
    /// it with the way of `u` ahead: outside if the arc goes up.
    fn point(&self, t: f64) -> SurfacePoint {
        let at = self.at(t);
        let (a, b, c) = ((1.0 - t).powi(2), 2.0 * t * (1.0 - t), t * t);
        let (from, edge, to, pull) = (&self.from, &self.edge, &self.to, &self.pull);
        // The derivatives of the quotient, times its denominator: only their directions count.
        let around =
            from.rate * a + (edge.rate * pull.now + (edge.now - at) * pull.rate) * b + to.rate * c;
        let up = (at - from.now) * (1.0 - t)
            + (edge.now - at) * pull.now * (1.0 - 2.0 * t)
            + (to.now - at) * t;
        SurfacePoint {
            at,
            normal: around.cross(up).normalize(),
        }
    }

    /// `n + 1` values of `t` from 0 to 1 whose points are an even way apart along the arc.
    fn even_steps(&self, n: usize) -> Vec<f64> {
        /// Chords that stand for the arc when its length is measured.
        const CHORDS: usize = 64;
        let mut lengths = [0.0; CHORDS + 1];
        let mut last = self.from.now;
        for i in 1..=CHORDS {
            let next = self.at(i as f64 / CHORDS as f64);
            lengths[i] = lengths[i - 1] + last.distance(next);
            last = next;
        }
        let mut chord = 0;
        (0..=n)
            .map(|step| {
                let goal = lengths[CHORDS] * step as f64 / n as f64;
                while chord + 1 < CHORDS && lengths[chord + 1] < goal {
                    chord += 1;
                }
                let [start, end] = [lengths[chord], lengths[chord + 1]];
                (chord as f64 + (goal - start) / (end - start)) / CHORDS as f64
            })
            .collect()
    }
}

/// How far to go along a unit `ruling` to be `setback` from the edge it ends at, measured square to
/// the edge.
fn along_ruling(setback: f64, ruling: Moving<DVec3>, edge: Moving<DVec3>) -> Moving<f64> {
    ruling.cross(edge).into_length(setback)
}

/// The surface along one ruling: up the wall and over the rounded edges.
#[derive(Debug, Clone, Copy)]
pub struct Rib {
    foot: Moving<DVec3>,
    edge: Moving<DVec3>,
    /// How far out from the straight line between the two the wall is half way up, if it bulges.
    bulge: Option<Moving<DVec3>>,
    bevel: Rounding,
    foot_bevel: Option<Rounding>,
    /// Where the wall begins and ends between the rounded edges, as shares of the ruling.
    wall_span: [f64; 2],
}

impl Rib {
    /// The same rib with the mean of two pieces' rates: at a joint they step, as a short corner
    /// meets a long side.
    fn joined(self, other: Self) -> Self {
        Self {
            foot: self.foot.joined(other.foot),
            edge: self.edge.joined(other.edge),
            bulge: self.bulge.zip(other.bulge).map(|(a, b)| a.joined(b)),
            bevel: self.bevel.joined(other.bevel),
            foot_bevel: self
                .foot_bevel
                .zip(other.foot_bevel)
                .map(|(a, b)| a.joined(b)),
            wall_span: self.wall_span,
        }
    }

    /// The wall from 0, at the foot or where its rounded edge ends, to 1, where the bevel begins.
    #[must_use]
    pub fn wall(&self, t: f64) -> SurfacePoint {
        let [from, to] = self.wall_span;
        let share = from.lerp(to, t);
        let mut at = self.foot.now.lerp(self.edge.now, share);
        let mut around = self.foot.rate.lerp(self.edge.rate, share);
        let mut up = self.edge.now - self.foot.now;
        if let Some(bulge) = self.bulge {
            at += bulge.now * bulged(share);
            around += bulge.rate * bulged(share);
            up += bulge.now * (4.0 - 8.0 * share);
        }
        SurfacePoint {
            at,
            normal: around.cross(up).normalize(),
        }
    }

    /// The rounded top edge from 0, at the wall, to 1, at the dish.
    #[must_use]
    pub fn bevel(&self, t: f64) -> SurfacePoint {
        self.bevel.point(t)
    }

    /// `n + 1` values for [`Rib::bevel`] from 0 to 1, evenly spread over its length.
    #[must_use]
    pub fn bevel_steps(&self, n: usize) -> Vec<f64> {
        self.bevel.even_steps(n)
    }

    /// Where the bevel ends and the dish begins, in plan.
    #[must_use]
    pub fn rim(&self) -> DVec2 {
        self.bevel.to.now.xy()
    }

    /// The rounded foot edge from 0, at the wall, to 1, at the underside. `None` if it is sharp.
    #[must_use]
    pub fn foot_bevel(&self, t: f64) -> Option<SurfacePoint> {
        self.foot_bevel.map(|arc| {
            let point = arc.point(t);
            SurfacePoint {
                // This arc goes down.
                normal: -point.normal,
                ..point
            }
        })
    }
}

/// The surface of a [`Loft`], without its lift.
#[derive(Debug, Clone)]
pub struct CapSurface {
    foot: Vec<Piece>,
    top: Vec<Piece>,
    bulge: Option<Vec<[DVec3; 2]>>,
    dish: Dish,
    bevel: Bevel,
    foot_bevel: f64,
}

impl From<&CapParams> for CapSurface {
    fn from(cap: &CapParams) -> Self {
        Self::new(cap, rect_corners)
    }
}

impl From<&PolyParams> for CapSurface {
    fn from(cap: &PolyParams) -> Self {
        Self::new(cap, |outline| *outline)
    }
}

impl CapSurface {
    fn new<Outline, const N: usize>(
        loft: &Loft<Outline>,
        corners: impl Fn(&Outline) -> [PolyVertex; N],
    ) -> Self {
        let outline = |outline| pieces(&corners(outline), &loft.dish.frame);
        Self {
            foot: outline(&loft.foot),
            top: outline(&loft.top),
            bulge: bulges(&corners(&loft.foot), &loft.bulge),
            dish: loft.dish,
            bevel: loft.bevel,
            foot_bevel: loft.foot_bevel,
        }
    }

    /// Whether its walls are not straight.
    #[must_use]
    pub fn bulges(&self) -> bool {
        self.bulge.is_some()
    }

    /// Everything about the surface at one place on the way round, `u` from 0 to the number of
    /// pieces.
    #[must_use]
    pub fn rib(&self, u: f64) -> Rib {
        let n = self.top.len();
        let piece = u.floor();
        let t = u - piece;
        let piece = piece as usize % n;
        let rib = self.rib_in(piece, t);
        if t > 0.0 {
            rib
        } else {
            rib.joined(self.rib_in((piece + n - 1) % n, 1.0))
        }
    }

    /// The rib at `t` from 0 to 1 in one piece, with that piece's rates.
    fn rib_in(&self, piece: usize, t: f64) -> Rib {
        let foot = self.foot[piece].jet(t, &self.dish.frame);
        let foot = Jet {
            at: foot.at.extend(0.0),
            first: foot.first.extend(0.0),
            second: foot.second.extend(0.0),
        };
        let edge = self.dish.raise(self.top[piece].jet(t, &self.dish.frame));
        let (foot, foot_way) = (foot.place(), foot.direction());
        let (edge, edge_way) = (edge.place(), edge.direction());
        let bulge = self.bulge.as_ref().map(|pieces| {
            let [from, to] = pieces[piece];
            if piece % 2 == 1 {
                return Moving {
                    now: from,
                    rate: DVec3::ZERO,
                };
            }
            let (sin, cos) = (FRAC_PI_2 * t).sin_cos();
            Moving {
                now: from * cos + to * sin,
                rate: (to * cos - from * sin) * FRAC_PI_2,
            }
        });
        let straight = edge - foot;
        // The way it arrives at the edge. For each share of the height it goes as far as this is long.
        let wall = bulge.map_or(straight, |bulge| straight - bulge * Moving::fixed(4.0));
        let (length, ruling) = (wall.now.length(), wall.unit());

        let down = along_ruling(self.bevel.wall, ruling, edge_way);
        let inwards = self.dish.normal(edge).cross(edge_way).flat().unit();
        let start = match bulge {
            None => edge - ruling * down,
            // Back down the curve.
            Some(bulge) => {
                let back = down * wall.into_length(1.0);
                let share = Moving::fixed(1.0) - back;
                foot + straight * share + bulge * (share * back * Moving::fixed(4.0))
            }
        };
        let bevel = Rounding::new(
            start,
            edge,
            self.dish
                .under(edge + inwards * Moving::fixed(self.bevel.dish)),
        );
        let mut wall_span = [0.0, 1.0 - down.now / length];
        let foot_bevel = (self.foot_bevel > 0.0).then(|| {
            let up = along_ruling(self.foot_bevel, ruling, foot_way);
            wall_span[0] = up.now / length;
            let inwards = Moving {
                now: DVec3::Z,
                rate: DVec3::ZERO,
            }
            .cross(foot_way);
            Rounding::new(
                foot + ruling * up,
                foot,
                foot + inwards * Moving::fixed(self.foot_bevel),
            )
        });
        Rib {
            foot,
            edge,
            bulge,
            bevel,
            foot_bevel,
            wall_span,
        }
    }

    /// The point of the dish over a place in plan.
    #[must_use]
    pub fn dish(&self, at: DVec2) -> SurfacePoint {
        let slope = self.dish.slopes(at);
        SurfacePoint {
            at: at.extend(self.dish.z(at)),
            normal: DVec3::new(-slope.x, -slope.y, 1.0).normalize(),
        }
    }

    /// The largest second derivatives of the dish's height along x and along y over a rectangle,
    /// which tell how finely a mesh has to sample it.
    #[must_use]
    pub fn dish_curvature(&self, over: Rect) -> DVec2 {
        const STEPS: u32 = 40;
        let slopes = |x, y| self.dish.slopes(DVec2::new(x, y));
        (0..=STEPS).fold(DVec2::ZERO, |most, i| {
            let t = f64::from(i) / f64::from(STEPS);
            let (x, y) = (over.x0 + over.width() * t, over.y0 + over.height() * t);
            // The bend across changes evenly along y, so it is largest at the front or the back.
            let across = slopes(x, over.y0).xx.abs().max(slopes(x, over.y1).xx.abs());
            most.max(DVec2::new(across, slopes(x, y).yy.abs()))
        })
    }
}
