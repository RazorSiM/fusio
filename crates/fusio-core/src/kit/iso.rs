//! Composable ISO and international language kits, locales, bundles, and deduplication.
//!
//! Every built-in and custom ISO national layout is defined as a mapping from canonical physical
//! ISO seat positions (`` ` ``, `1`..`=`, `Q`..`]`, `A`..`'`, `ISO #`, `ISO \`, `Z`..`/`, `AltGr`)
//! to the legend printed at that position. From that single source of truth Fusio can:
//!
//! - build deduplicated single-region or multi-region add-on kits (`nordeuk`, `uk`, `de`, `fr`,
//!   `it`, `es`, any custom mix, or user-defined `locales/*.json`), automatically including
//!   sculpt-row alpha swaps (such as R2 `Z` / R4 `Y` for QWERTZ, and R2 `A`/`Z`, R3 `Q`/`M`, R4
//!   `W` for AZERTY),
//! - build full standalone 88-key localized TKL ISO kits, and
//! - localize any physical ISO keyboard layout for accurate coverage and 2D/3D previews.

use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::fs;
use std::io;
use std::path::Path;
use std::str::FromStr;
use std::sync::OnceLock;

use super::keyset::Keyset;
use super::kit::usual_homing;
use super::templates;
use crate::profile::SculptRow::{self, R1, R2, R3, R4};
use crate::profile::bottom_row::Rows;
use crate::profile::spec::CapSpec;
use crate::profile::{CapShape, Homing, ProfileId};
use crate::registry::registry;
use crate::schema::{
    self, KeyEntry, KeyHoming, KitFile, LegendEntry, LegendOptions, LocaleFile, LocaleRef, NameMap,
};
use crate::surface::legends::standard::{self, own_name};
use crate::{Diagnostic, FusioError, JsonPath, ValidationError};

const ALPHA: &str = "alpha";
const MOD: &str = "mod";
const ACCENT: &str = "accent";

registry! {
    /// A built-in ISO national keyboard layout.
    #[derive(Default)]
    pub enum IsoLocale ("ISO locale") {
        /// Physical US-ISO baseline (ISO Enter, 1.25u Shift, `AltGr`, ISO #, ISO \).
        #[default]
        Iso = "iso",
        /// United Kingdom (ISO-GB QWERTY).
        Uk = "uk",
        /// German (DE / AT QWERTZ).
        De = "de",
        /// Swedish and Finnish (Nordic QWERTY).
        SeFi = "se-fi",
        /// Danish (Nordic QWERTY).
        Dk = "dk",
        /// Norwegian (Nordic QWERTY).
        No = "no",
        /// French (AZERTY).
        Fr = "fr",
        /// Italian (QWERTY).
        It = "it",
        /// Spanish (QWERTY).
        Es = "es",
        /// Portuguese (QWERTY).
        Pt = "pt",
        /// Swiss German and French (QWERTZ).
        Ch = "ch",
        /// Belgian (AZERTY).
        Be = "be",
        /// Dutch (ISO).
        Nl = "nl",
        /// Polish (Programmers ISO).
        Pl = "pl",
        /// Czech (QWERTZ).
        Cz = "cz",
        /// Hungarian (QWERTZ).
        Hu = "hu",
        /// Icelandic (QWERTY).
        Is = "is",
        /// Turkish (Q).
        Tr = "tr",
    }
}

registry! {
    /// A named multi-region ISO kit bundle, combining and deduplicating its member locales.
    pub enum IsoBundle ("ISO bundle") {
        /// Physical ISO conversion keys for an ANSI base kit (ISO Enter, 1.25u Shift, 1.25u/1u/1.5u `AltGr`, ISO #, ISO \).
        IsoAddon = "iso-addon",
        /// Nordic: Swedish/Finnish, Danish, and Norwegian.
        Nordic = "nordic",
        /// `NorDe`: Nordic and German.
        Norde = "norde",
        /// `NorDeUK`: Nordic, German, and UK.
        Nordeuk = "nordeuk",
        /// Pan-European: UK, German, French, Italian, Spanish, and Nordic.
        Euro = "euro",
    }
}

registry! {
    /// Which physical ISO conversion keys to include in an ISO add-on kit.
    #[derive(Default)]
    pub enum IsoMods ("ISO mods") {
        /// Language keys only (no ISO Enter, 1.25u Shift, or `AltGr`).
        None = "none",
        /// Accent ISO Enter, 1.25u Left Shift, and 1.25u/1u/1.5u `AltGr`.
        #[default]
        Basic = "basic",
        /// Both accent and mod ISO Enter, 1.25u Left Shift, and 1.25u/1u/1.5u `AltGr`.
        Both = "both",
    }
}

impl IsoBundle {
    /// The display title for a kit built from this bundle.
    #[must_use]
    pub const fn title(self) -> &'static str {
        match self {
            Self::IsoAddon => "ISO Basics",
            Self::Nordic => "Nordic",
            Self::Norde => "NorDe",
            Self::Nordeuk => "NorDeUK",
            Self::Euro => "Euro",
        }
    }

    /// The member locales combined by this bundle.
    #[must_use]
    pub const fn locales(self) -> &'static [IsoLocale] {
        match self {
            Self::IsoAddon => &[IsoLocale::Iso],
            Self::Nordic => &[IsoLocale::SeFi, IsoLocale::Dk, IsoLocale::No],
            Self::Norde => &[IsoLocale::SeFi, IsoLocale::Dk, IsoLocale::No, IsoLocale::De],
            Self::Nordeuk => &[
                IsoLocale::SeFi,
                IsoLocale::Dk,
                IsoLocale::No,
                IsoLocale::De,
                IsoLocale::Uk,
            ],
            Self::Euro => &[
                IsoLocale::Uk,
                IsoLocale::De,
                IsoLocale::Fr,
                IsoLocale::It,
                IsoLocale::Es,
                IsoLocale::SeFi,
                IsoLocale::Dk,
                IsoLocale::No,
            ],
        }
    }
}

impl IsoLocale {
    /// A short human-readable title for kits and UI labels.
    #[must_use]
    pub const fn title(self) -> &'static str {
        match self {
            Self::Iso => "ISO Basics",
            Self::Uk => "UK ISO",
            Self::De => "German ISO",
            Self::SeFi => "Swedish-Finnish",
            Self::Dk => "Danish",
            Self::No => "Norwegian",
            Self::Fr => "French AZERTY",
            Self::It => "Italian ISO",
            Self::Es => "Spanish ISO",
            Self::Pt => "Portuguese ISO",
            Self::Ch => "Swiss ISO",
            Self::Be => "Belgian AZERTY",
            Self::Nl => "Dutch ISO",
            Self::Pl => "Polish ISO",
            Self::Cz => "Czech ISO",
            Self::Hu => "Hungarian ISO",
            Self::Is => "Icelandic ISO",
            Self::Tr => "Turkish Q",
        }
    }

    /// Short uppercase badge code for UI chips.
    #[must_use]
    pub const fn code(self) -> &'static str {
        match self {
            Self::Iso => "ISO",
            Self::Uk => "UK",
            Self::De => "DE",
            Self::SeFi => "SE/FI",
            Self::Dk => "DK",
            Self::No => "NO",
            Self::Fr => "FR",
            Self::It => "IT",
            Self::Es => "ES",
            Self::Pt => "PT",
            Self::Ch => "CH",
            Self::Be => "BE",
            Self::Nl => "NL",
            Self::Pl => "PL",
            Self::Cz => "CZ",
            Self::Hu => "HU",
            Self::Is => "IS",
            Self::Tr => "TR",
        }
    }

    /// Physical ISO seat overrides relative to US-ISO (`iso`).
    #[expect(
        clippy::too_many_lines,
        reason = "declarative lookup table covering all 18 European ISO national layouts"
    )]
    #[must_use]
    pub fn overrides(self) -> &'static [(&'static str, &'static str)] {
        match self {
            Self::Iso => &[],
            Self::Uk => &[
                ("`", "` ¬ ¦"),
                ("2", "2 \""),
                ("3", "3 £"),
                ("4", "4 $ €"),
                ("'", "' @"),
            ],
            Self::De => &[
                ("`", "^ °"),
                ("2", "2 \" ²"),
                ("3", "3 § ³"),
                ("6", "6 &"),
                ("7", "7 / {"),
                ("8", "8 ( ["),
                ("9", "9 ) ]"),
                ("0", "0 = }"),
                ("-", "ß ? \\"),
                ("=", "´ `"),
                ("Q", "Q @"),
                ("E", "E €"),
                ("Y", "Z"),
                ("[", "Ü"),
                ("]", "+ * ~"),
                (";", "Ö"),
                ("'", "Ä"),
                ("ISO #", "# '"),
                ("ISO \\", "< > |"),
                ("Z", "Y"),
                ("M", "M µ"),
                (",", ", ;"),
                (".", ". :"),
                ("/", "- _"),
            ],
            Self::SeFi => &[
                ("`", "§ ½"),
                ("2", "2 \" @"),
                ("3", "3 # £"),
                ("4", "4 ¤ $"),
                ("5", "5 % €"),
                ("6", "6 &"),
                ("7", "7 / {"),
                ("8", "8 ( ["),
                ("9", "9 ) ]"),
                ("0", "0 = }"),
                ("-", "+ ? \\"),
                ("=", "´ `"),
                ("E", "E €"),
                ("[", "Å"),
                ("]", "¨ ^ ~"),
                (";", "Ö"),
                ("'", "Ä"),
                ("ISO #", "' *"),
                ("ISO \\", "< > |"),
                (",", ", ;"),
                (".", ". :"),
                ("/", "- _"),
            ],
            Self::Dk => &[
                ("`", "½ §"),
                ("2", "2 \" @"),
                ("3", "3 # £"),
                ("4", "4 ¤ $"),
                ("5", "5 % €"),
                ("6", "6 &"),
                ("7", "7 / {"),
                ("8", "8 ( ["),
                ("9", "9 ) ]"),
                ("0", "0 = }"),
                ("-", "+ ?"),
                ("=", "´ ` |"),
                ("E", "E €"),
                ("[", "Å"),
                ("]", "¨ ^ ~"),
                (";", "Æ"),
                ("'", "Ø"),
                ("ISO #", "' *"),
                ("ISO \\", "< > \\"),
                (",", ", ;"),
                (".", ". :"),
                ("/", "- _"),
            ],
            Self::No => &[
                ("`", "| §"),
                ("2", "2 \" @"),
                ("3", "3 # £"),
                ("4", "4 ¤ $"),
                ("5", "5 % €"),
                ("6", "6 &"),
                ("7", "7 / {"),
                ("8", "8 ( ["),
                ("9", "9 ) ]"),
                ("0", "0 = }"),
                ("-", "+ ?"),
                ("=", "\\ ` ´"),
                ("E", "E €"),
                ("[", "Å"),
                ("]", "¨ ^ ~"),
                (";", "Ø"),
                ("'", "Æ"),
                ("ISO #", "' *"),
                ("ISO \\", "< >"),
                (",", ", ;"),
                (".", ". :"),
                ("/", "- _"),
            ],
            Self::Fr => &[
                ("`", "²"),
                ("1", "& 1"),
                ("2", "é 2 ~"),
                ("3", "\" 3 #"),
                ("4", "' 4 {"),
                ("5", "( 5 ["),
                ("6", "- 6 |"),
                ("7", "è 7 `"),
                ("8", "_ 8 \\"),
                ("9", "ç 9 ^"),
                ("0", "à 0 @"),
                ("-", ") ° ]"),
                ("=", "= + }"),
                ("Q", "A"),
                ("W", "Z"),
                ("E", "E €"),
                ("[", "^ ¨"),
                ("]", "$ £ ¤"),
                ("A", "Q"),
                (";", "M"),
                ("'", "ù %"),
                ("ISO #", "* µ"),
                ("ISO \\", "< >"),
                ("Z", "W"),
                ("M", ", ?"),
                (",", "; ."),
                (".", ": /"),
                ("/", "! §"),
            ],
            Self::It => &[
                ("`", "\\ |"),
                ("2", "2 \""),
                ("3", "3 £"),
                ("6", "6 &"),
                ("7", "7 /"),
                ("8", "8 ("),
                ("9", "9 )"),
                ("0", "0 ="),
                ("-", "' ?"),
                ("=", "ì ^"),
                ("E", "E €"),
                ("[", "è é ["),
                ("]", "+ * ]"),
                (";", "ò ç @"),
                ("'", "à ° #"),
                ("ISO #", "ù §"),
                ("ISO \\", "< >"),
                (",", ", ;"),
                (".", ". :"),
                ("/", "- _"),
            ],
            Self::Es => &[
                ("`", "º ª \\"),
                ("1", "1 ! |"),
                ("2", "2 \" @"),
                ("3", "3 · #"),
                ("4", "4 $ ~"),
                ("6", "6 & ¬"),
                ("7", "7 /"),
                ("8", "8 ("),
                ("9", "9 )"),
                ("0", "0 ="),
                ("-", "' ?"),
                ("=", "¡ ¿"),
                ("E", "E €"),
                ("[", "` ^ ["),
                ("]", "+ * ]"),
                (";", "Ñ"),
                ("'", "´ ¨ {"),
                ("ISO #", "Ç }"),
                ("ISO \\", "< >"),
                (",", ", ;"),
                (".", ". :"),
                ("/", "- _"),
            ],
            Self::Pt => &[
                ("`", "\\ |"),
                ("2", "2 \" @"),
                ("3", "3 # £"),
                ("4", "4 $ §"),
                ("5", "5 % €"),
                ("6", "6 &"),
                ("7", "7 / {"),
                ("8", "8 ( ["),
                ("9", "9 ) ]"),
                ("0", "0 = }"),
                ("-", "' ?"),
                ("=", "« »"),
                ("E", "E €"),
                ("[", "+ * ¨"),
                ("]", "key:punct:´ `"),
                (";", "Ç"),
                ("'", "º ª"),
                ("ISO #", "~ ^"),
                ("ISO \\", "< >"),
                (",", ", ;"),
                (".", ". :"),
                ("/", "- _"),
            ],
            Self::Ch => &[
                ("`", "§ °"),
                ("1", "1 + ¦"),
                ("2", "2 \" @"),
                ("3", "3 * #"),
                ("4", "4 ç"),
                ("6", "6 & ¬"),
                ("7", "7 / |"),
                ("8", "8 ( ¢"),
                ("9", "9 )"),
                ("0", "0 ="),
                ("-", "' ? ´"),
                ("=", "^ ` ~"),
                ("E", "E €"),
                ("Y", "Z"),
                ("[", "ü è ["),
                ("]", "¨ ! ]"),
                (";", "ö é"),
                ("'", "ä à {"),
                ("ISO #", "$ £ }"),
                ("ISO \\", "< > \\"),
                ("Z", "Y"),
                (",", ", ;"),
                (".", ". :"),
                ("/", "- _"),
            ],
            Self::Be => &[
                ("`", "² ³"),
                ("1", "& 1 |"),
                ("2", "é 2 @"),
                ("3", "\" 3 #"),
                ("4", "' 4"),
                ("5", "( 5"),
                ("6", "§ 6 ^"),
                ("7", "è 7"),
                ("8", "! 8"),
                ("9", "ç 9 {"),
                ("0", "à 0 }"),
                ("-", ") °"),
                ("=", "-"),
                ("Q", "A"),
                ("W", "Z"),
                ("E", "E €"),
                ("[", "^ ¨ ["),
                ("]", "$ * ]"),
                ("A", "Q"),
                (";", "M"),
                ("'", "ù % ´"),
                ("ISO #", "µ £ `"),
                ("ISO \\", "< > \\"),
                ("Z", "W"),
                ("M", ", ?"),
                (",", "; ."),
                (".", ": /"),
                ("/", "= + ~"),
            ],
            Self::Nl => &[
                ("`", "@ § ¬"),
                ("1", "1 ! ¹"),
                ("2", "2 \" ²"),
                ("3", "3 # ³"),
                ("4", "4 $ ¼"),
                ("5", "5 % ½"),
                ("6", "6 & ¾"),
                ("7", "7 _ £"),
                ("8", "8 ( {"),
                ("9", "9 ) }"),
                ("0", "0 '"),
                ("-", "/ ? \\"),
                ("=", "° ~ ¸"),
                ("E", "E €"),
                ("[", "¨ ^"),
                ("]", "* |"),
                (";", "+ ±"),
                ("'", "key:punct:´ `"),
                ("ISO #", "< >"),
                ("ISO \\", "] ["),
                (",", ", ;"),
                (".", ". :"),
                ("/", "- ="),
            ],
            Self::Pl => &[
                ("E", "E Ę"),
                ("O", "O Ó"),
                ("A", "A Ą"),
                ("S", "S Ś"),
                ("L", "L Ł"),
                ("Z", "Z Ż"),
                ("X", "X Ź"),
                ("C", "C Ć"),
                ("N", "N Ń"),
            ],
            Self::Cz => &[
                ("`", "; °"),
                ("1", "+ 1 ~"),
                ("2", "ě 2 ˇ"),
                ("3", "š 3 ^"),
                ("4", "č 4 ˘"),
                ("5", "ř 5 °"),
                ("6", "ž 6 ˛"),
                ("7", "ý 7 `"),
                ("8", "á 8 ˙"),
                ("9", "í 9 ´"),
                ("0", "é 0 ˝"),
                ("-", "= % ¨"),
                ("=", "´ ˇ ¸"),
                ("E", "E €"),
                ("Y", "Z"),
                ("[", "ú /"),
                ("]", ") ("),
                (";", "ů \""),
                ("'", "§ !"),
                ("ISO #", "¨ '"),
                ("Z", "Y"),
                (",", ", ?"),
                (".", ". :"),
                ("/", "- _"),
            ],
            Self::Hu => &[
                ("`", "0 §"),
                ("1", "1 '"),
                ("2", "2 \""),
                ("3", "3 +"),
                ("4", "4 !"),
                ("6", "6 /"),
                ("7", "7 ="),
                ("8", "8 ("),
                ("9", "9 )"),
                ("0", "Ö"),
                ("-", "Ü"),
                ("=", "Ó"),
                ("Y", "Z"),
                ("[", "Ő"),
                ("]", "Ú"),
                (";", "É"),
                ("'", "Á"),
                ("ISO #", "Ű"),
                ("ISO \\", "Í"),
                ("Z", "Y"),
                (",", ", ?"),
                (".", ". :"),
                ("/", "- _"),
            ],
            Self::Is => &[
                ("`", "° ¨"),
                ("2", "2 \""),
                ("6", "6 &"),
                ("7", "7 / {"),
                ("8", "8 ( ["),
                ("9", "9 ) ]"),
                ("0", "0 = }"),
                ("-", "Ö"),
                ("=", "-"),
                ("[", "Ð"),
                ("]", "key:punct:' ?"),
                (";", "Æ"),
                ("'", "´ '"),
                ("ISO #", "+ *"),
                ("ISO \\", "< > |"),
                (",", ", ;"),
                (".", ". :"),
                ("/", "Þ"),
            ],
            Self::Tr => &[
                ("`", "\" é"),
                ("2", "2 ' £"),
                ("3", "3 ^ #"),
                ("4", "4 + $"),
                ("5", "5 % ½"),
                ("6", "6 &"),
                ("7", "7 / {"),
                ("8", "8 ( ["),
                ("9", "9 ) ]"),
                ("0", "0 = }"),
                ("-", "* ? \\"),
                ("=", "- _ |"),
                ("Q", "Q @"),
                ("E", "E €"),
                ("[", "Ğ"),
                ("]", "Ü"),
                (";", "Ş"),
                ("'", "İ"),
                ("ISO #", ", ;"),
                ("ISO \\", "< > |"),
                (",", "Ö"),
                (".", "Ç"),
                ("/", ". :"),
            ],
        }
    }
}

/// Either a single built-in [`IsoLocale`] or a named multi-region [`IsoBundle`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IsoChoice {
    Bundle(IsoBundle),
    Locale(IsoLocale),
}

impl IsoChoice {
    /// Expand to its constituent built-in locales.
    #[must_use]
    pub fn locales(self) -> Vec<IsoLocale> {
        match self {
            Self::Bundle(bundle) => bundle.locales().to_vec(),
            Self::Locale(locale) => vec![locale],
        }
    }

    /// Display title for this choice.
    #[must_use]
    pub const fn title(self) -> &'static str {
        match self {
            Self::Bundle(bundle) => bundle.title(),
            Self::Locale(locale) => locale.title(),
        }
    }

    /// Slug suitable for a kit filename (`nordeuk`, `fr`, `uk`, …).
    #[must_use]
    pub const fn slug(self) -> &'static str {
        match self {
            Self::Bundle(bundle) => bundle.as_str(),
            Self::Locale(locale) => locale.as_str(),
        }
    }
}

impl FromStr for IsoChoice {
    type Err = String;

    fn from_str(text: &str) -> Result<Self, Self::Err> {
        let lower = text.trim().to_ascii_lowercase();
        if let Ok(bundle) = lower.parse::<IsoBundle>() {
            return Ok(Self::Bundle(bundle));
        }
        if let Ok(locale) = lower.parse::<IsoLocale>() {
            return Ok(Self::Locale(locale));
        }
        let bundles: Vec<_> = IsoBundle::ALL
            .iter()
            .copied()
            .map(IsoBundle::as_str)
            .collect();
        let locales: Vec<_> = IsoLocale::ALL
            .iter()
            .copied()
            .map(IsoLocale::as_str)
            .collect();
        Err(format!(
            "unknown ISO locale or bundle '{text}' (bundles: {}; locales: {})",
            bundles.join(", "),
            locales.join(", ")
        ))
    }
}

// ----------------------------------------------------------------------- physical ISO seats

/// A remappable physical seat on a standard ISO keyboard.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct IsoSeat {
    /// Canonical ANSI/US-ISO legend identifying this physical position.
    pub id: &'static str,
    /// Sculpt row of this seat on Cherry (and SA main rows).
    pub row: SculptRow,
    /// Default style (`alpha` or `mod`).
    pub style: &'static str,
    /// Width in units (1.0 for all main-block keys, 1.25 for `AltGr`).
    pub width: f64,
    /// Whether this seat already exists on a US-ANSI `base` kit with the same row and legend.
    pub in_ansi: bool,
}

const fn alpha_seat(id: &'static str, row: SculptRow) -> IsoSeat {
    IsoSeat {
        id,
        row,
        style: ALPHA,
        width: 1.0,
        in_ansi: true,
    }
}

const fn iso_only_seat(id: &'static str, row: SculptRow) -> IsoSeat {
    IsoSeat {
        id,
        row,
        style: ALPHA,
        width: 1.0,
        in_ansi: false,
    }
}

/// Every remappable physical ISO seat, in natural left-to-right row order (`R1` → `R4`).
pub const ISO_SEATS: &[IsoSeat] = &[
    // R1: number row (13 keys)
    alpha_seat("`", R1),
    alpha_seat("1", R1),
    alpha_seat("2", R1),
    alpha_seat("3", R1),
    alpha_seat("4", R1),
    alpha_seat("5", R1),
    alpha_seat("6", R1),
    alpha_seat("7", R1),
    alpha_seat("8", R1),
    alpha_seat("9", R1),
    alpha_seat("0", R1),
    alpha_seat("-", R1),
    alpha_seat("=", R1),
    // R2: top alpha row (12 keys)
    alpha_seat("Q", R2),
    alpha_seat("W", R2),
    alpha_seat("E", R2),
    alpha_seat("R", R2),
    alpha_seat("T", R2),
    alpha_seat("Y", R2),
    alpha_seat("U", R2),
    alpha_seat("I", R2),
    alpha_seat("O", R2),
    alpha_seat("P", R2),
    alpha_seat("[", R2),
    alpha_seat("]", R2),
    // R3: home row (12 keys)
    alpha_seat("A", R3),
    alpha_seat("S", R3),
    alpha_seat("D", R3),
    alpha_seat("F", R3),
    alpha_seat("G", R3),
    alpha_seat("H", R3),
    alpha_seat("J", R3),
    alpha_seat("K", R3),
    alpha_seat("L", R3),
    alpha_seat(";", R3),
    alpha_seat("'", R3),
    iso_only_seat("ISO #", R3),
    // R4: bottom alpha row (11 keys)
    iso_only_seat("ISO \\", R4),
    alpha_seat("Z", R4),
    alpha_seat("X", R4),
    alpha_seat("C", R4),
    alpha_seat("V", R4),
    alpha_seat("B", R4),
    alpha_seat("N", R4),
    alpha_seat("M", R4),
    alpha_seat(",", R4),
    alpha_seat(".", R4),
    alpha_seat("/", R4),
];

/// Look up a physical ISO seat by its canonical ID.
#[must_use]
pub fn iso_seat(id: &str) -> Option<&'static IsoSeat> {
    ISO_SEATS.iter().find(|seat| seat.id == id)
}

// ------------------------------------------------------------------------- resolved locales

/// A fully resolved ISO locale: built-in or loaded from a custom `LocaleFile`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResolvedLocale {
    pub name: String,
    /// Map of canonical ISO seat ID → localized legend, for every seat whose legend differs from
    /// US-ISO (`iso`).
    pub overrides: BTreeMap<String, String>,
}

impl ResolvedLocale {
    /// Resolve one of the built-in ISO locales.
    #[must_use]
    pub fn builtin(locale: IsoLocale) -> Self {
        let overrides = locale
            .overrides()
            .iter()
            .map(|(seat, legend)| ((*seat).to_owned(), (*legend).to_owned()))
            .collect();
        Self {
            name: locale.title().to_owned(),
            overrides,
        }
    }

    /// Resolve a custom [`LocaleFile`], validating that every key names a physical ISO seat and
    /// every legend value is structurally valid.
    pub fn from_file(file: &LocaleFile, path: &str) -> Result<Self, ValidationError> {
        let mut problems = ValidationError::new();
        let mut resolved = Self::builtin(file.base);
        if !file.name.trim().is_empty() {
            file.name.trim().clone_into(&mut resolved.name);
        }
        for (seat, legend) in file.keys.iter() {
            let key_path = JsonPath::root().key("keys").key(seat);
            if iso_seat(seat).is_none() {
                let valid: Vec<_> = ISO_SEATS.iter().map(|s| s.id).collect();
                problems.push(Diagnostic::new(
                    path,
                    key_path,
                    "unknown-iso-seat",
                    format!(
                        "unknown ISO seat '{seat}' (expected one of: {})",
                        valid.join(", ")
                    ),
                ));
                continue;
            }
            if legend.trim().is_empty() {
                problems.push(Diagnostic::new(
                    path,
                    key_path,
                    "invalid-legend",
                    "legend cannot be empty",
                ));
                continue;
            }
            if let Some(spec) = legend.strip_prefix(standard::KEY) {
                if standard::parse_key_spec(spec).is_none() && !is_standard_legend(spec) {
                    problems.push(Diagnostic::new(
                        path,
                        key_path,
                        "invalid-legend",
                        format!("malformed dynamic key legend '{legend}'"),
                    ));
                    continue;
                }
            } else if let Some(text) = legend.strip_prefix(standard::TEXT)
                && text.trim().is_empty()
            {
                problems.push(Diagnostic::new(
                    path,
                    key_path,
                    "invalid-legend",
                    format!("literal legend '{legend}' cannot be empty"),
                ));
                continue;
            }
            if legend == seat {
                resolved.overrides.remove(seat);
            } else {
                resolved.overrides.insert(seat.to_owned(), legend.clone());
            }
        }
        problems.into_result(resolved)
    }

    /// Validate that every legend referenced by this locale is either a standard legend, a valid
    /// `key:`/`text:` spec, or defined in `known_custom` (`keyset.legends`).
    #[must_use]
    pub fn validate_legends(
        &self,
        path: &str,
        known_custom: &NameMap<LegendEntry>,
    ) -> ValidationError {
        let mut problems = ValidationError::new();
        for (seat, legend) in &self.overrides {
            let valid = if let Some(spec) = legend.strip_prefix(standard::KEY) {
                standard::parse_key_spec(spec).is_some() || is_standard_legend(spec)
            } else if let Some(text) = legend.strip_prefix(standard::TEXT) {
                !text.trim().is_empty()
            } else {
                is_standard_legend(legend) || known_custom.contains(legend)
            };
            if !valid {
                problems.push(Diagnostic::new(
                    path,
                    JsonPath::root().key("keys").key(seat),
                    "unknown-legend",
                    format!(
                        "unknown legend '{legend}' (not a standard legend, `key:`/`text:` spec, \
                         or keyset legend)"
                    ),
                ));
            }
        }
        problems
    }

    /// Load a [`LocaleRef`] directly from disk (for standalone CLI commands like `coverage` or
    /// `kit iso --locale-file`).
    pub fn load(locale: &LocaleRef) -> Result<Self, FusioError> {
        let file = match locale {
            LocaleRef::Builtin(builtin) => return Ok(Self::builtin(*builtin)),
            LocaleRef::File(file) => file,
        };
        Self::load_file(Path::new(file))
    }

    /// Read and validate a custom locale JSON file from disk.
    pub fn load_file(path: &Path) -> Result<Self, FusioError> {
        let file = path.display().to_string();
        let text = fs::read_to_string(path).map_err(|error| match error.kind() {
            io::ErrorKind::NotFound | io::ErrorKind::NotADirectory => {
                Diagnostic::new(&file, "", "missing-file", "there is no such file").into()
            }
            io::ErrorKind::InvalidData => {
                Diagnostic::new(&file, "", "not-json", "it is not UTF-8 text").into()
            }
            _ => FusioError::io(path, error),
        })?;
        let mut problems = ValidationError::new();
        match schema::read::<LocaleFile>(&text, &file, &mut problems) {
            Some(parsed) => Ok(Self::from_file(&parsed, &file)?),
            None => Err(problems.into()),
        }
    }

    /// The legend printed on a physical ISO seat in this locale (`None` if unchanged from US-ISO).
    #[must_use]
    pub fn legend_for(&self, seat: &str) -> Option<&str> {
        self.overrides.get(seat).map(String::as_str)
    }

    /// Every main-block cap `(seat, legend)` that differs from a US-ANSI `base` kit (including
    /// `ISO #`, `ISO \`, and any sculpt-row alpha swaps such as R2 `Z` / R4 `Y`).
    #[must_use]
    pub fn delta_caps(&self) -> Vec<(&'static IsoSeat, String)> {
        let mut out = Vec::new();
        for seat in ISO_SEATS {
            let legend = self.legend_for(seat.id).unwrap_or(seat.id);
            if !seat.in_ansi || legend != seat.id {
                out.push((seat, legend.to_owned()));
            }
        }
        out
    }
}

// ------------------------------------------------------------------- composable kit builder

/// Options for generating a composable ISO kit.
#[derive(Debug, Clone)]
pub struct IsoKitOptions<'a> {
    /// Display name of the generated kit (`None`: derived automatically from the locales).
    pub name: Option<String>,
    /// One or more resolved ISO locales to combine and deduplicate.
    pub locales: Vec<ResolvedLocale>,
    /// Target profile and bottom sculpt row.
    pub rows: Rows,
    /// When true, build a full standalone 88-key localized TKL ISO kit (requires exactly 1 locale).
    pub full: bool,
    /// Which physical ISO conversion keys (ISO Enter, 1.25u Shift, 1.25u/1u/1.5u `AltGr`) to include in add-on mode.
    pub iso_mods: IsoMods,
    /// Optional existing keyset for style remapping and (when `dedupe` is true in add-on mode)
    /// deduplicating caps already supplied.
    pub existing: Option<&'a Keyset>,
    /// When true (and `full` is false with `existing: Some(...)`), strip caps already supplied by
    /// `existing`.
    pub dedupe: bool,
    /// Legend options to set on the generated kit.
    pub legends: LegendOptions,
}

/// Result of building a composable ISO kit.
#[derive(Debug, Clone, PartialEq)]
pub struct IsoKitBuilt {
    pub kit: KitFile,
    /// How many caps were skipped because `existing` already supplies them.
    pub duplicates_skipped: usize,
}

/// Build a composable, deduplicated ISO kit (add-on or full standalone TKL ISO).
#[expect(
    clippy::too_many_lines,
    reason = "handles full standalone localization, multi-locale delta merging, dedupe and packing"
)]
pub fn build_iso_kit(options: IsoKitOptions<'_>) -> Result<IsoKitBuilt, ValidationError> {
    if options.locales.is_empty() {
        return Err(Diagnostic::new(
            "",
            "",
            "no-locales",
            "at least one ISO locale or bundle is required",
        )
        .into());
    }
    if options.full && options.locales.len() > 1 {
        return Err(Diagnostic::new(
            "",
            "",
            "multiple-locales-full",
            "--full builds a single standalone TKL ISO board kit and accepts only one locale",
        )
        .into());
    }

    let kit_name = options
        .name
        .filter(|n| !n.trim().is_empty())
        .unwrap_or_else(|| default_kit_name(&options.locales, options.full));

    if options.full {
        let locale = &options.locales[0];
        let mut kit = templates::tkl_iso_kit(options.rows);
        kit.name = kit_name;
        kit.legends = options.legends;
        for key in &mut kit.keys {
            let seat_id = key.legend.clone();
            if let Some(iso) = iso_seat(&seat_id)
                && (key.w - iso.width).abs() <= 1e-3
                && (key.h - 1.0).abs() <= 1e-3
                && key.row == iso.row
                && let Some(mapped) = locale.legend_for(&seat_id)
            {
                mapped.clone_into(&mut key.legend);
                key.homing =
                    seat_homing_override(&seat_id, mapped, options.rows.profile, &kit.legends);
            }
        }
        if let Some(existing) = options.existing {
            remap_styles(&mut kit.keys, existing);
        }
        return Ok(IsoKitBuilt {
            kit,
            duplicates_skipped: 0,
        });
    }

    // Add-on mode: collect unique delta caps across all requested locales, ordered by sculpt row
    // and canonical seat column, then physical ISO conversion keys.
    let mut by_row: BTreeMap<u8, Vec<KeyEntry>> = BTreeMap::new();
    let mut seen: BTreeSet<(SculptRow, String, Option<Homing>)> = BTreeSet::new();

    for seat in ISO_SEATS {
        for locale in &options.locales {
            let legend = locale.legend_for(seat.id).unwrap_or(seat.id);
            if seat.in_ansi && legend == seat.id {
                continue;
            }
            let homing =
                seat_homing_override(seat.id, legend, options.rows.profile, &options.legends);
            let effective_homing = homing.map_or_else(
                || {
                    usual_homing(
                        options.rows.profile,
                        legend,
                        CapShape::Plain,
                        &options.legends,
                    )
                },
                Option::from,
            );
            if is_reused_from_ansi(
                seat,
                legend,
                effective_homing,
                locale,
                options.rows.profile,
                &options.legends,
            ) {
                continue;
            }
            if !seen.insert((seat.row, own_name(legend).to_owned(), effective_homing)) {
                continue;
            }
            let mut key = KeyEntry::new(0.0, 0.0, seat.row, seat.style, legend);
            key.w = seat.width;
            key.homing = homing;
            by_row.entry(row_order(seat.row)).or_default().push(key);
        }
    }

    let mut keys: Vec<KeyEntry> = by_row.into_values().flatten().collect();

    // Append physical ISO conversion keys (ISO Enter, 1.25u Shift, 1.25u/1u/1.5u AltGr).
    let mut phys: Vec<KeyEntry> = Vec::new();
    if options.iso_mods != IsoMods::None {
        let mut shift = KeyEntry::new(0.0, 0.0, R4, MOD, "Shift");
        shift.w = 1.25;
        phys.push(shift);

        for width in [1.25, 1.0, 1.5] {
            let mut altgr = KeyEntry::new(0.0, 0.0, options.rows.bottom, MOD, "AltGr");
            altgr.w = width;
            phys.push(altgr);
        }

        let mut accent_enter = KeyEntry::new(0.0, 0.0, R3, ACCENT, "Enter");
        accent_enter.w = 1.5;
        accent_enter.h = 2.0;
        accent_enter.shape = Some(CapShape::Iso);
        phys.push(accent_enter);

        if options.iso_mods == IsoMods::Both {
            let mut mod_enter = KeyEntry::new(0.0, 0.0, R3, MOD, "Enter");
            mod_enter.w = 1.5;
            mod_enter.h = 2.0;
            mod_enter.shape = Some(CapShape::Iso);
            phys.push(mod_enter);
        }
    }
    keys.extend(phys);

    // Remap styles gracefully whenever an existing keyset doesn't use alpha/mod/accent.
    if let Some(existing) = options.existing {
        remap_styles(&mut keys, existing);
    }

    let mut duplicates_skipped = 0;
    if options.dedupe
        && let Some(existing) = options.existing
    {
        let (unique, skipped) = dedupe_entries_against(existing, &keys, &options.legends);
        keys = unique;
        duplicates_skipped = skipped;
    }

    pack_iso_keys(&mut keys);

    Ok(IsoKitBuilt {
        kit: KitFile {
            name: kit_name,
            legends: options.legends,
            keys,
            ..KitFile::default()
        },
        duplicates_skipped,
    })
}

/// Strip entries already supplied by `existing` (preserving multiplicity) and return `(unique, skipped)`.
#[must_use]
pub fn dedupe_entries_against(
    existing: &Keyset,
    entries: &[KeyEntry],
    legends: &LegendOptions,
) -> (Vec<KeyEntry>, usize) {
    type CapKey = (CapSpec, String);
    let mut supply: BTreeMap<CapKey, usize> = BTreeMap::new();
    for (_, key) in existing.keys() {
        let id = (key.cap, own_name(&key.legend).to_owned());
        *supply.entry(id).or_insert(0) += 1;
    }

    let profile: ProfileId = existing.profile;
    let mut unique = Vec::new();
    let mut skipped = 0;
    for entry in entries {
        let cap = CapSpec::new(
            profile,
            entry.row,
            [entry.w, entry.h],
            entry.cap_shape(),
            entry.cap_homing(profile, legends),
            entry.window,
        )
        .ok();
        if let Some(cap) = cap {
            let key = (cap, own_name(&entry.legend).to_owned());
            if let Some(count) = supply.get_mut(&key)
                && *count > 0
            {
                *count -= 1;
                skipped += 1;
                continue;
            }
        }
        unique.push(entry.clone());
    }
    (unique, skipped)
}

/// Lay out ISO add-on keys cleanly by sculpt row (wrapping at 15u) with ISO Enter keys placed
/// cleanly without overlapping any row.
pub fn pack_iso_keys(keys: &mut [KeyEntry]) {
    const MAX_ROW_WIDTH: f64 = 15.0;
    if keys.is_empty() {
        return;
    }
    // Keep tall ISO Enters grouped at the end so 1u rows stay compact and aligned.
    keys.sort_by(|a, b| {
        let tall_a = a.h > 1.0;
        let tall_b = b.h > 1.0;
        tall_a
            .cmp(&tall_b)
            .then_with(|| row_order(a.row).cmp(&row_order(b.row)))
    });

    let mut y = 0.0_f64;
    let mut x = 0.0_f64;
    let mut row_h = 0.0_f64;
    let mut current_row = keys[0].row;
    let mut current_tall = keys[0].h > 1.0;

    for entry in keys.iter_mut() {
        let is_tall = entry.h > 1.0;
        let new_group = entry.row != current_row || is_tall != current_tall;
        let wraps = x > 0.0 && x + entry.w > MAX_ROW_WIDTH + 1e-6;
        if new_group || wraps {
            y = round_quarter(y + row_h.max(1.0));
            x = 0.0;
            row_h = 0.0;
            current_row = entry.row;
            current_tall = is_tall;
        }
        entry.x = (x * 1e6).round() / 1e6 + 0.0;
        entry.y = (y * 1e6).round() / 1e6 + 0.0;
        x = round_quarter(x + entry.w);
        row_h = row_h.max(entry.h);
    }
}

fn default_kit_name(locales: &[ResolvedLocale], full: bool) -> String {
    if let [only] = locales {
        return if full {
            format!("{} TKL", only.name)
        } else {
            only.name.clone()
        };
    }
    let names: Vec<&str> = locales.iter().map(|l| l.name.as_str()).collect();
    // Recognize standard bundle combinations by name.
    for &bundle in IsoBundle::ALL {
        let members: BTreeSet<&str> = bundle.locales().iter().map(|l| l.title()).collect();
        let given: BTreeSet<&str> = names.iter().copied().collect();
        if members == given {
            return bundle.title().to_owned();
        }
    }
    if names.len() <= 3 {
        names.join(" + ")
    } else {
        format!("ISO International ({} locales)", names.len())
    }
}

fn remap_styles(keys: &mut [KeyEntry], existing: &Keyset) {
    let has = |name: &str| existing.styles.iter().any(|s| s.name == name);
    let fallback = existing.styles.first().map_or(ALPHA, |s| s.name.as_str());
    for key in keys {
        if !has(&key.style) {
            if key.style == ACCENT && has(MOD) {
                MOD.clone_into(&mut key.style);
            } else {
                fallback.clone_into(&mut key.style);
            }
        }
    }
}

const fn row_order(row: SculptRow) -> u8 {
    match row {
        SculptRow::R0 => 0,
        SculptRow::R1 => 1,
        SculptRow::R2 => 2,
        SculptRow::R3 => 3,
        SculptRow::R4 => 4,
        SculptRow::R5 => 5,
    }
}

fn round_quarter(units: f64) -> f64 {
    ((units * 4.0 - 1e-9).ceil() / 4.0) + 0.0
}

fn is_standard_legend(id: &str) -> bool {
    static NAMES: OnceLock<HashSet<String>> = OnceLock::new();
    NAMES
        .get_or_init(|| standard::names().into_iter().map(|n| n.name).collect())
        .contains(id)
}

/// Physical homing override when a locale moves a legend onto or off a physical index seat
/// (`F`/`J`), so homing stays on the R3 index seats and never migrates to another row.
fn seat_homing_override(
    seat_id: &str,
    mapped_legend: &str,
    profile: ProfileId,
    options: &LegendOptions,
) -> Option<KeyHoming> {
    let seat_homing = usual_homing(profile, seat_id, CapShape::Plain, options);
    let legend_homing = usual_homing(profile, mapped_legend, CapShape::Plain, options);
    if seat_homing == legend_homing {
        None
    } else {
        Some(KeyHoming::from(seat_homing))
    }
}

/// Whether a US-ANSI `base` kit already supplies this cap on the exact same sculpt row with
/// matching homing, and the original ANSI seat itself is remapped away in `locale` (so that cap is
/// free to reuse without duplication).
fn is_reused_from_ansi(
    seat: &IsoSeat,
    legend: &str,
    effective_homing: Option<Homing>,
    locale: &ResolvedLocale,
    profile: ProfileId,
    options: &LegendOptions,
) -> bool {
    let canon = own_name(legend);
    let Some(ansi_seat) = iso_seat(canon) else {
        return false;
    };
    if !ansi_seat.in_ansi || ansi_seat.row != seat.row {
        return false;
    }
    if locale.legend_for(ansi_seat.id).is_none() {
        return false;
    }
    let ansi_homing = usual_homing(profile, ansi_seat.id, CapShape::Plain, options);
    effective_homing == ansi_homing
}
