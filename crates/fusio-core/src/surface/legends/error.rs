//! What can be wrong with a legend, or with the shapes a keyset brings for its legends.

use super::standard;
use super::svg::SvgError;
use crate::Diagnostic;
use crate::surface::fonts::FontError;

#[derive(Debug, Clone, PartialEq, thiserror::Error)]
pub enum LegendError {
    /// A face that is not there, or that lacks characters of a text.
    #[error(transparent)]
    Font(#[from] FontError),
    /// An icon that is neither built in nor the keyset's.
    #[error("unknown icon '{name}' (one of: {})", known.join(", "))]
    UnknownIcon { name: String, known: Vec<String> },
    /// A shape that cannot be printed.
    #[error(transparent)]
    Svg(#[from] SvgError),
    /// An icon of the keyset's own under the name of a built-in one.
    #[error(
        "'{name}' is a built-in icon: give this one another name (or put it in `glyphs` to print \
         it instead of the built-in one)"
    )]
    ReservedIconName { name: String },
    #[error("bad icon name '{name}' (letters, digits, '-' and '_', not starting with '-' or '_')")]
    BadIconName { name: String },
    /// Two icons of the keyset's own under one name.
    #[error("there are two icons named '{name}': one in `icons`, one in icons/{name}.svg")]
    DuplicateIcon { name: String },
    /// A shape for something that is not printed as one glyph or icon.
    #[error("'{name}' is neither a single character nor a built-in icon")]
    UnknownGlyph { name: String },
    /// A legend built on one that is not there.
    #[error("there is no legend '{base}' to build on")]
    UnknownBase { base: String },
    /// Legends built on each other.
    #[error("legends are built on each other in a circle: {}", chain.join(" -> "))]
    Cycle { chain: Vec<String> },
    /// A key's legend that is neither standard nor the keyset's.
    #[error(
        "there is no legend '{name}' (see `fusio list legends`; any text prints as 'text:{name}')"
    )]
    UnknownLegend { name: String },
    /// An icon asked of a legend that has none.
    #[error("'{name}' has no icon (these have one: {})", standard::icon_names().join(", "))]
    NoIcon { name: String },
    /// A legend listed under two forms.
    #[error("'{name}' is in both `icons` and `both`: it can print only one way")]
    TwoForms { name: &'static str },
    #[error("`small_kana` goes with the script hiragana or katakana")]
    SmallKanaWithoutKana,
    #[error("`script_only` needs a `script` to print")]
    ScriptOnlyWithoutScript,
}

impl LegendError {
    /// Its stable diagnostic code.
    #[must_use]
    pub const fn code(&self) -> &'static str {
        match self {
            Self::Font(error) => error.code(),
            Self::Svg(error) => error.code(),
            Self::UnknownIcon { .. } => "unknown-icon",
            Self::ReservedIconName { .. } => "reserved-icon-name",
            Self::BadIconName { .. } => "bad-icon-name",
            Self::DuplicateIcon { .. } => "duplicate-icon",
            Self::UnknownGlyph { .. } => "unknown-glyph",
            Self::UnknownBase { .. } => "unknown-base",
            Self::Cycle { .. } => "legend-cycle",
            Self::UnknownLegend { .. } => "unknown-legend",
            Self::NoIcon { .. } => "no-icon-form",
            Self::TwoForms { .. } => "conflicting-forms",
            Self::SmallKanaWithoutKana => "small-kana-without-kana",
            Self::ScriptOnlyWithoutScript => "script-only-without-script",
        }
    }

    /// The problem as a diagnostic at a place in the user's input.
    #[must_use]
    pub fn diagnostic(&self, file: impl Into<String>, path: impl Into<String>) -> Diagnostic {
        Diagnostic::new(file, path, self.code(), self.to_string())
    }
}
