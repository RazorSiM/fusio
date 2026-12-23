//! The pen that draws the built-in icons: lines, dots and arrowheads, each an outline to fill.

use kurbo::{Affine, BezPath, Circle, PathEl, Point, Shape as _, Stroke, StrokeOpts, Vec2};

/// How far an outline may lie from the exact curve, in millimetres.
const TOLERANCE: f64 = 1e-4;

/// Marks drawn over each other, in millimetres (y down). Their outlines all turn the same way, so
/// filling them nonzero unites them.
#[derive(Debug, Clone, Default)]
pub struct Drawing(BezPath);

impl Drawing {
    /// A line drawn `width` thick, its ends and corners round.
    pub fn line(self, line: &BezPath, width: f64) -> Self {
        self.stroke(line, &Stroke::new(width))
    }

    /// A line drawn with a style of its own.
    pub fn stroke(self, line: &BezPath, style: &Stroke) -> Self {
        let outline = kurbo::stroke(line, style, &StrokeOpts::default(), TOLERANCE);
        self.outline(&outline)
    }

    pub fn dot(self, centre: impl Into<Point>, diameter: f64) -> Self {
        self.outline(&Circle::new(centre, diameter / 2.0).to_path(TOLERANCE))
    }

    pub fn head(self, head: &Head) -> Self {
        let inner = head.inner();
        self.outline(&inner).line(&inner, 2.0 * head.rounding)
    }

    /// These marks and another drawing's.
    pub fn and(self, other: &Self) -> Self {
        self.outline(&other.0)
    }

    pub fn moved(&self, right: f64, down: f64) -> Self {
        Self::default().outline(&(Affine::translate((right, down)) * &self.0))
    }

    /// Left and right swapped.
    pub fn mirrored(&self) -> Self {
        Self::default().outline(&(Affine::scale_non_uniform(-1.0, 1.0) * &self.0))
    }

    /// Top and bottom swapped.
    pub fn flipped(&self) -> Self {
        Self::default().outline(&(Affine::scale_non_uniform(1.0, -1.0) * &self.0))
    }

    /// Turned a quarter clockwise, so that what points left points up.
    pub fn turned(&self) -> Self {
        Self::default().outline(&(Affine::new([0.0, 1.0, -1.0, 0.0, 0.0, 0.0]) * &self.0))
    }

    pub fn into_path(self) -> BezPath {
        self.0
    }

    /// An area to fill.
    pub fn outline(mut self, outline: &BezPath) -> Self {
        let turned = (outline.area() < 0.0).then(|| outline.reverse_subpaths());
        for contour in turned.as_ref().unwrap_or(outline).subpaths() {
            self.0.extend(contour.iter().copied());
            // The outline of a line with round ends comes back to its start without closing.
            if contour.last() != Some(&PathEl::ClosePath) {
                self.0.close_path();
            }
        }
        self
    }
}

/// A line through points.
pub fn polyline<const N: usize>(points: [(f64, f64); N]) -> BezPath {
    let mut points = points.into_iter();
    let mut path = BezPath::new();
    path.extend(points.next().map(|p| PathEl::MoveTo(p.into())));
    path.extend(points.map(|p| PathEl::LineTo(p.into())));
    path
}

/// A line through points and back to the first.
pub fn polygon<const N: usize>(points: [(f64, f64); N]) -> BezPath {
    let mut path = polyline(points);
    path.close_path();
    path
}

pub fn circle(centre: impl Into<Point>, radius: f64) -> BezPath {
    Circle::new(centre, radius).to_path(TOLERANCE)
}

/// A filled arrowhead with straight flanks, its back swept in towards the shaft.
#[derive(Debug, Clone, Copy)]
pub struct Head {
    pub tip: Point,
    /// Where it points, one long.
    pub towards: Vec2,
    /// From the tip to the ends of the barbs, along the arrow.
    pub length: f64,
    /// From the arrow's axis to the end of a barb.
    pub half_width: f64,
    /// The slope of the back's edges against the axis.
    pub sweep: f64,
    /// The radius of its corners.
    pub rounding: f64,
}

impl Head {
    /// A head as most arrows have it, pointing left.
    pub fn left(tip: (f64, f64), length: f64, half_width: f64) -> Self {
        Self {
            tip: tip.into(),
            towards: Vec2::new(-1.0, 0.0),
            length,
            half_width,
            sweep: 1.38,
            rounding: 0.2,
        }
    }

    /// The head less its rounding all round: drawn over with a round pen, it is the whole head.
    fn inner(&self) -> BezPath {
        let across = self.towards.turn_90();
        let at = |back: f64, aside: f64| {
            let point = self.tip - self.towards * back + across * aside;
            (point.x, point.y)
        };
        let barb = self.length - self.rounding;
        let aside = self.half_width - self.rounding;
        polygon([
            at(self.rounding, 0.0),
            at(barb, aside),
            at(barb - aside / self.sweep, 0.0),
            at(barb, -aside),
        ])
    }
}
