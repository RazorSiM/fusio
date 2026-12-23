//! What can be wrong with a novelty.

use kurbo::Size;

use super::{BUNDLED, BundledNovelty, FOLDER};
use crate::Diagnostic;
use crate::colour::HexColour;
use crate::profile::spec::CapSpec;
use crate::surface::legends::svg::SvgError;
use crate::surface::{Edge, InkChannel, top};

#[derive(Debug, Clone, PartialEq, thiserror::Error)]
pub enum NoveltyError {
    /// A name that no file in the keyset's folder of novelties has.
    #[error(
        "bad novelty name '{name}': {why}. '<name>' stands for {FOLDER}/<name>.svg next to the \
         keyset file, without any folder, and {BUNDLED}<name> for one of Fusio's own"
    )]
    BadName { name: String, why: String },
    /// A name in Fusio's own library that is not there.
    #[error("unknown novelty '{name}' (Fusio has: {})", names(BundledNovelty::ALL))]
    Unknown { name: String },
    #[error("there is no file '{}'{}", super::file_of(.0), bundled_hint(.0))]
    Missing(String),
    #[error("cannot read it: {0}")]
    Unreadable(String),
    /// Something that no SVG file can have here.
    #[error(transparent)]
    Svg(#[from] SvgError),
    #[error(
        "the svg element's {attribute} is {found}: give the page's printed size in mm \
         ({attribute}=\"12.5mm\")"
    )]
    BadSize {
        attribute: &'static str,
        found: String,
    },
    #[error(
        "it has no ink group: put the drawing in top-level groups or layers named {}, one for each \
         ink",
        names(InkChannel::ALL)
    )]
    NoInkGroup,
    #[error("there are several groups named '{0}': put all that prints in this ink in one")]
    RepeatedInkGroup(InkChannel),
    /// Something visible that belongs to no ink.
    #[error(
        "it is visible but in none of the ink groups ({}): move it into one, or hide it, or name \
         its group '{}' if it should not print",
        names(InkChannel::ALL),
        super::read::GUIDE
    )]
    NoInk,
    #[error(
        "it is drawn in {} colours ({}): an ink has one flat colour (a shape without a fill of its \
         own is black)",
        .0.len(),
        names(.0)
    )]
    SeveralColours(Vec<HexColour>),
    /// A `fill` or `stroke` that means nothing in SVG.
    #[error("the {property} '{value}' is not a colour")]
    BadColour {
        property: &'static str,
        value: String,
    },
    #[error("unknown palette colour '{name}' (one of: {})", known.join(", "))]
    UnknownColour { name: String, known: Vec<String> },
    #[error("data-colour belongs on the ink's group: it colours the whole ink")]
    MisplacedColour,
    #[error("nothing is drawn in its ink groups")]
    Empty,
    /// Ink that is not on the cap's printed top.
    #[error(
        "it reaches off the printed top of {cap} ({:.2} x {:.2} mm): {}",
        top.width,
        top.height,
        top::describe(past)
    )]
    Overflow {
        cap: Box<CapSpec>,
        top: Size,
        /// By how many millimetres, on each side where it does.
        past: Vec<(Edge, f64)>,
    },
}

impl NoveltyError {
    /// Its stable diagnostic code.
    #[must_use]
    pub const fn code(&self) -> &'static str {
        match self {
            Self::BadName { .. } => "bad-novelty-name",
            Self::Unknown { .. } => "unknown-novelty",
            Self::Missing(_) => "missing-file",
            Self::Unreadable(_) => "unreadable-file",
            Self::Svg(SvgError::HasText) => "novelty-has-text",
            Self::Svg(error) => error.code(),
            Self::BadSize { .. } => "bad-novelty-size",
            Self::NoInkGroup => "missing-ink-group",
            Self::RepeatedInkGroup(_) => "duplicate-ink-group",
            Self::NoInk => "unknown-ink-group",
            Self::SeveralColours(_) => "several-colours",
            Self::BadColour { .. } => "bad-colour",
            Self::UnknownColour { .. } => "unknown-colour",
            Self::MisplacedColour => "misplaced-data-colour",
            Self::Empty => "empty-drawing",
            Self::Overflow { .. } => "ink-overflow",
        }
    }

    /// The problem as a diagnostic at a place in the user's input.
    #[must_use]
    pub fn diagnostic(&self, file: impl Into<String>, path: impl Into<String>) -> Diagnostic {
        Diagnostic::new(file, path, self.code(), self.to_string())
    }
}

fn names<T: ToString>(all: &[T]) -> String {
    let names: Vec<_> = all.iter().map(ToString::to_string).collect();
    names.join(", ")
}

/// Whoever leaves out the folder of one of Fusio's own is told of it.
fn bundled_hint(name: &str) -> String {
    let bundled = BundledNovelty::named(&format!("{BUNDLED}{name}"));
    bundled.map_or_else(String::new, |own| format!(" (Fusio's own is '{own}')"))
}
