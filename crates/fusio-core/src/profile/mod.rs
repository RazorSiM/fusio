//! Keycap profiles: design numbers, the rules that turn them into caps, and cap identity.

pub mod bottom_row;
pub mod cherry;
pub mod design;
pub mod params;
pub mod rules;
pub mod sa;
pub mod spec;
pub mod underside;

use crate::registry::registry;

registry! {
    /// A parametric family of keycap shapes.
    #[derive(Default)]
    pub enum ProfileId ("profile") {
        /// Cherry profile: sculpted, cylindrical tops.
        #[default]
        Cherry = "cherry" | "CHE",
        /// SA profile: tall and sculpted, with spherical tops.
        Sa = "sa",
    }
}

registry! {
    /// A sculpt row: the height and tilt of a cap's top.
    pub enum SculptRow ("row") {
        /// Tall extra above R1.
        R0 = "R0",
        /// Function and number rows.
        R1 = "R1",
        /// QWERTY row.
        R2 = "R2",
        /// Home row.
        R3 = "R3",
        /// Bottom alpha and modifier rows.
        R4 = "R4",
        /// Tall extra below R4.
        R5 = "R5",
    }
}

registry! {
    /// A cap's shape.
    #[derive(Default)]
    pub enum CapShape ("shape") {
        /// A rectangular cap with the row's dish.
        #[default]
        Plain = "plain",
        /// A spacebar: flat across, arched from front to back.
        Convex = "convex",
        /// A stepped Caps Lock: a raised part and a low ledge on its right.
        Stepped = "stepped",
        /// An ISO Enter: 1.5u over 1.25u, two rows high.
        Iso = "iso",
        /// A Big-Ass Enter: 1.5u over 2.25u, two rows high.
        BigEnter = "big-enter",
        /// A relegendable cap: a base and a clear snap-on lid.
        Releg = "releg",
    }
}

registry! {
    /// A tactile home-key feature.
    pub enum Homing ("homing") {
        /// A raised bar near the front of the dish.
        Bar = "bar",
        /// A small dome on the dish.
        Nub = "nub",
        /// A deeper dish.
        Scoop = "scoop",
    }
}
