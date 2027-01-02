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
        /// A 60% board, ISO: 62 keys.
        SixtyIso = "60-iso",
        /// A 60% ISO board with a 7u Tsangan bottom row: 61 keys.
        SixtyIsoTsangan = "60-iso-tsangan",
        /// A 60% board with a 7u Tsangan bottom row, ANSI: 60 keys.
        SixtyTsangan = "60-tsangan",
        /// A 60% winkeyless board with a 7u spacebar: 58 keys.
        SixtyWkl = "60-wkl",
        /// A 60% ANSI board with split backspace and split right shift: 63 keys.
        SixtyAnsiSplit = "60-ansi-split",
        /// A 60% ANSI board with dedicated arrows and a 1.75u right shift: 63 keys.
        SixtyAnsiArrows = "60-ansi-arrows",
        /// A 60% ANSI board with a 2u left shift, 1u right shift and arrows: 64 keys.
        Sixty2uShift = "60-2u-shift",
        /// A 60% ANSI board with 2.25u/1.25u/2.75u split spacebars: 63 keys.
        SixtySplitSpace = "60-split-space",
        /// A 60% ANSI Tsangan board with 3u/1u/3u split spacebars: 62 keys.
        SixtySplit7u = "60-split-7u",
        /// A 65% board with a gap before the arrows, ANSI: 67 keys.
        SixtyFiveAnsi = "65-ansi",
        /// A 65% board with a gap before the arrows, ISO: 68 keys.
        SixtyFiveIso = "65-iso",
        /// A compact 65% board without a blocker before the arrows, ANSI: 68 keys.
        SixtyFiveAnsiCompact = "65-ansi-compact",
        /// A 65% board with a 7u Tsangan bottom row and a gap before the arrows: 66 keys.
        SixtyFiveTsangan = "65-tsangan",
        /// A 65% winkeyless board with a 7u spacebar and a gap before the arrows: 65 keys.
        SixtyFiveWkl = "65-wkl",
        /// A 65% ANSI board with split backspace and stepped Caps Lock: 68 keys.
        SixtyFiveSplitBs = "65-split-bs",
        /// A 65% ANSI board with a 2x5 left XT function column: 77 keys.
        SixtyFiveXt = "65-xt",
        /// A 75% board with a function row and the arrows set apart, ANSI: 83 keys.
        SeventyFiveAnsi = "75-ansi",
        /// A 75% board with a function row and the arrows set apart, ISO: 84 keys.
        SeventyFiveIso = "75-iso",
        /// A compact 75% board without gaps, ANSI: 84 keys.
        SeventyFiveCompact = "75-compact",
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
        /// A tenkeyless board with F13, ANSI: 88 keys.
        TklF13Ansi = "tkl-f13-ansi",
        /// A tenkeyless winkeyless board with F13 and a 7u spacebar: 85 keys.
        TklF13Wkl = "tkl-f13-wkl",
        /// A tenkeyless board with F13, ISO: 89 keys.
        TklF13Iso = "tkl-f13-iso",
        /// An F-rowless tenkeyless board, ANSI: 71 keys.
        TklFrl = "tkl-frl",
        /// A compact 1800 board with a numpad and dropped arrows, ANSI: 98 keys.
        Compact1800 = "1800-ansi",
        /// A compact 1800 board with a numpad and dropped arrows, ISO: 99 keys.
        Compact1800Iso = "1800-iso",
        /// A compact 1800 board with a left-hand (southpaw) numpad, ANSI: 98 keys.
        Compact1800Southpaw = "1800-southpaw",
        /// A compact 96% board with a numpad and no gaps, ANSI: 100 keys.
        NinetySixAnsi = "96-ansi",
        /// A full-size board, ANSI: 104 keys.
        FullAnsi = "full-ansi",
        /// A full-size board, ISO: 105 keys.
        FullIso = "full-iso",
        /// A standalone 17-key numpad (2u 0, 1x2u + and Enter): 17 keys.
        Numpad = "numpad",
        /// A 40% board of 12 by 4 with a 2u spacebar: 47 keys.
        Ortho4x12 = "ortho-4x12",
        /// A 40% grid board of 12 by 4 all-1u keys: 48 keys.
        Ortho4x12Grid = "ortho-4x12-grid",
        /// A 40% board of 12 by 4 with dual 2u spacebars: 46 keys.
        Ortho4x122x2u = "ortho-4x12-2x2u",
        /// A 50% ortholinear board of 12 by 5 with a 2u spacebar: 59 keys.
        Ortho5x12 = "ortho-5x12",
        /// A 50% ortholinear grid board of 12 by 5 all-1u keys: 60 keys.
        Ortho5x12Grid = "ortho-5x12-grid",
        /// A 60%-width ortholinear board of 15 by 5 with center nav: 75 keys.
        Ortho5x15 = "ortho-5x15",
        /// A 40% board with staggered rows and a 6.25u spacebar: 43 keys.
        FortyStaggered = "40-staggered",
        /// A 40% board with staggered rows and split spacebars: 45 keys.
        FortySplitSpace = "40-split-space",
        /// A 12u staggered 40% board with 2u/2.25u split spacebars and inline arrows: 43 keys.
        Forty12uSplit = "40-12u-split",
        /// A 13u staggered 40% board with 2u and 3u spacebars: 45 keys.
        Forty13u3u = "40-13u-3u",
        /// A 13.75u staggered 45% board with dedicated arrows and split spacebars: 49 keys.
        FortyFive13uArrows = "45-13u-arrows",
        /// A 10u staggered sub-40% board with split spacebars: 37 keys.
        ThirtyFive10uStaggered = "35-10u-staggered",
        /// An Alice: letters in two blocks turned by 12 degrees, and no arrows: 65 keys.
        Alice = "alice",
        /// An Alice with split backspace and no arrows: 66 keys.
        AliceSplitBs = "alice-split-bs",
        /// An Alice with arrows and a column at the right, ANSI: 69 keys.
        AliceArrows = "alice-arrows",
        /// An Alice with arrows, a right column and a function row, ANSI: 82 keys.
        Alice75 = "alice-75",
        /// An Alice with arrows and a column at the right, ISO: 70 keys.
        AliceArrowsIso = "alice-arrows-iso",
        /// A unibody angled 3x6 columnar ergonomic board with a 2u center bar: 41 keys.
        ErgoUnibody3x6 = "ergo-unibody-3x6",
        /// A unibody angled 4x6 columnar ergonomic board with dual 2u bars: 52 keys.
        ErgoUnibody4x6 = "ergo-unibody-4x6",
        /// A split board with three rows of six and three thumb keys on each side: 42 keys.
        Split3x6 = "split-3x6",
        /// A compact split board with three rows of five and three 1u thumb keys per side: 36 keys.
        Split3x5 = "split-3x5",
        /// A split board with four rows of six and five thumb keys per side: 58 keys.
        Split4x6 = "split-4x6",
        /// A split 4x6 board with splayed outer pinky columns and three thumb keys per side: 50 keys.
        Split4x6Splay = "split-4x6-splay",
        /// A 76-key split ergonomic board with 1.5u outer columns and 1x2u vertical thumbs: 76 keys.
        SplitThumb76 = "split-thumb-76",
        /// A split 4x12 ortholinear board (two 4x6 halves): 48 keys.
        SplitOrtho4x12 = "split-ortho-4x12",
        /// A row-staggered 60% split board with split spacebars: 63 keys.
        Split60Staggered = "split-60-staggered",
        /// A row-staggered 65% split board with right column, arrows and split spacebars: 70 keys.
        Split65Staggered = "split-65-staggered",
    }
}

impl ExampleBoard {
    /// Its layout, as a file would have it.
    #[must_use]
    pub fn layout(self) -> LayoutFile {
        match self {
            Self::Hhkb7u => hhkb::layout(),
            Self::SixtyAnsi => boards::sixty(),
            Self::SixtyIso => boards::sixty_iso(),
            Self::SixtyIsoTsangan => boards::sixty_iso_tsangan(),
            Self::SixtyTsangan => boards::sixty_tsangan(),
            Self::SixtyWkl => boards::sixty_wkl(),
            Self::SixtyAnsiSplit => boards::sixty_ansi_split(),
            Self::SixtyAnsiArrows => boards::sixty_ansi_arrows(),
            Self::Sixty2uShift => boards::sixty_2u_shift(),
            Self::SixtySplitSpace => boards::sixty_split_space(),
            Self::SixtySplit7u => boards::sixty_split_7u(),
            Self::SixtyFiveAnsi => boards::sixty_five(),
            Self::SixtyFiveIso => boards::sixty_five_iso(),
            Self::SixtyFiveAnsiCompact => boards::sixty_five_ansi_compact(),
            Self::SixtyFiveTsangan => boards::sixty_five_tsangan(),
            Self::SixtyFiveWkl => boards::sixty_five_wkl(),
            Self::SixtyFiveSplitBs => boards::sixty_five_split_bs(),
            Self::SixtyFiveXt => boards::sixty_five_xt(),
            Self::SeventyFiveAnsi => boards::seventy_five(),
            Self::SeventyFiveIso => boards::seventy_five_iso(),
            Self::SeventyFiveCompact => boards::seventy_five_compact(),
            Self::SeventyFiveWkl => boards::seventy_five_wkl(),
            Self::TklAnsi => boards::tenkeyless(),
            Self::TklIso => boards::tenkeyless_iso(),
            Self::TklTsangan => boards::tenkeyless_tsangan(),
            Self::TklWkl => boards::tenkeyless_wkl(),
            Self::TklF13Ansi => boards::tkl_f13_ansi(),
            Self::TklF13Wkl => boards::tkl_f13_wkl(),
            Self::TklF13Iso => boards::tkl_f13_iso(),
            Self::TklFrl => boards::tkl_frl(),
            Self::Compact1800 => boards::compact_1800(),
            Self::Compact1800Iso => boards::compact_1800_iso(),
            Self::Compact1800Southpaw => boards::compact_1800_southpaw(),
            Self::NinetySixAnsi => boards::ninety_six_ansi(),
            Self::FullAnsi => boards::full(),
            Self::FullIso => boards::full_iso(),
            Self::Numpad => boards::numpad(),
            Self::Ortho4x12 => boards::forty::ortho(),
            Self::Ortho4x12Grid => boards::forty::ortho_4x12_grid(),
            Self::Ortho4x122x2u => boards::forty::ortho_4x12_2x2u(),
            Self::Ortho5x12 => boards::forty::ortho_5x12(),
            Self::Ortho5x12Grid => boards::forty::ortho_5x12_grid(),
            Self::Ortho5x15 => boards::forty::ortho_5x15(),
            Self::FortyStaggered => boards::forty::forty_staggered(),
            Self::FortySplitSpace => boards::forty::forty_split_space(),
            Self::Forty12uSplit => boards::forty::forty_12u_split(),
            Self::Forty13u3u => boards::forty::forty_13u_3u(),
            Self::FortyFive13uArrows => boards::forty::forty_five_13u_arrows(),
            Self::ThirtyFive10uStaggered => boards::forty::thirty_five_10u_staggered(),
            Self::Alice => alice(Kind::Plain),
            Self::AliceSplitBs => alice(Kind::PlainSplitBs),
            Self::AliceArrows => alice(Kind::Arrows),
            Self::Alice75 => alice(Kind::Arrows75),
            Self::AliceArrowsIso => alice(Kind::IsoArrows),
            Self::ErgoUnibody3x6 => boards::ergo::unibody_3x6(),
            Self::ErgoUnibody4x6 => boards::ergo::unibody_4x6(),
            Self::Split3x6 => boards::split::three_by_six(),
            Self::Split3x5 => boards::split::three_by_five(),
            Self::Split4x6 => boards::split::four_by_six(),
            Self::Split4x6Splay => boards::split::four_by_six_splay(),
            Self::SplitThumb76 => boards::split::thumb_76(),
            Self::SplitOrtho4x12 => boards::split::ortho_4x12(),
            Self::Split60Staggered => boards::split::sixty_staggered(),
            Self::Split65Staggered => boards::split::sixty_five_staggered(),
        }
    }

    /// The keyboard family this built-in layout belongs to.
    #[must_use]
    pub const fn family(self) -> survey::Family {
        use survey::Family;
        match self {
            Self::Hhkb7u
            | Self::SixtyAnsi
            | Self::SixtyIso
            | Self::SixtyIsoTsangan
            | Self::SixtyTsangan
            | Self::SixtyWkl
            | Self::SixtyAnsiSplit
            | Self::SixtyAnsiArrows
            | Self::Sixty2uShift
            | Self::SixtySplitSpace
            | Self::SixtySplit7u => Family::Sixty,
            Self::SixtyFiveAnsi
            | Self::SixtyFiveIso
            | Self::SixtyFiveAnsiCompact
            | Self::SixtyFiveTsangan
            | Self::SixtyFiveWkl
            | Self::SixtyFiveSplitBs
            | Self::SixtyFiveXt => Family::SixtyFive,
            Self::SeventyFiveAnsi
            | Self::SeventyFiveIso
            | Self::SeventyFiveCompact
            | Self::SeventyFiveWkl => Family::SeventyFive,
            Self::TklAnsi
            | Self::TklIso
            | Self::TklTsangan
            | Self::TklWkl
            | Self::TklF13Ansi
            | Self::TklF13Wkl
            | Self::TklF13Iso
            | Self::TklFrl => Family::Tkl,
            Self::Compact1800
            | Self::Compact1800Iso
            | Self::Compact1800Southpaw
            | Self::NinetySixAnsi => Family::NinetySix,
            Self::FullAnsi | Self::FullIso => Family::FullSize,
            Self::Numpad => Family::Numpad,
            Self::Ortho4x12
            | Self::Ortho4x12Grid
            | Self::Ortho4x122x2u
            | Self::Ortho5x12
            | Self::Ortho5x12Grid
            | Self::Ortho5x15 => Family::Ortho,
            Self::FortyStaggered
            | Self::FortySplitSpace
            | Self::Forty12uSplit
            | Self::Forty13u3u
            | Self::FortyFive13uArrows
            | Self::ThirtyFive10uStaggered => Family::Forty,
            Self::Alice
            | Self::AliceSplitBs
            | Self::AliceArrows
            | Self::Alice75
            | Self::AliceArrowsIso => Family::Alice,
            Self::ErgoUnibody3x6 | Self::ErgoUnibody4x6 => Family::Ergo,
            Self::Split3x6
            | Self::Split3x5
            | Self::Split4x6
            | Self::Split4x6Splay
            | Self::SplitThumb76
            | Self::SplitOrtho4x12
            | Self::Split60Staggered
            | Self::Split65Staggered => Family::Split,
        }
    }

    /// Whether this built-in layout consists of two separate halves.
    #[must_use]
    pub const fn is_split(self) -> bool {
        matches!(
            self,
            Self::Split3x6
                | Self::Split3x5
                | Self::Split4x6
                | Self::Split4x6Splay
                | Self::SplitThumb76
                | Self::SplitOrtho4x12
                | Self::Split60Staggered
                | Self::Split65Staggered
        )
    }

    /// Whether this built-in layout uses physical ISO modifier/enter seats.
    #[must_use]
    pub const fn is_iso(self) -> bool {
        matches!(
            self,
            Self::SixtyIso
                | Self::SixtyIsoTsangan
                | Self::SixtyFiveIso
                | Self::SeventyFiveIso
                | Self::TklIso
                | Self::TklF13Iso
                | Self::Compact1800Iso
                | Self::FullIso
                | Self::AliceArrowsIso
        )
    }
}
