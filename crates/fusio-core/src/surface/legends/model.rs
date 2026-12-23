//! Legends as data: items, the forms they print in, and the legends that choose between forms.
//!
//! A [`Form`] is what one cap prints: texts, icons and artwork, each hung on the printed top. A
//! [`Legend`] is a form and the others it takes on wider caps and on caps of another shape.
//! Nothing here knows fonts or shapes; [`Form::draw`] brings them in with a
//! [`LegendContext`](super::context::LegendContext).

use std::borrow::Cow;
use std::collections::BTreeMap;
use std::sync::Arc;

use kurbo::{Size, Vec2};

use super::shape::Shape;
use crate::profile::CapShape;
use crate::profile::spec::CapSpec;
use crate::surface::fonts::{BundledFont, Condense};
use crate::surface::icons::BuiltinIcon;
use crate::surface::{Anchor, InkChannel};

/// How far ink stays from the printed top's sides, and from its back and front, unless a form or an
/// item says otherwise: as the letters, in millimetres.
pub const DEFAULT_INSET: Vec2 = Vec2::new(0.78, 1.26);

/// The height of the capitals in modifiers' words, in millimetres.
pub const MODIFIER_CAP: f64 = 2.34;

/// From one baseline to the next, in heights of a capital, unless a text says otherwise.
pub const LINE_PITCH: f64 = 1.45;

/// A keyset's legends by id.
pub type LegendSet = BTreeMap<String, Legend>;

// ------------------------------------------------------------------------------------ items

/// One text, icon or piece of artwork of a legend, with where it hangs and its ink.
#[derive(Debug, Clone, PartialEq)]
pub struct Item {
    pub content: Content,
    /// Where on the printed top it hangs.
    pub at: Anchor,
    /// Then moved by this much, in millimetres (y to the front).
    pub offset: Vec2,
    /// How far it stays from the top's sides, and from its back and front (`None`: as its form).
    pub inset: Option<Vec2>,
    /// Whether its ink hangs by its middle instead of its left or right edge.
    pub centred: bool,
    pub ink: InkChannel,
}

/// What an item prints.
#[derive(Debug, Clone, PartialEq)]
pub enum Content {
    Text(Text),
    CondensedGlyph(CondensedGlyph),
    Icon(IconItem),
    /// Artwork drawn for a whole top. It keeps its distance to the edges it hangs from, so insets
    /// do not apply.
    Art(Arc<Art>),
}

/// Lines of text, separated by `\n`. Each hangs by its own ink.
#[derive(Debug, Clone, PartialEq)]
pub struct Text {
    pub text: String,
    /// The type size (the em), in millimetres.
    pub size: f64,
    /// From one baseline to the next, in millimetres (`None`: [`LINE_PITCH`]).
    pub pitch: Option<f64>,
    /// Its face (`None`: its form's).
    pub face: Option<Typeface>,
}

/// One character made narrower or shorter with its strokes as heavy as they were.
#[derive(Debug, Clone, PartialEq)]
pub struct CondensedGlyph {
    pub character: char,
    /// The type size (the em), in millimetres.
    pub size: f64,
    /// Its face (`None`: its form's).
    pub face: Option<Typeface>,
    pub how: Condense,
}

/// An icon at some size.
#[derive(Debug, Clone, PartialEq)]
pub struct IconItem {
    pub icon: IconName,
    /// How many times its natural size it is.
    pub scale: f64,
}

/// An icon by its name: built in, or the keyset's own.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum IconName {
    Builtin(BuiltinIcon),
    Custom(String),
}

/// Artwork in one ink, drawn for a printed top of a given size.
#[derive(Debug, Clone, PartialEq)]
pub struct Art {
    /// The size of that top, in millimetres.
    pub size: Size,
    /// The shapes, from the top's back left corner.
    pub shapes: Vec<Shape>,
}

/// A face by its family's name, at one of its weights.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Typeface {
    pub family: Cow<'static, str>,
    /// `None`: the weight that legends in this family usually have.
    pub weight: Option<u16>,
}

impl From<BundledFont> for Typeface {
    fn from(font: BundledFont) -> Self {
        Self {
            family: font.as_str().into(),
            weight: None,
        }
    }
}

impl From<String> for Typeface {
    fn from(family: String) -> Self {
        Self {
            family: family.into(),
            weight: None,
        }
    }
}

impl From<BuiltinIcon> for IconName {
    fn from(icon: BuiltinIcon) -> Self {
        Self::Builtin(icon)
    }
}

impl From<&str> for IconName {
    /// The built-in icon of that name, else one of the keyset's own.
    fn from(name: &str) -> Self {
        BuiltinIcon::named(name).map_or_else(|| Self::Custom(name.to_owned()), Self::Builtin)
    }
}

impl Text {
    /// Text at a type size in millimetres.
    pub fn new(text: impl Into<String>, size: f64) -> Self {
        Self {
            text: text.into(),
            size,
            pitch: None,
            face: None,
        }
    }

    /// The text in a face of its own.
    #[must_use]
    pub fn in_face(self, face: impl Into<Typeface>) -> Self {
        Self {
            face: Some(face.into()),
            ..self
        }
    }

    /// The text with its baselines `pitch` millimetres apart.
    #[must_use]
    pub fn pitch(self, pitch: f64) -> Self {
        Self {
            pitch: Some(pitch),
            ..self
        }
    }
}

impl IconItem {
    /// An icon at `scale` times its natural size.
    pub fn new(icon: impl Into<IconName>, scale: f64) -> Self {
        Self {
            icon: icon.into(),
            scale,
        }
    }
}

impl From<Text> for Content {
    fn from(text: Text) -> Self {
        Self::Text(text)
    }
}

impl From<CondensedGlyph> for Content {
    fn from(glyph: CondensedGlyph) -> Self {
        Self::CondensedGlyph(glyph)
    }
}

impl From<IconItem> for Content {
    fn from(icon: IconItem) -> Self {
        Self::Icon(icon)
    }
}

impl From<BuiltinIcon> for Content {
    /// The icon at its natural size.
    fn from(icon: BuiltinIcon) -> Self {
        IconItem::new(icon, 1.0).into()
    }
}

impl From<Art> for Content {
    fn from(art: Art) -> Self {
        Self::Art(Arc::new(art))
    }
}

impl Item {
    /// An item in the legend's ink at the top left.
    pub fn new(content: impl Into<Content>) -> Self {
        Self {
            content: content.into(),
            at: Anchor::TopLeft,
            offset: Vec2::ZERO,
            inset: None,
            centred: false,
            ink: InkChannel::Legend,
        }
    }

    #[must_use]
    pub fn at(self, at: Anchor) -> Self {
        Self { at, ..self }
    }

    #[must_use]
    pub fn offset(self, right: f64, down: f64) -> Self {
        Self {
            offset: Vec2::new(right, down),
            ..self
        }
    }

    #[must_use]
    pub fn inset(self, sides: f64, ends: f64) -> Self {
        Self {
            inset: Some(Vec2::new(sides, ends)),
            ..self
        }
    }

    #[must_use]
    pub fn centred(self) -> Self {
        Self {
            centred: true,
            ..self
        }
    }

    #[must_use]
    pub fn ink(self, ink: InkChannel) -> Self {
        Self { ink, ..self }
    }
}

// ------------------------------------------------------------------------------------ forms

/// What one cap prints. Without items, nothing.
#[derive(Debug, Clone, PartialEq)]
pub struct Form {
    pub items: Vec<Item>,
    /// How far its items stay from the printed top's sides, and from its back and front.
    pub inset: Vec2,
    /// More space between the letters of its texts, in millimetres.
    pub spacing: f64,
    /// The face of its texts (`None`: the keyset's).
    pub face: Option<Typeface>,
}

impl Default for Form {
    fn default() -> Self {
        Self::new([])
    }
}

impl From<Item> for Form {
    fn from(item: Item) -> Self {
        Self::new([item])
    }
}

impl Form {
    /// Items at the letters' inset, in the keyset's face.
    pub fn new(items: impl Into<Vec<Item>>) -> Self {
        Self {
            items: items.into(),
            inset: DEFAULT_INSET,
            spacing: 0.0,
            face: None,
        }
    }

    #[must_use]
    pub fn inset(self, sides: f64, ends: f64) -> Self {
        Self {
            inset: Vec2::new(sides, ends),
            ..self
        }
    }

    #[must_use]
    pub fn spacing(self, spacing: f64) -> Self {
        Self { spacing, ..self }
    }

    #[must_use]
    pub fn face(self, face: impl Into<Typeface>) -> Self {
        Self {
            face: Some(face.into()),
            ..self
        }
    }

    /// This form with more items over it.
    fn with(&self, items: &[Item]) -> Self {
        let mut form = self.clone();
        form.items.extend_from_slice(items);
        form
    }
}

/// The caps on which a legend can have a form of its own, whatever their width.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum SpecialCap {
    Stepped,
    Iso,
    BigEnter,
    /// From 1.5u from front to back, such as a numpad's Enter.
    Tall,
}

/// A key's legend: a form, and those that wider and special caps print instead.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Legend {
    form: Form,
    /// Forms with the width in units each starts at, narrowest first.
    wide: Vec<(f64, Form)>,
    special: BTreeMap<SpecialCap, Form>,
}

impl<T: Into<Form>> From<T> for Legend {
    /// A legend that is the same on every cap.
    fn from(form: T) -> Self {
        Self {
            form: form.into(),
            ..Self::default()
        }
    }
}

impl Legend {
    /// This legend, printed in another form on caps `from` units wide and wider.
    #[must_use]
    pub fn wide(mut self, from: f64, form: impl Into<Form>) -> Self {
        let form = form.into();
        match self.wide.binary_search_by(|(w, _)| w.total_cmp(&from)) {
            Ok(there) => self.wide[there].1 = form,
            Err(place) => self.wide.insert(place, (from, form)),
        }
        self
    }

    /// This legend, printed in another form on special caps.
    #[must_use]
    pub fn on(mut self, cap: SpecialCap, form: impl Into<Form>) -> Self {
        self.special.insert(cap, form.into());
        self
    }

    /// The form for an ordinary cap of a width in units.
    #[must_use]
    pub fn for_width(&self, width: f64) -> &Form {
        let reached = self.wide.iter().rev().find(|(from, _)| *from <= width);
        reached.map_or(&self.form, |(_, form)| form)
    }

    /// The form for a cap: the one for its shape, if there is one, else the one for its width.
    #[must_use]
    pub fn for_cap(&self, cap: &CapSpec) -> &Form {
        let shape = match cap.shape() {
            CapShape::Stepped => Some(SpecialCap::Stepped),
            CapShape::Iso => Some(SpecialCap::Iso),
            CapShape::BigEnter => Some(SpecialCap::BigEnter),
            CapShape::Plain | CapShape::Convex | CapShape::Releg => None,
        };
        let tall = (cap.height() >= 1.5).then_some(SpecialCap::Tall);
        let mut special = [shape, tall].into_iter().flatten();
        special
            .find_map(|cap| self.special.get(&cap))
            .unwrap_or_else(|| self.for_width(cap.width()))
    }

    /// Every form it takes: the first one, the wider ones, the special ones.
    pub fn forms(&self) -> impl Iterator<Item = &Form> {
        let wide = self.wide.iter().map(|(_, form)| form);
        std::iter::once(&self.form)
            .chain(wide)
            .chain(self.special.values())
    }

    /// The same legend with every form changed.
    #[must_use]
    pub fn map(self, change: impl Fn(Form) -> Form) -> Self {
        let Self {
            form,
            wide,
            special,
        } = self;
        Self {
            form: change(form),
            wide: wide.into_iter().map(|(w, f)| (w, change(f))).collect(),
            special: special.into_iter().map(|(s, f)| (s, change(f))).collect(),
        }
    }

    /// This legend with a sublegend over it: on each width, the sublegend's items for that width.
    /// On special caps, those for the narrowest cap.
    #[must_use]
    pub fn with_sub(&self, sub: &Self) -> Self {
        let over = |form: &Form, width| form.with(&sub.for_width(width).items);
        let mut widths: Vec<f64> = [self, sub]
            .into_iter()
            .flat_map(|legend| legend.wide.iter().map(|(from, _)| *from))
            .collect();
        widths.sort_by(f64::total_cmp);
        widths.dedup();
        Self {
            form: over(&self.form, 1.0),
            wide: widths
                .into_iter()
                .map(|width| (width, over(self.for_width(width), width)))
                .collect(),
            special: self
                .special
                .iter()
                .map(|(cap, form)| (*cap, over(form, 1.0)))
                .collect(),
        }
    }

    /// This legend with items over every form of it. They hang at the letters' inset unless they
    /// have their own, so that they are in the same place whatever the form's inset is.
    #[must_use]
    pub fn plus(self, items: &[Item]) -> Self {
        let placed = |item: &Item| Item {
            inset: item.inset.or(Some(DEFAULT_INSET)),
            ..item.clone()
        };
        let items: Vec<Item> = items.iter().map(placed).collect();
        self.map(|form| form.with(&items))
    }
}
