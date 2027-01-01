//! Keyboard layouts: seats, cap placement, coverage and the example boards.
//!
//! - [`model`]: a [`Layout`](model::Layout) and its seats, checked.
//! - [`place`](mod@place): which cap of a keyset's kits each seat takes.
//! - [`stand_in`]: which legends can go on a seat besides its own.
//! - [`coverage`]: what that says about the kits, for people and programs.
//! - [`survey`]: how many of many keyboards the kits cover, and which caps would win the most.
//! - [`stand`]: where seats are in space, and how a keyboard stands on the desk.
//! - [`scene`]: the caps on their seats as a `.glb`.
//! - [`names`]: names for caps and seats that no two share.
//! - [`body`]: the solid round the keys.
//! - [`halves`]: which keys of a split keyboard are on which side.
//! - [`boards`]: the example boards, and laying out a board from Rust.
//! - [`hhkb`]: the example board that is laid out as its kit is.
//!
//! ```no_run
//! use std::path::Path;
//!
//! use fusio_core::kit::keyset::Keyset;
//! use fusio_core::layout::coverage::Coverage;
//! use fusio_core::layout::model::Layout;
//! use fusio_core::layout::place::{place, place_with_stand_ins};
//! use fusio_core::layout::scene;
//! use fusio_core::mesh::Detail;
//!
//! let keyset = Keyset::load(Path::new("my-keyset"))?;
//! let layout = Layout::load(&"example:hhkb-7u".parse()?, keyset.rows())?;
//! // Do the kits fit the keyboard?
//! println!("{}", Coverage::new(&place_with_stand_ins(&keyset, &layout, None)));
//! // What does it look like?
//! let placed = place(&keyset, &layout, None);
//! let stand = layout.stand(layout.pins());
//! std::fs::write("caps.glb", scene::glb(&placed, stand, Detail::Normal)?)?;
//! # Ok::<(), Box<dyn std::error::Error>>(())
//! ```

pub mod boards;
pub mod body;
pub mod coverage;
pub mod halves;
pub mod hhkb;
pub mod model;
pub mod names;
pub mod place;
pub mod scene;
pub mod stand;
pub mod stand_in;
pub mod survey;

mod assign;

use boards::alice::{Kind, alice};

use crate::registry::registry;
use crate::schema::LayoutFile;

registry! {
    /// A keyboard built into Fusio, named `example:<name>` wherever a layout file can go.
    pub enum ExampleBoard ("example board") {
        /// An original unibody HHKB 60% with a 7u spacebar.
        Hhkb7u = "hhkb-7u",
        /// A 60% board, ANSI: 61 keys.
        SixtyAnsi = "60-ansi",
        /// A 60% winkeyless board with a 7u spacebar: 58 keys.
        SixtyWkl = "60-wkl",
        /// A 65% board with a gap before the arrows, ANSI: 67 keys.
        SixtyFiveAnsi = "65-ansi",
        /// A 65% winkeyless board with a 7u spacebar and a gap before the arrows: 65 keys.
        SixtyFiveWkl = "65-wkl",
        /// A 75% board with a function row and the arrows set apart, ANSI: 83 keys.
        SeventyFiveAnsi = "75-ansi",
        /// A 75% winkeyless board with a function row, a 7u spacebar and dropped arrows: 80 keys.
        SeventyFiveWkl = "75-wkl",
        /// A tenkeyless board, ANSI: 87 keys.
        TklAnsi = "tkl-ansi",
        /// A tenkeyless board, ISO: 88 keys.
        TklIso = "tkl-iso",
        /// A tenkeyless board with a 7u Tsangan bottom row, ANSI: 86 keys.
        TklTsangan = "tkl-tsangan",
        /// A tenkeyless winkeyless board with a 7u spacebar: 84 keys.
        TklWkl = "tkl-wkl",
        /// A compact 1800 board with a numpad and dropped arrows, ANSI: 98 keys.
        Compact1800 = "1800-ansi",
        /// A full-size board, ANSI: 104 keys.
        FullAnsi = "full-ansi",
        /// A 40% board of 12 by 4 with a 2u spacebar: 47 keys.
        Ortho4x12 = "ortho-4x12",
        /// A 40% board with staggered rows and a 6.25u spacebar: 43 keys.
        FortyStaggered = "40-staggered",
        /// An Alice: letters in two blocks turned by 12 degrees, and no arrows: 65 keys.
        Alice = "alice",
        /// An Alice with arrows and a column at the right, ANSI: 69 keys.
        AliceArrows = "alice-arrows",
        /// An Alice with arrows and a column at the right, ISO: 70 keys.
        AliceArrowsIso = "alice-arrows-iso",
        /// A split board with three rows of six and three thumb keys on each side: 42 keys.
        Split3x6 = "split-3x6",
    }
}

impl ExampleBoard {
    /// Its layout, as a file would have it.
    #[must_use]
    pub fn layout(self) -> LayoutFile {
        match self {
            Self::Hhkb7u => hhkb::layout(),
            Self::SixtyAnsi => boards::sixty(),
            Self::SixtyWkl => boards::sixty_wkl(),
            Self::SixtyFiveAnsi => boards::sixty_five(),
            Self::SixtyFiveWkl => boards::sixty_five_wkl(),
            Self::SeventyFiveAnsi => boards::seventy_five(),
            Self::SeventyFiveWkl => boards::seventy_five_wkl(),
            Self::TklAnsi => boards::tenkeyless(),
            Self::TklIso => boards::tenkeyless_iso(),
            Self::TklTsangan => boards::tenkeyless_tsangan(),
            Self::TklWkl => boards::tenkeyless_wkl(),
            Self::Compact1800 => boards::compact_1800(),
            Self::FullAnsi => boards::full(),
            Self::Ortho4x12 => boards::ortho(),
            Self::FortyStaggered => boards::forty_staggered(),
            Self::Alice => alice(Kind::Plain),
            Self::AliceArrows => alice(Kind::Arrows),
            Self::AliceArrowsIso => alice(Kind::IsoArrows),
            Self::Split3x6 => boards::three_by_six(),
        }
    }
}
