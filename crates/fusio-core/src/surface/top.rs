//! A cap's printed top in plan, and whether ink lies on it.

use glam::DVec2;
use kurbo::{Rect, Size, Vec2};
use resvg::tiny_skia::{Pixmap, Transform};
use resvg::usvg;

use crate::colour::HexColour;
use crate::mesh::shape::CapSurface;
use crate::profile::params::{PolyParams, Solid};
use crate::profile::spec::CapSpec;

use super::legends::shape::{Shape, bounds};
use super::legends::svg::NAMESPACE;

/// How far ink may reach past an edge, in millimetres. Nobody sees this little, and it absorbs the
/// rounding of a file's numbers.
const TOLERANCE: f64 = 0.01;

/// How finely ink is drawn to find it in a notch.
const PX_PER_MM: f64 = 50.0;

/// Points on each side and each corner of a printed top's edge.
const STEPS: u32 = 16;

/// Where a printed top ends. Seen from above with the front at the bottom.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Edge {
    Left,
    Back,
    Right,
    Front,
    /// The corner that an L-shaped top leaves out of its box, at the back left or the front left.
    BackNotch,
    FrontNotch,
}

impl Edge {
    fn passed(self, by: f64) -> String {
        let edge = match self {
            Self::Left => "past the left edge",
            Self::Back => "past the back (upper) edge",
            Self::Right => "past the right edge",
            Self::Front => "past the front (lower) edge",
            Self::BackNotch => "into the corner that the L leaves out at the back (upper) left",
            Self::FrontNotch => "into the corner that the L leaves out at the front (lower) left",
        };
        format!("{by:.2} mm {edge}")
    }
}

/// How far ink reaches off a printed top, for people.
pub fn describe(past: &[(Edge, f64)]) -> String {
    let past = past.iter().map(|(edge, by)| edge.passed(*by));
    past.collect::<Vec<_>>().join(", ")
}

/// The area of a cap that prints, from its back left corner (x to the right, y to the front).
#[derive(Debug, Clone)]
pub struct PrintedTop {
    /// The size of the box round it.
    pub size: Size,
    /// The box in the cap's own coordinates (y to the back).
    rect: Rect,
    surface: CapSurface,
    /// How many sides and corners its edge has.
    pieces: u32,
    /// The corner that an L-shaped one leaves out of the box, always one on the left.
    notch: Option<Rect>,
    /// How far its sides come into the box, where it is narrower than that. 0 for straight sides.
    narrowing: f64,
}

impl PrintedTop {
    pub fn of(cap: &CapSpec) -> Self {
        let cap = cap.resolve();
        let (surface, pieces, notch, narrowing) = match cap.printed() {
            Solid::Poly(l) => (CapSurface::from(&**l), 12, notch(l), l.narrowing()),
            Solid::Cap(cap) => (CapSurface::from(&**cap), 8, None, cap.narrowing()),
            Solid::Capsule(_) | Solid::Prism(_) | Solid::Tree(_) => {
                unreachable!("legends are printed on a loft")
            }
        };
        let top = cap.top_rect;
        Self {
            size: top.size(),
            rect: top,
            surface,
            pieces,
            notch: notch.map(|notch| {
                let notch = notch.intersect(top);
                let (left, right) = (notch.x0 - top.x0, notch.x1 - top.x0);
                Rect::new(left, top.y1 - notch.y1, right, top.y1 - notch.y0)
            }),
            narrowing,
        }
    }

    /// Its edge, where the dish meets the rounding, as SVG path data.
    pub fn edge(&self) -> String {
        let points = (0..self.pieces * STEPS).map(|i| {
            let rim = self.surface.rib(f64::from(i) / f64::from(STEPS)).rim();
            let [x, y] = [rim.x - self.rect.x0, self.rect.y1 - rim.y];
            // To the micrometre. Adding 0 takes the sign off a zero.
            let [x, y] = [x, y].map(|mm| (mm * 1e3).round() / 1e3 + 0.0);
            format!("{x} {y}")
        });
        format!("M{}Z", points.collect::<Vec<_>>().join("L"))
    }

    /// Where shapes reach off it, and how far in millimetres, when their origin is at `origin`.
    ///
    /// A filled area reaches exactly as far as its outline does, and lines are outlines here as
    /// well, so the box round the shapes is the box round the ink. That says nothing of a notch,
    /// which the box can span without any ink in it, or of a side that is not straight: there the ink
    /// is drawn.
    pub fn overflow(&self, shapes: &[Shape], origin: Vec2) -> Vec<(Edge, f64)> {
        let Some(ink) = bounds(shapes).map(|ink| ink + origin) else {
            return Vec::new();
        };
        let Size { width, height } = self.size;
        // Of an L, the side on the left is only partly on that of the box.
        let left = match self.notch {
            Some(notch) if notch.y0 > 0.0 => [0.0, notch.y0],
            Some(notch) => [notch.y1, height],
            None => [0.0, height],
        };
        // Past the box, and from there to the side where that is further in: together at the least
        // as far as the ink has to move.
        let past_side = |by: f64, from: f64, to: f64, [back, front]: [f64; 2]| {
            let strip = Rect::new(from, back, to, front);
            let beside = self.ink_beside(strip, shapes, origin);
            by.max(0.0) + beside.map_or(0.0, |ink| ink.width())
        };
        let mut past = vec![
            (Edge::Left, past_side(-ink.x0, 0.0, self.narrowing, left)),
            (Edge::Back, -ink.y0),
            (
                Edge::Right,
                past_side(ink.x1 - width, width - self.narrowing, width, [0.0, height]),
            ),
            (Edge::Front, ink.y1 - height),
        ];
        if let Some(notch) = self.notch
            && let window = Rect::new(notch.x0, notch.y0, notch.x1 + self.narrowing, notch.y1)
            && let Some(ink) = self.ink_beside(window, shapes, origin)
        {
            let (edge, down) = if notch.y0 > 0.0 {
                (Edge::FrontNotch, ink.y1 - notch.y0)
            } else {
                (Edge::BackNotch, notch.y1 - ink.y0)
            };
            // The shorter way out of it: to the right, or away from the front or the back.
            let right = (notch.x1 - ink.x0).max(ink.width());
            past.push((edge, down.min(right)));
        }
        past.retain(|(_, by)| *by > TOLERANCE);
        past
    }

    /// The box round the ink that is in a window but not on the top, `None` if there is none.
    fn ink_beside(&self, window: Rect, shapes: &[Shape], origin: Vec2) -> Option<Rect> {
        if window.is_zero_area() {
            return None;
        }
        let ink = bounds(shapes)? + origin;
        if ink.x0 >= window.x1 || ink.x1 <= window.x0 || ink.intersect(window).is_zero_area() {
            return None;
        }
        // Black ink, solid however thin it is, with the top in white over it.
        let solid = |shape: &Shape| Shape {
            opacity: 1.0,
            ..shape.clone()
        };
        let ink: String = shapes
            .iter()
            .map(|shape| solid(shape).svg(HexColour::new(0, 0, 0)))
            .collect();
        let svg = format!(
            r##"<svg xmlns="{NAMESPACE}" width="{}" height="{}"><g transform="translate({} {})"><g transform="translate({} {})">{ink}</g><path d="{}" fill="#FFFFFF"/></g></svg>"##,
            window.width(),
            window.height(),
            -window.x0,
            -window.y0,
            origin.x,
            origin.y,
            self.edge(),
        );
        let (options, resolvers) = <(usvg::Options, usvg::Resolvers)>::default();
        let tree = usvg::Tree::from_str(&svg, &options, &resolvers).ok()?;
        let size = (window.size() * PX_PER_MM).ceil();
        let mut pixels = Pixmap::new(size.width as u32, size.height as u32)?;
        let scale = Transform::from_scale(PX_PER_MM as f32, PX_PER_MM as f32);
        resvg::render(&tree, scale, &mut pixels.as_mut());

        let width = pixels.width() as usize;
        let inked = pixels.pixels().iter().enumerate();
        let inked = inked.filter(|(_, pixel)| pixel.alpha() >= 128 && pixel.red() < 128);
        let boxes = inked.map(|(i, _)| {
            let (x, y) = ((i % width) as f64, (i / width) as f64);
            Rect::new(x, y, x + 1.0, y + 1.0)
        });
        let ink = boxes.reduce(|a, b| a.union(b))?;
        Some(ink.scale_from_origin(1.0 / PX_PER_MM) + window.origin().to_vec2())
    }
}

/// The corner that an L-shaped printed top leaves out, in the cap's own coordinates (y to the
/// back). Its outer sides may reach past the top's box.
fn notch(l: &PolyParams) -> Option<Rect> {
    let n = l.top.len();
    let corner = |i: usize| l.top[i % n].at;
    let side = |i: usize| -> DVec2 { corner(i + 1) - corner(i) };
    // Going round counter-clockwise, the outline turns right only at the corner inside the L. The
    // corners before and after it are the notch's other ones.
    let inside = (0..n).find(|&i| side(i + n - 1).perp_dot(side(i)) < 0.0)?;
    let (from, to) = (corner(inside + n - 1), corner(inside + 1));
    let notch = Rect::from_points((from.x, from.y), (to.x, to.y));
    // The rounded edge does not print either.
    Some(notch.inflate(l.bevel.dish, l.bevel.dish))
}
