//! Keyboard layouts: seats, cap placement, coverage and the example board.
//!
//! - [`model`]: a [`Layout`](model::Layout) and its seats, checked.
//! - [`place`](mod@place): which cap of a keyset's kits each seat takes.
//! - [`coverage`]: what that says about the kits, for people and programs.
//! - [`stand`]: where seats are in space, and how a keyboard stands on the desk.
//! - [`scene`]: the caps on their seats as a `.glb`.
//! - [`names`]: names for caps and seats that no two share.
//! - [`hhkb`]: the example board.
//!
//! ```no_run
//! use std::path::Path;
//!
//! use fusio_core::kit::keyset::Keyset;
//! use fusio_core::layout::coverage::Coverage;
//! use fusio_core::layout::model::Layout;
//! use fusio_core::layout::place::place;
//! use fusio_core::layout::scene;
//! use fusio_core::mesh::Detail;
//!
//! let keyset = Keyset::load(Path::new("my-keyset"))?;
//! let layout = Layout::load(&"example:hhkb-7u".parse()?, keyset.profile)?;
//! let placed = place(&keyset, &layout, None);
//! println!("{}", Coverage::new(&placed));
//! let stand = layout.stand(layout.pins());
//! std::fs::write("caps.glb", scene::glb(&placed, stand, Detail::Normal)?)?;
//! # Ok::<(), Box<dyn std::error::Error>>(())
//! ```

pub mod coverage;
pub mod hhkb;
pub mod model;
pub mod names;
pub mod place;
pub mod scene;
pub mod stand;

mod assign;

use crate::colour::HexColour;
use crate::registry::registry;
use crate::schema::LayoutFile;

registry! {
    /// A keyboard built into Fusio, named `example:<name>` wherever a layout file can go.
    pub enum ExampleBoard ("example board") {
        /// An original unibody HHKB 60% with a 7u spacebar.
        Hhkb7u = "hhkb-7u",
    }
}

impl ExampleBoard {
    /// Its layout, as a file would have it.
    #[must_use]
    pub fn layout(self) -> LayoutFile {
        match self {
            Self::Hhkb7u => hhkb::layout(),
        }
    }

    /// Its case, in the [plate's frame](stand).
    #[must_use]
    pub fn case(self) -> hhkb::Case {
        match self {
            Self::Hhkb7u => hhkb::Case::new(&hhkb::Design::default()),
        }
    }

    /// The outlines of its case from above, in the [plate's frame](stand).
    #[must_use]
    pub fn plan(self) -> hhkb::Plan {
        match self {
            Self::Hhkb7u => hhkb::Plan::new(&hhkb::Design::default()),
        }
    }

    /// The colour of its case.
    #[must_use]
    pub fn colour(self) -> HexColour {
        match self {
            Self::Hhkb7u => hhkb::Design::default().colour,
        }
    }
}
