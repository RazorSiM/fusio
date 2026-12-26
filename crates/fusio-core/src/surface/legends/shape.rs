//! Printed areas: what every legend comes down to, for the atlas and the previews to draw.

use kurbo::{Affine, BezPath, Rect, Shape as _};
use resvg::tiny_skia::FillRule;

use crate::colour::HexColour;
use crate::surface::InkChannel;
use crate::surface::fonts::svg_path;

/// An area filled with ink.
#[derive(Debug, Clone, PartialEq)]
pub struct Shape {
    /// Its outline, in millimetres (y down).
    pub path: BezPath,
    /// What the outline encloses.
    pub rule: FillRule,
    /// How much of the area the ink covers, up to 1.
    pub opacity: f64,
}

impl From<BezPath> for Shape {
    /// Solid ink wherever the path winds round.
    fn from(path: BezPath) -> Self {
        Self {
            path,
            rule: FillRule::Winding,
            opacity: 1.0,
        }
    }
}

impl Shape {
    #[must_use]
    pub fn transformed(&self, by: Affine) -> Self {
        Self {
            path: by * &self.path,
            ..*self
        }
    }

    /// Whether the outline goes round anything: all of a straight line's points are in a row.
    #[must_use]
    pub fn covers(&self) -> bool {
        self.path.subpaths().any(|contour| {
            let points = || {
                kurbo::segments(contour.iter().copied()).flat_map(|segment| {
                    let curve = segment.to_cubic();
                    [curve.p0, curve.p1, curve.p2, curve.p3]
                })
            };
            let Some(start) = points().next() else {
                return false;
            };
            let along = points()
                .map(|point| point - start)
                .max_by(|a, b| a.hypot2().total_cmp(&b.hypot2()))
                .unwrap_or_default();
            points().any(|point| along.cross(point - start).abs() > 1e-9 * along.hypot2())
        })
    }

    /// The shape as an SVG path element, inked in a colour.
    #[must_use]
    pub fn svg(&self, ink: HexColour) -> String {
        let rule = match self.rule {
            FillRule::Winding => "",
            FillRule::EvenOdd => r#" fill-rule="evenodd""#,
        };
        let opacity = if self.opacity < 1.0 {
            format!(r#" fill-opacity="{:.3}""#, self.opacity)
        } else {
            String::new()
        };
        let path = svg_path(&self.path);
        format!(r#"<path d="{path}" fill="{ink}"{rule}{opacity}/>"#)
    }
}

/// The box round shapes, `None` if they cover nothing.
#[must_use]
pub fn bounds(shapes: &[Shape]) -> Option<Rect> {
    let inked = shapes.iter().filter(|shape| shape.covers());
    inked
        .map(|shape| shape.path.bounding_box())
        .reduce(|a, b| a.union(b))
}

/// A legend drawn on a printed top: its shapes in each ink, in millimetres from the top's back left
/// corner (x to the right, y to the front).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct LegendArt {
    inks: [Vec<Shape>; InkChannel::ALL.len()],
}

impl LegendArt {
    /// What prints in an ink.
    #[must_use]
    pub fn ink(&self, ink: InkChannel) -> &[Shape] {
        &self.inks[ink as usize]
    }

    /// The box round what prints in an ink, `None` if nothing does.
    #[must_use]
    pub fn bounds(&self, ink: InkChannel) -> Option<Rect> {
        bounds(self.ink(ink))
    }

    /// What prints in an ink as SVG elements, in a colour.
    #[must_use]
    pub fn svg(&self, ink: InkChannel, colour: HexColour) -> String {
        self.ink(ink).iter().map(|s| s.svg(colour)).collect()
    }

    pub(in crate::surface) fn print(&mut self, ink: InkChannel, shape: Shape) {
        self.inks[ink as usize].push(shape);
    }
}
