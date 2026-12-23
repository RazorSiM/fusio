//! What is printed on a cap: fonts, icons, legends, novelties and the legend atlas.

pub mod atlas;
pub mod fonts;
pub mod icons;
pub mod legends;
pub mod novelties;
pub(crate) mod top;

pub use top::Edge;

use crate::registry::registry;

registry! {
    /// Where artwork hangs on a cap's printed top.
    #[derive(Default)]
    pub enum Anchor ("anchor") {
        /// Top left.
        #[default]
        TopLeft = "tl",
        /// Top centre.
        TopCentre = "tc",
        /// Top right.
        TopRight = "tr",
        /// Middle left.
        MiddleLeft = "ml",
        /// The middle.
        Middle = "mc",
        /// Middle right.
        MiddleRight = "mr",
        /// Bottom left.
        BottomLeft = "bl",
        /// Bottom centre.
        BottomCentre = "bc",
        /// Bottom right.
        BottomRight = "br",
    }
}

registry! {
    /// One of a legend's three inks; each is a channel of the legend atlas.
    #[derive(Default)]
    pub enum InkChannel ("ink") {
        /// The main legend (red channel).
        #[default]
        Legend = "legend",
        /// The first sublegend (green channel).
        Sub = "sub",
        /// The second sublegend (blue channel).
        Sub2 = "sub2",
    }
}
