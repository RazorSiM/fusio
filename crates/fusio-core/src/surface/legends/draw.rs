//! Drawing a form of a legend on a cap's printed top.

use kurbo::{Affine, Rect, Size, Vec2};

use super::context::LegendContext;
use super::error::LegendError;
use super::model::{Content, Form, Item, LINE_PITCH, Legend};
use super::shape::{LegendArt, Shape};
use crate::surface::Anchor;

/// Shapes that hang together, from an origin of their own.
#[derive(Debug, Clone, Default)]
pub struct Line {
    pub shapes: Vec<Shape>,
    /// The box they hang by, `None` if there is nothing to print.
    pub ink: Option<Rect>,
}

/// An item laid out, to hang on a top: lines, each with how far its origin is below the block's top.
struct Block {
    lines: Vec<(Line, f64)>,
    height: f64,
}

impl Form {
    /// Draw it on a printed top of a size in millimetres.
    pub fn draw(&self, top: Size, context: &LegendContext) -> Result<LegendArt, LegendError> {
        let mut art = LegendArt::default();
        for item in &self.items {
            for shape in item.draw(self, top, context)? {
                art.print(item.ink, shape);
            }
        }
        Ok(art)
    }
}

impl Legend {
    /// What keeps it from being drawn, on any cap: each problem once.
    #[must_use]
    pub fn problems(&self, context: &LegendContext) -> Vec<LegendError> {
        let mut problems = Vec::new();
        for form in self.forms() {
            for item in &form.items {
                if let Err(problem) = item.check(form, context)
                    && !problems.contains(&problem)
                {
                    problems.push(problem);
                }
            }
        }
        problems
    }
}

impl Item {
    /// Whether everything it prints is there, as an item of a form.
    pub fn check(&self, form: &Form, context: &LegendContext) -> Result<(), LegendError> {
        self.content.lay_out(form, context).map(drop)
    }

    fn draw(
        &self,
        form: &Form,
        top: Size,
        context: &LegendContext,
    ) -> Result<Vec<Shape>, LegendError> {
        let inset = match self.content {
            Content::Art(_) => Vec2::ZERO,
            _ => self.inset.unwrap_or(form.inset),
        };
        let (across, down) = edges(self.at);
        let block = self.content.lay_out(form, context)?;
        let y = down.hang(top.height, inset.y, (0.0, block.height)) + self.offset.y;
        let mut shapes = Vec::new();
        for (line, origin) in block.lines {
            let ink = line.ink.map_or((0.0, 0.0), |ink| (ink.x0, ink.x1));
            let held = if self.centred {
                let middle = f64::midpoint(ink.0, ink.1);
                (middle, middle)
            } else {
                ink
            };
            let x = across.hang(top.width, inset.x, held) + self.offset.x;
            let place = Affine::translate((x, y + origin));
            shapes.extend(line.shapes.iter().map(|shape| shape.transformed(place)));
        }
        Ok(shapes)
    }
}

impl Content {
    fn lay_out(&self, form: &Form, context: &LegendContext) -> Result<Block, LegendError> {
        match self {
            Self::Text(text) => {
                let face = context.face(text.face.as_ref().or(form.face.as_ref()))?;
                let cap = face.metrics().cap * text.size;
                let pitch = text.pitch.unwrap_or(cap * LINE_PITCH);
                let mut lines = Vec::new();
                let mut baseline = cap;
                for line in text.text.split('\n') {
                    let line = context.line(&face, line, text.size, form.spacing)?;
                    lines.push((line, baseline));
                    baseline += pitch;
                }
                Ok(Block {
                    lines,
                    height: baseline - pitch,
                })
            }
            Self::CondensedGlyph(glyph) => {
                let face = context.face(glyph.face.as_ref().or(form.face.as_ref()))?;
                let cap = face.metrics().cap * glyph.size;
                Ok(Block {
                    lines: vec![(context.condensed(&face, glyph)?, cap)],
                    height: cap,
                })
            }
            Self::Icon(item) => {
                let icon = context.icon(&item.icon)?;
                Ok(Block::whole(&icon.shapes, icon.size, item.scale))
            }
            Self::Art(art) => Ok(Block::whole(&art.shapes, art.size, 1.0)),
        }
    }
}

impl Block {
    /// Shapes in a box, which hangs as a whole.
    fn whole(shapes: &[Shape], size: Size, scale: f64) -> Self {
        let size = size * scale;
        let scale = Affine::scale(scale);
        let line = Line {
            shapes: shapes.iter().map(|s| s.transformed(scale)).collect(),
            ink: Some(size.to_rect()),
        };
        Self {
            lines: vec![(line, 0.0)],
            height: size.height,
        }
    }
}

/// Which side of the top an item hangs from, along one axis.
#[derive(Debug, Clone, Copy)]
enum Edge {
    /// The left, or the back.
    Near,
    Middle,
    /// The right, or the front.
    Far,
}

impl Edge {
    /// Where to put the origin of something that reaches from `near` to `far` of it, on a top this
    /// long.
    fn hang(self, top: f64, inset: f64, (near, far): (f64, f64)) -> f64 {
        match self {
            Self::Near => inset - near,
            Self::Middle => top / 2.0 - f64::midpoint(near, far),
            Self::Far => top - inset - far,
        }
    }
}

/// The sides of the top an anchor means: across it, and from back to front.
const fn edges(anchor: Anchor) -> (Edge, Edge) {
    match anchor {
        Anchor::TopLeft => (Edge::Near, Edge::Near),
        Anchor::TopCentre => (Edge::Middle, Edge::Near),
        Anchor::TopRight => (Edge::Far, Edge::Near),
        Anchor::MiddleLeft => (Edge::Near, Edge::Middle),
        Anchor::Middle => (Edge::Middle, Edge::Middle),
        Anchor::MiddleRight => (Edge::Far, Edge::Middle),
        Anchor::BottomLeft => (Edge::Near, Edge::Far),
        Anchor::BottomCentre => (Edge::Middle, Edge::Far),
        Anchor::BottomRight => (Edge::Far, Edge::Far),
    }
}
