//! Measuring type, to place legends by their ink.

use kurbo::Rect;

use crate::profile::{CapShape, ProfileId, SculptRow, spec::CapSpec};
use crate::surface::Anchor;
use crate::surface::fonts::{BundledFont, Face, FontError};
use crate::surface::legends::Script;
use crate::surface::legends::context::LegendContext;
use crate::surface::legends::model::{Content, Item, Text, Typeface};

/// A face as a keyset prints it, to set standard legends in.
pub struct Type<'a> {
    pub context: &'a LegendContext,
    pub face: Face,
    /// Its name (`None`: the face of texts that name none).
    pub name: Option<Typeface>,
}

impl<'a> Type<'a> {
    /// The face of texts that name none.
    pub fn latin(context: &'a LegendContext) -> Result<Self, FontError> {
        Self::new(context, None)
    }

    /// A face by its name.
    pub fn named(context: &'a LegendContext, name: impl Into<Typeface>) -> Result<Self, FontError> {
        Self::new(context, Some(name.into()))
    }

    /// The face the keyset gives a script, else a bundled one.
    pub fn script(
        context: &'a LegendContext,
        script: Script,
        bundled: BundledFont,
    ) -> Result<Self, FontError> {
        let own = context.script_face(script).cloned();
        Self::named(context, own.unwrap_or_else(|| bundled.into()))
    }

    fn new(context: &'a LegendContext, name: Option<Typeface>) -> Result<Self, FontError> {
        Ok(Self {
            context,
            face: context.face(name.as_ref())?,
            name,
        })
    }

    /// Whether it is this bundled face.
    pub fn is(&self, font: BundledFont) -> bool {
        self.face.family() == font.as_str()
    }

    /// The type size whose capitals are `cap` tall.
    pub fn size(&self, cap: f64) -> f64 {
        self.face.type_size(cap)
    }

    /// How tall the capitals are at a type size.
    pub fn cap(&self, size: f64) -> f64 {
        self.face.metrics().cap * size
    }

    /// Text at a type size.
    pub fn text(&self, text: impl Into<String>, size: f64) -> Text {
        Text {
            face: self.name.clone(),
            ..Text::new(text, size)
        }
    }

    /// Text whose capitals are `cap` tall, at the top left.
    pub fn item(&self, text: impl Into<String>, cap: f64) -> Item {
        Item::new(self.text(text, self.size(cap)))
    }

    /// The box round a line's ink, from its origin on the baseline (y down).
    ///
    /// Empty for a line with a character that is neither the face's nor the keyset's. A legend with
    /// one is still made: [`Legend::problems`](crate::surface::legends::model::Legend::problems)
    /// names the character if a key uses it.
    pub fn ink(&self, line: &str, size: f64, spacing: f64) -> Rect {
        let line = self.context.line(&self.face, line, size, spacing);
        line.ok().and_then(|line| line.ink).unwrap_or_default()
    }

    /// Something set at a type size in this face, on a baseline (from the top's back edge), its ink
    /// `inset` from the edge it hangs from.
    pub fn on_baseline(
        &self,
        content: impl Into<Content>,
        size: f64,
        at: Anchor,
        inset: f64,
        baseline: f64,
    ) -> Item {
        Item::new(content)
            .at(at)
            .inset(inset, baseline - self.cap(size))
    }
}

/// How wide the printed top of a cap of a width in units is, in millimetres.
pub fn top_width(units: f64) -> f64 {
    CapSpec::new(
        ProfileId::Cherry,
        SculptRow::R4,
        [units, 1.0],
        CapShape::Plain,
        None,
        false,
    )
    .expect("a plain cap has any width")
    .top_rect()
    .width()
}
