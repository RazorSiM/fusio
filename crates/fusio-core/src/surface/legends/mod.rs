//! Legends: what caps print, as data, and how it is drawn.
//!
//! - [`model`]: items, forms and legends.
//! - [`context`]: what they are drawn from, the fonts and a keyset's own icons and glyphs.
//! - [`draw`]: a form on a printed top becomes shapes ([`shape::LegendArt`]), an ink at a time.
//! - [`standard`]: the legends of the usual keys, as a kit's options ask for them.
//! - [`resolve`]: the `legends` of a keyset file become legends.

pub mod context;
pub mod draw;
pub mod error;
pub mod model;
pub mod resolve;
pub mod shape;
pub mod standard;
pub mod svg;

use crate::registry::registry;

registry! {
    /// A script printed beside or instead of the Latin legends.
    pub enum Script ("script") {
        /// Hiragana sublegends.
        Hiragana = "hiragana",
        /// Katakana sublegends, in a rounded face.
        Katakana = "katakana",
        /// Hangul jamo sublegends, with the Korean language keys.
        Hangul = "hangul",
        /// Russian Cyrillic sublegends.
        Cyrillic = "cyrillic",
        /// Greek sublegends, only where the letter differs from the Latin one.
        Greek = "greek",
        /// Greek sublegends on every letter.
        GreekFull = "greek-full",
    }
}

registry! {
    /// How a modifier or navigation key prints.
    #[derive(Default)]
    pub enum ModifierForm ("modifier form") {
        /// Its word: Shift.
        #[default]
        Text = "text",
        /// Its icon.
        Icon = "icon",
        /// Its icon and its word.
        Both = "both",
    }
}
