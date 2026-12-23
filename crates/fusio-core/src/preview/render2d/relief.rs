//! A loft from straight above: its walls, its rounded edge and its top, each in its shades.
//!
//! SVG has gradients along a line and from a point, but none that turns round a corner. So
//!
//! - a **wall** that turns round a corner is cut into slices along its rulings, so fine that the
//!   shades of two neighbours are hardly to be told apart;
//! - the **rounded edge** is cut into terraces, from the wall up to the top. Round a corner, the
//!   colour on one terrace goes by the angle, and on an arc the angle goes by the distance along
//!   the arc's middle tangent. A gradient along that tangent therefore has the right colour
//!   everywhere on the terrace, and beyond its ends that of the sides.
//!
//! Two areas that only touch let what is under them shine through where they meet. So whatever is
//! drawn goes on under what is drawn next.

use glam::{DVec2, DVec3, FloatExt, Vec3Swizzles};
use kurbo::{BezPath, CubicBez, ParamCurveNearest, Point};

use super::elements::{Elements, Ramp, on_page, polygon};
use super::light::{Shading, encoded};
use crate::mesh::shape::{CapSurface, Rib, SurfacePoint};
use crate::profile::params::{CapParams, Dish, PolyParams, Solid};

/// The most that the shades of two slices of a wall differ, in steps of a channel's 255.
const SHADE: f64 = 2.0;
/// Places that a corner's shades are looked at.
const CORNER_STEPS: usize = 32;
/// Places that a side's shades are looked at. They hardly change, only as far as the top is hollow.
const SIDE_STEPS: usize = 8;
/// Terraces of the rounded edge. It is up to 0.45 mm wide from above.
const TERRACES: usize = 5;
/// Places that a top's shades are looked at, from one side to the other.
const DISH_STEPS: usize = 32;

/// The surface of a loft from above.
pub struct Relief {
    surface: CapSurface,
    /// How many corners it has. On the way round, corner `i` is from `2 i` to `2 i + 1`, and then
    /// comes a side.
    corners: usize,
    /// The box round its flat top.
    pub top: [DVec2; 2],
    /// Which way its top faces in the middle.
    level: DVec3,
}

impl Relief {
    /// `None` for a solid that is not a loft.
    pub fn of(solid: &Solid) -> Option<Self> {
        match solid {
            Solid::Cap(cap) => Some((&**cap).into()),
            Solid::Poly(cap) => Some((&**cap).into()),
            Solid::Tree(parts) => Self::of(&parts.first()?.solid),
            Solid::Capsule(_) | Solid::Prism(_) => None,
        }
    }

    fn new(surface: CapSurface, corners: usize) -> Self {
        let ends = (0..4 * corners).map(|i| surface.rib(i as f64 / 2.0).rim());
        let top = ends.fold([DVec2::INFINITY, DVec2::NEG_INFINITY], |[low, high], at| {
            [low.min(at), high.max(at)]
        });
        Self {
            level: surface.dish(top[0].midpoint(top[1])).normal,
            surface,
            corners,
            top,
        }
    }

    /// The outline of its flat top, inside the rounded edge, on the page.
    pub fn rim(&self) -> BezPath {
        self.around(Rib::rim)
    }

    /// An outline between its foot, at 0, and its flat top, at 1, on the page.
    pub fn between(&self, share: f64) -> BezPath {
        self.around(|rib| rib.wall(0.0).at.xy().lerp(rib.rim(), share))
    }

    fn around(&self, at: impl Fn(&Rib) -> DVec2) -> BezPath {
        let at = |u: f64| at(&self.surface.rib(u));
        let mut path = BezPath::new();
        path.move_to(on_page(at(0.0)));
        for piece in 0..2 * self.corners {
            follow(&mut path, &at, piece as f64, piece as f64 + 1.0);
        }
        path.close_path();
        path
    }

    /// A place under the flat top, some way in from its outline.
    fn inside(&self, u: f64, by: f64) -> DVec2 {
        let rib = self.surface.rib(u);
        rib.rim() - rib.wall(0.5).normal.xy().normalize_or_zero() * by
    }

    /// Draw the walls and the rounded edge. `ground` gives the flat top of another part that a wall
    /// with this normal stands in, `None` if it shows down to its foot.
    pub fn paint_sides<'a>(
        &self,
        elements: &mut Elements,
        shading: &Shading,
        ground: impl Fn(DVec3) -> Option<&'a Dish>,
    ) {
        let foot = |u: f64| {
            let rib = self.surface.rib(u);
            let ground = ground(rib.wall(0.5).normal);
            let foot = ground.map_or_else(|| rib.wall(0.0).at, |dish| meets(&rib, dish));
            foot.xy()
        };
        let shade = |u: f64| shading.wall(self.surface.rib(u).wall(0.5).normal);
        for corner in 0..self.corners {
            self.paint_side(elements, corner, &foot, &shade);
        }
        for corner in 0..self.corners {
            self.paint_corner(elements, corner, &foot, &shade);
        }
        for terrace in 0..TERRACES {
            for corner in 0..self.corners {
                self.paint_edge(elements, corner, terrace, shading);
            }
        }
    }

    /// Draw the flat wall after a corner. It goes on a little under the slices of both corners.
    fn paint_side(
        &self,
        elements: &mut Elements,
        corner: usize,
        foot: &impl Fn(f64) -> DVec2,
        shade: &impl Fn(f64) -> [f64; 3],
    ) {
        const MORE: f64 = 0.15;
        /// The rounded edge is bowed, but not by as much as this.
        const IN: f64 = 1.0;
        // A step back from the first corner would be before the start.
        let from = (2 * corner + 1 + 2 * self.corners) as f64;
        let ways = [from - MORE, from, from + 1.0, from + 1.0 + MORE];
        let feet = ways.iter().map(|u| foot(*u));
        let ends = ways.iter().rev().map(|u| self.inside(*u, IN));
        let outline: Vec<_> = feet.chain(ends).collect();
        elements.flat(&polygon(&outline), shade(from + 0.5));
    }

    /// Draw the slices of a wall that turns round a corner.
    fn paint_corner(
        &self,
        elements: &mut Elements,
        corner: usize,
        foot: &impl Fn(f64) -> DVec2,
        shade: &impl Fn(f64) -> [f64; 3],
    ) {
        /// How far the slices go under the rounded edge.
        const IN: f64 = 0.2;
        let u = |step: usize| (2 * corner) as f64 + step as f64 / CORNER_STEPS as f64;
        let shades: Vec<_> = (0..CORNER_STEPS)
            .map(|step| encoded(shade(u(step).midpoint(u(step + 1)))))
            .collect();
        let slices = slices(&shades);
        for (i, slice) in slices.iter().enumerate() {
            let end = slices.get(i + 1).map_or(CORNER_STEPS, |next| next.end);
            let mut outline: Vec<_> = (slice.start..=end).map(|step| foot(u(step))).collect();
            outline.push(self.inside(u(end), IN));
            outline.push(self.inside(u(slice.start), IN));
            let middle = u(slice.start).midpoint(u(slice.end));
            elements.flat(&polygon(&outline), shade(middle));
        }
    }

    /// Draw a terrace of the rounded edge round a corner, with the side before it.
    fn paint_edge(
        &self,
        elements: &mut Elements,
        corner: usize,
        terrace: usize,
        shading: &Shading,
    ) {
        /// How far it goes on under the next terrace.
        const IN: f64 = 0.6;
        // The first corner's side is the last one.
        let end = (2 * corner + 1 + 2 * self.corners) as f64;
        let (start, turn) = (end - 2.0, end - 1.0);
        let level = |step: f64| (step / TERRACES as f64).powf(EVEN);
        let (outer, middle) = (level(terrace as f64), level(terrace as f64 + 0.5));

        let at = |u: f64| self.surface.rib(u).bevel(outer).at.xy();
        let mut path = BezPath::new();
        path.move_to(on_page(at(start)));
        follow(&mut path, &at, start, turn);
        follow(&mut path, &at, turn, end);
        let on = (at(end) - at(end - 0.01)).normalize_or_zero() * IN;
        path.line_to(on_page(self.inside(end, IN) + on));
        for u in [turn + 0.5, turn, start] {
            path.line_to(on_page(self.inside(u, IN)));
        }
        path.close_path();

        let direction = (at(turn + 0.5 + 1e-3) - at(turn + 0.5 - 1e-3)).normalize_or_zero();
        let from = at(start);
        let steps = |from: f64, count: usize| {
            (0..=count).map(move |step| from + step as f64 / count as f64)
        };
        let ways = steps(start, SIDE_STEPS).chain(steps(turn, CORNER_STEPS).skip(1));
        let colours: Vec<_> = ways
            .map(|u| {
                let point = self.surface.rib(u).bevel(middle);
                let colour = shading.edge(point.normal, middle, self.level);
                ((point.at.xy() - from).dot(direction), colour)
            })
            .collect();
        elements.graded(&path, &Ramp::through(from, direction, &colours));
    }

    /// The colours of the flat top along a line through its middle, from left to right or from the
    /// back to the front, whichever changes more.
    pub fn dish(&self, shading: &Shading) -> Ramp {
        let [low, high] = self.top;
        let middle = low.midpoint(high);
        let normal = |at| self.surface.dish(at).normal;
        let bend = |[from, to]: [DVec2; 2]| normal(from).distance(normal(to));
        let across = [low.with_y(middle.y), high.with_y(middle.y)];
        let along = [high.with_x(middle.x), low.with_x(middle.x)];
        let [from, to] = if bend(across) >= bend(along) {
            across
        } else {
            along
        };
        let steps = (0..=DISH_STEPS).map(|step| step as f64 / DISH_STEPS as f64);
        let colours: Vec<_> = steps
            .map(|t| {
                let colour = shading.edge(normal(from.lerp(to, t)), 1.0, self.level);
                (t * from.distance(to), colour)
            })
            .collect();
        Ramp::through(from, (to - from).normalize(), &colours)
    }

    /// Draw the flat top.
    pub fn paint_top(&self, elements: &mut Elements, colours: &Ramp) {
        elements.graded(&self.rim(), colours);
    }

    /// The point of the flat top's surface over a place.
    pub fn over(&self, at: DVec2) -> SurfacePoint {
        self.surface.dish(at)
    }
}

/// Seen from above, the rounded edge begins steeply: with this power, its terraces are about
/// equally wide.
const EVEN: f64 = 0.7;

impl From<&CapParams> for Relief {
    fn from(cap: &CapParams) -> Self {
        Self::new(cap.into(), 4)
    }
}

impl From<&PolyParams> for Relief {
    fn from(cap: &PolyParams) -> Self {
        Self::new(cap.into(), 6)
    }
}

/// Neighbours whose shades differ by no more than [`SHADE`], together.
fn slices(shades: &[[f64; 3]]) -> Vec<std::ops::Range<usize>> {
    let far = |a: &[f64; 3], b: &[f64; 3]| {
        let channels = a.iter().zip(b).map(|(a, b)| (a - b).abs() * 255.0);
        channels.fold(0.0, f64::max) > SHADE
    };
    let mut slices = Vec::new();
    let mut start = 0;
    for end in 1..=shades.len() {
        if end == shades.len() || far(&shades[start], &shades[end]) {
            slices.push(start..end);
            start = end;
        }
    }
    slices
}

/// Where a wall comes out of the flat top that it stands in.
fn meets(rib: &Rib, ground: &Dish) -> DVec3 {
    let (foot, end) = (rib.wall(0.0).at, rib.wall(1.0).at);
    let over = |at: DVec3| at.z - ground.z(at.xy());
    let share = over(foot) / (over(foot) - over(end));
    foot.lerp(end, share.clamp(0.0, 1.0))
}

/// Go on along a smooth curve of places on a cap, from one parameter to another, in as few pieces
/// as are true to it.
fn follow(path: &mut BezPath, at: &impl Fn(f64) -> DVec2, from: f64, to: f64) {
    /// In millimetres.
    const TRUE: f64 = 0.003;
    /// How far from an end its direction is taken.
    const NEAR: f64 = 1e-3;
    let place = |t: f64| at(from.lerp(to, t));
    let [start, before, middle, after, end] = [0.0, 0.25, 0.5, 0.75, 1.0].map(place);
    let along = (end - start).normalize_or_zero();
    let is_straight = |at: &DVec2| (at - start).perp_dot(along).abs() < TRUE;
    if [before, middle, after].iter().all(is_straight) {
        path.line_to(on_page(end));
        return;
    }
    // The cubic with the directions of both ends that goes through the middle.
    let out = (place(NEAR) - start).normalize_or_zero();
    let into = (end - place(1.0 - NEAR)).normalize_or_zero();
    let pull = (middle - start.midpoint(end)) * 8.0 / 3.0;
    let turn = out.perp_dot(-into);
    let reach = [pull.perp_dot(-into) / turn, out.perp_dot(pull) / turn];
    let [a, b] = [start + out * reach[0], end - into * reach[1]];
    let point = |at: DVec2| Point::from(on_page(at));
    let curve = CubicBez::new(point(start), point(a), point(b), point(end));
    let is_on = |at: &DVec2| curve.nearest(point(*at), 1e-6).distance_sq < TRUE * TRUE;
    let is_forward = reach.iter().all(|reach| *reach > 0.0 && reach.is_finite());
    if is_forward && [before, after].iter().all(is_on) {
        path.curve_to(curve.p1, curve.p2, curve.p3);
    } else {
        follow(path, at, from, from.midpoint(to));
        follow(path, at, from.midpoint(to), to);
    }
}
