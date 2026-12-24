//! What caps cover on a grid, seen from above, and which of them lie on each other.
//!
//! Places are in units, x to the right and y down, as kits and layouts count.

use std::ops::Range;

use kurbo::{Affine, Point, Rect, Vec2};

use crate::profile::spec::CapSpec;

/// How much of its place a cap does without on each side when others are close, in units.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Spare(f64);

impl Spare {
    /// On a kit sheet every cap has its place to itself, but for what adding up decimals leaves.
    pub const ON_SHEET: Self = Self(5e-7);

    /// On a keyboard only the caps themselves must not touch. In a row, two feet are 0.95 mm apart.
    /// This leaves half a millimetre between them, as beside the turned keys of an Alice.
    pub const ON_KEYBOARD: Self = Self(0.012);
}

/// The rectangles a cap covers, one or an L's two, turned as the cap is.
#[derive(Debug, Clone, PartialEq)]
pub struct Footprint(Vec<Turned>);

/// A rectangle by its corners, going round it.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Turned([Point; 4]);

impl Footprint {
    /// Of a cap whose top left corner is at `corner` before it is turned about `pivot`, by degrees
    /// clockwise.
    #[must_use]
    pub fn new(cap: &CapSpec, corner: Point, rotation_deg: f64, pivot: Point) -> Self {
        // With y down, this turns clockwise.
        let turn = Affine::rotate_about(rotation_deg.to_radians(), pivot);
        let turned = |cell: Rect| {
            let cell = cell + corner.to_vec2();
            let corners = [
                (cell.x0, cell.y0),
                (cell.x1, cell.y0),
                (cell.x1, cell.y1),
                (cell.x0, cell.y1),
            ];
            Turned(corners.map(|corner| turn * Point::from(corner)))
        };
        Self(cap.cells().into_iter().map(turned).collect())
    }

    /// The same footprint further to the right and down.
    #[must_use]
    pub fn moved(&self, by: Vec2) -> Self {
        let moved = |cell: &Turned| Turned(cell.0.map(|corner| corner + by));
        Self(self.0.iter().map(moved).collect())
    }

    /// Its rectangles, each by its corners, going round it.
    pub fn cells(&self) -> impl Iterator<Item = [Point; 4]> {
        self.0.iter().map(|cell| cell.0)
    }

    /// The box round it.
    #[must_use]
    pub fn bounds(&self) -> Rect {
        let boxes = self.0.iter().map(|cell| {
            let [a, b, c, d] = cell.0;
            Rect::from_points(a, c).union(Rect::from_points(b, d))
        });
        boxes.reduce(|a, b| a.union(b)).unwrap_or_default()
    }

    /// Whether caps with these footprints would be in each other's way. Side by side they are not,
    /// nor if one reaches over the other's place by no more than the two can spare.
    #[must_use]
    pub fn overlaps(&self, other: &Self, spare: Spare) -> bool {
        let mut cells = self.0.iter();
        cells.any(|a| other.0.iter().any(|b| a.overlaps(b, spare)))
    }
}

impl Turned {
    /// Two rectangles are apart if one of their sides has all of the other beyond it. Here both are
    /// without what they can spare.
    fn overlaps(&self, other: &Self, spare: Spare) -> bool {
        let (own, other) = (self.smaller(spare), other.smaller(spare));
        let sides = [own.sides(), other.sides()].concat();
        sides.into_iter().all(|side| {
            let (own, others) = (own.along(side), other.along(side));
            own.start < others.end && others.start < own.end
        })
    }

    fn sides(&self) -> [Vec2; 2] {
        let [a, b, _, d] = self.0;
        [b - a, d - a]
    }

    /// Without what a cap can spare of its place.
    fn smaller(&self, Spare(spare): Spare) -> Self {
        let [across, down] = self.sides().map(|side| side.normalize() * spare);
        let [a, b, c, d] = self.0;
        Self([
            a + across + down,
            b - across + down,
            c - across - down,
            d + across - down,
        ])
    }

    /// From where to where it reaches in a direction.
    fn along(&self, direction: Vec2) -> Range<f64> {
        let reach = self.0.map(|corner| corner.to_vec2().dot(direction));
        let start = reach.into_iter().fold(f64::INFINITY, f64::min);
        start..reach.into_iter().fold(f64::NEG_INFINITY, f64::max)
    }
}

/// Call `found` with the places of each two footprints that overlap, the earlier one first.
pub fn each_overlap(footprints: &[Footprint], spare: Spare, mut found: impl FnMut(usize, usize)) {
    let boxes: Vec<Rect> = footprints.iter().map(Footprint::bounds).collect();
    let mut order: Vec<usize> = (0..boxes.len()).collect();
    order.sort_by(|&a, &b| boxes[a].x0.total_cmp(&boxes[b].x0));
    for (n, &a) in order.iter().enumerate() {
        let further = order[n + 1..].iter();
        for &b in further.take_while(|&&b| boxes[b].x0 < boxes[a].x1) {
            let level = boxes[a].y0 < boxes[b].y1 && boxes[b].y0 < boxes[a].y1;
            if level && footprints[a].overlaps(&footprints[b], spare) {
                found(a.min(b), a.max(b));
            }
        }
    }
}
