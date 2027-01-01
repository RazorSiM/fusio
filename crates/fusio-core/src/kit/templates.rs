//! Ready-made kits for common keyboards, and projects to start from.

use std::collections::BTreeMap;

use kurbo::{Affine, Rect};

use super::keyset::KEYSET_FILE;
use super::kit::KitBuilder;
use crate::FusioError;
use crate::colour::HexColour;
use crate::profile::CapShape;
use crate::profile::SculptRow::{R1, R2, R3, R4};
use crate::profile::bottom_row::{self, Place, Rows};
use crate::registry::registry;
use crate::schema::{
    self, ColourRef, Fonts, KeyEntry, KeysetFile, KitEntry, KitFile, NameMap, SchemaVersion, Style,
};

/// The style of letters, digits and the Space.
const ALPHA: &str = "alpha";
/// The style of modifiers and all other keys.
const MOD: &str = "mod";
/// The style of Esc and Enter.
const ACCENT: &str = "accent";

const DIGITS: &str = "1234567890-=";
const ARROWS: [&str; 3] = ["Left", "Down", "Right"];

registry! {
    /// A keyboard to scaffold a whole kit for. Its keys have the styles `alpha`, `mod` and `accent`.
    pub enum KitPreset ("kit preset") {
        /// A tenkeyless board, ANSI: 87 keys.
        TklBase = "tkl-base",
        /// A 65% board with a gap before the arrows, ANSI, and 4 keys for other boards: 71 keys.
        SixtyFive = "65",
        /// An HHKB-style 60% board with a 7u spacebar: 60 keys.
        Hhkb = "hhkb",
        /// A numpad, with a 1u 0 for compact boards: 18 keys.
        Numpad = "numpad",
        /// A tenkeyless board, ISO: 88 keys.
        Iso = "iso",
        /// A 40% board of 12 by 4 with a 2u spacebar: 47 keys.
        Forty = "40",
        /// A 40% board with staggered rows and a 6.25u spacebar: 43 keys.
        FortyStaggered = "40-staggered",
        /// The bottom row of a tsangan board, with a 7u spacebar between keys of 1.5u and 1u: 7 keys.
        Tsangan = "tsangan",
        /// What an Alice has besides `tkl-base`, or `iso` for one with ISO keys: 15 keys.
        Alice = "alice",
        /// What a split board with three rows of six needs besides a 40% kit: 3 keys, of which two are
        /// 1.5u high for the thumbs.
        Split = "split",
    }
}

/// What is in front of the lower letters, in kits that only have some keys of a keyboard: there, the
/// places of the keys do not say it.
const BOTTOM_ROW: [&str; 7] = ["Ctrl", "Win", "Alt", "Menu", "Fn", "Space", "Enter"];

impl KitPreset {
    /// The kit for a profile, or for a keyset with another row at the bottom: its keys have the rows
    /// that such caps have in their places.
    #[must_use]
    pub fn kit_of(self, rows: impl Into<Rows>) -> KitFile {
        let caps = rows.into();
        let mut kit = self.kit();
        let places = kit.keys.iter().map(|key| Place {
            rect: Rect::new(key.x, key.y, key.x + key.w, key.y + key.h),
            turn: Affine::IDENTITY,
            row: key.row,
        });
        let rows = bottom_row::sculpted(caps, &places.collect::<Vec<_>>());
        if !matches!(self, Self::Tsangan | Self::Alice | Self::Split) {
            for (key, row) in kit.keys.iter_mut().zip(rows) {
                key.row = row;
            }
            return kit;
        }
        let mut before = String::new();
        for key in &mut kit.keys {
            // The key after a short Shift is beside it on the keyboard too.
            if key.row == R4 && BOTTOM_ROW.contains(&key.legend.as_str()) && before != "Shift" {
                key.row = caps.bottom;
            }
            before.clone_from(&key.legend);
        }
        // One Alice has its second Fn beside the Shift, the other in the bottom row. Where those are
        // not of one row, that takes a cap more.
        let second = kit.keys.iter().rev().find(|key| key.legend == "Fn");
        if let Some(second) = second.filter(|key| self == Self::Alice && key.row != R4) {
            let right = kit.keys.iter().filter(|key| (key.y - second.y).abs() < 0.5);
            let right = right.map(|key| key.x + key.w).fold(0.0, f64::max);
            let more = KeyEntry {
                x: right,
                ..second.clone()
            };
            kit.keys.push(more);
        }
        kit
    }

    /// The kit for Cherry profile caps, whose rows are the names that layouts have for places.
    #[must_use]
    pub fn kit(self) -> KitFile {
        match self {
            Self::TklBase => tenkeyless("Base", false),
            Self::SixtyFive => sixty_five(),
            Self::Hhkb => hhkb(),
            Self::Numpad => numpad(),
            Self::Iso => tenkeyless("ISO Base", true),
            Self::Forty => forty(),
            Self::FortyStaggered => forty_staggered(),
            Self::Tsangan => tsangan(),
            Self::Alice => alice(),
            Self::Split => split(),
        }
    }
}

/// Six rows, with the navigation keys on the right.
fn tenkeyless(name: &str, iso: bool) -> KitFile {
    let mut kit = KitBuilder::new(name);
    kit.row(0.0, 0.0, R1, ACCENT)
        .keys(["Esc"])
        .gap(1.0)
        .style(MOD)
        .keys(["F1", "F2", "F3", "F4"])
        .gap(0.5)
        .style(ALPHA)
        .keys(["F5", "F6", "F7", "F8"])
        .gap(0.5)
        .style(MOD)
        .keys(["F9", "F10", "F11", "F12"])
        .gap(0.25)
        .keys(["Print Screen", "Scroll Lock", "Pause"]);
    kit.row(0.0, 1.25, R1, ALPHA)
        .keys(["`"])
        .keys(DIGITS.chars())
        .style(MOD)
        .wide(2.0, "Backspace")
        .gap(0.25)
        .keys(["Insert", "Home", "Page Up"]);

    let mut row = kit.row(0.0, 2.25, R2, MOD);
    row.wide(1.5, "Tab")
        .style(ALPHA)
        .keys("QWERTYUIOP[]".chars());
    if iso {
        row.style(ACCENT).add("Enter", |key| {
            // It reaches down to the home row, whose sculpt it has.
            (key.w, key.h, key.row) = (1.5, 2.0, R3);
            key.shape = Some(CapShape::Iso);
        });
        row.style(MOD);
    } else {
        row.style(MOD).wide(1.5, "\\");
    }
    row.gap(0.25).keys(["Delete", "End", "Page Down"]);

    let mut row = kit.row(0.0, 3.25, R3, MOD);
    row.wide(1.75, "Caps Lock")
        .style(ALPHA)
        .keys("ASDFGHJKL;'".chars());
    if iso {
        row.keys(["ISO #"]);
    } else {
        row.style(ACCENT).wide(2.25, "Enter");
    }

    let mut row = kit.row(0.0, 4.25, R4, MOD);
    if iso {
        row.wide(1.25, "Shift").style(ALPHA).keys(["ISO \\"]);
    } else {
        row.wide(2.25, "Shift").style(ALPHA);
    }
    row.keys("ZXCVBNM,./".chars())
        .style(MOD)
        .wide(2.75, "Shift")
        .gap(1.25)
        .keys(["Up"]);
    kit.row(0.0, 5.25, R4, MOD)
        .wide(1.25, "Ctrl")
        .wide(1.25, "Win")
        .wide(1.25, "Alt")
        .style(ALPHA)
        .wide(6.25, "Space")
        .style(MOD)
        .wide(1.25, if iso { "AltGr" } else { "Alt" })
        .wide(1.25, "Win")
        .wide(1.25, "Menu")
        .wide(1.25, "Ctrl")
        .gap(0.25)
        .keys(ARROWS);
    kit.build()
}

/// The keys of the board, and below them a few that many others have instead: a Home where this one
/// has Delete, and three 1u modifiers right of the space.
fn sixty_five() -> KitFile {
    let mut kit = sixty_five_board();
    kit.row(0.0, 5.25, R1, MOD).keys(["Home"]);
    kit.row(1.25, 5.25, R4, MOD).keys(["Alt", "Fn", "Ctrl"]);
    kit.build()
}

/// Five rows of 16u, with a gap before the arrows: a key for each seat of the example board.
pub(crate) fn sixty_five_board() -> KitBuilder {
    let mut kit = KitBuilder::new("65");
    kit.row(0.0, 0.0, R1, ACCENT)
        .keys(["Esc"])
        .style(ALPHA)
        .keys(DIGITS.chars())
        .style(MOD)
        .wide(2.0, "Backspace")
        .keys(["Delete"]);
    kit.row(0.0, 1.0, R2, MOD)
        .wide(1.5, "Tab")
        .style(ALPHA)
        .keys("QWERTYUIOP[]".chars())
        .style(MOD)
        .wide(1.5, "\\")
        .keys(["Page Up"]);
    kit.row(0.0, 2.0, R3, MOD)
        .wide(1.75, "Caps Lock")
        .style(ALPHA)
        .keys("ASDFGHJKL;'".chars())
        .style(ACCENT)
        .wide(2.25, "Enter")
        .style(MOD)
        .keys(["Page Down"]);
    kit.row(0.0, 3.0, R4, MOD)
        .wide(2.25, "Shift")
        .style(ALPHA)
        .keys("ZXCVBNM,./".chars())
        .style(MOD)
        .wide(1.75, "Shift")
        .keys(["Up", "End"]);
    kit.row(0.0, 4.0, R4, MOD)
        .wide(1.25, "Ctrl")
        .wide(1.25, "Win")
        .wide(1.25, "Alt")
        .style(ALPHA)
        .wide(6.25, "Space")
        .style(MOD)
        .wide(1.25, "Alt")
        .wide(1.25, "Fn")
        .gap(0.5)
        .keys(ARROWS);
    kit
}

/// Five rows of 15u, the last one without its corners.
fn hhkb() -> KitFile {
    let mut kit = KitBuilder::new("HHKB");
    kit.row(0.0, 0.0, R1, ACCENT)
        .keys(["Esc"])
        .style(ALPHA)
        .keys(DIGITS.chars())
        .style(MOD)
        .keys(["\\", "`"]);
    kit.row(0.0, 1.0, R2, MOD)
        .wide(1.5, "Tab")
        .style(ALPHA)
        .keys("QWERTYUIOP[]".chars())
        .style(MOD)
        .wide(1.5, "Backspace");
    kit.row(0.0, 2.0, R3, MOD)
        .wide(1.75, "Ctrl")
        .style(ALPHA)
        .keys("ASDFGHJKL;'".chars())
        .style(ACCENT)
        .wide(2.25, "Enter");
    kit.row(0.0, 3.0, R4, MOD)
        .wide(2.25, "Shift")
        .style(ALPHA)
        .keys("ZXCVBNM,./".chars())
        .style(MOD)
        .wide(1.75, "Shift")
        .keys(["Fn"]);
    kit.row(1.5, 4.0, R4, MOD)
        .keys(["Alt"])
        .wide(1.5, "Win")
        .style(ALPHA)
        .wide(7.0, "Space")
        .style(MOD)
        .wide(1.5, "Win")
        .keys(["Alt"]);
    kit.build()
}

fn numpad() -> KitFile {
    let mut kit = numpad_board();
    kit.row(0.0, 5.25, R4, ALPHA).keys(["Num 0"]);
    kit.build()
}

/// The 17 keys of a standard numpad (2u 0), without the 1u 0 extra.
pub(crate) fn numpad_board() -> KitBuilder {
    let mut kit = KitBuilder::new("Numpad");
    kit.row(0.0, 0.0, R1, MOD)
        .keys(["Num Lock", "Num /", "Num *", "Num -"]);
    kit.row(0.0, 1.0, R2, ALPHA)
        .keys(["Num 7", "Num 8", "Num 9"])
        .style(MOD)
        // A cap two rows high has the sculpt of the lower one.
        .add("Num +", |key| (key.h, key.row) = (2.0, R3));
    kit.row(0.0, 2.0, R3, ALPHA)
        .keys(["Num 4", "Num 5", "Num 6"]);
    kit.row(0.0, 3.0, R4, ALPHA)
        .keys(["Num 1", "Num 2", "Num 3"])
        .style(ACCENT)
        .add("Num Enter", |key| key.h = 2.0);
    kit.row(0.0, 4.0, R4, ALPHA)
        .wide(2.0, "Num 0")
        .keys(["Num ."]);
    kit
}

fn forty() -> KitFile {
    let mut kit = KitBuilder::new("40");
    kit.row(0.0, 0.0, R2, MOD)
        .keys(["Tab"])
        .style(ALPHA)
        .keys("QWERTYUIOP".chars())
        .style(MOD)
        .keys(["Backspace"]);
    kit.row(0.0, 1.0, R3, ACCENT)
        .keys(["Esc"])
        .style(ALPHA)
        .keys("ASDFGHJKL;'".chars());
    kit.row(0.0, 2.0, R4, MOD)
        .keys(["Shift"])
        .style(ALPHA)
        .keys("ZXCVBNM,./".chars())
        .style(ACCENT)
        .keys(["Enter"]);
    kit.row(0.0, 3.0, R4, MOD)
        .keys(["Fn", "Ctrl", "Alt", "Win", "Lower"])
        .style(ALPHA)
        .wide(2.0, "Space")
        .style(MOD)
        .keys(["Raise", "Left", "Down", "Up", "Right"]);
    kit.build()
}

/// Four rows of 12.75u.
fn forty_staggered() -> KitFile {
    let mut kit = KitBuilder::new("40 Staggered");
    kit.row(0.0, 0.0, R2, ACCENT)
        .keys(["Esc"])
        .style(ALPHA)
        .keys("QWERTYUIOP".chars())
        .style(MOD)
        .wide(1.75, "Backspace");
    kit.row(0.0, 1.0, R3, MOD)
        .wide(1.25, "Tab")
        .style(ALPHA)
        .keys("ASDFGHJKL;".chars())
        .style(ACCENT)
        .wide(1.5, "Enter");
    kit.row(0.0, 2.0, R4, MOD)
        .wide(1.75, "Shift")
        .style(ALPHA)
        .keys("ZXCVBNM,./".chars())
        .style(MOD)
        .keys(["Shift"]);
    kit.row(0.0, 3.0, R4, MOD)
        .wide(1.25, "Ctrl")
        .keys(["Win"])
        .wide(1.25, "Alt")
        .style(ALPHA)
        .wide(6.25, "Space")
        .style(MOD)
        .keys(["Alt", "Fn", "Ctrl"]);
    kit.build()
}

/// One row of 15u.
fn tsangan() -> KitFile {
    let mut kit = KitBuilder::new("Tsangan");
    kit.row(0.0, 0.0, R4, MOD)
        .wide(1.5, "Ctrl")
        .keys(["Win"])
        .wide(1.5, "Alt")
        .style(ALPHA)
        .wide(7.0, "Space")
        .style(MOD)
        .wide(1.5, "Alt")
        .keys(["Win"])
        .wide(1.5, "Ctrl");
    kit.build()
}

/// The keys of every common Alice that no straight board has, or not in that size or row.
fn alice() -> KitFile {
    let mut kit = KitBuilder::new("Alice");
    // A column beside the digits and the first letters. Those of a tenkeyless board are a row
    // further back.
    kit.row(0.0, 0.0, R1, MOD).keys(["Delete"]);
    kit.row(1.0, 0.0, R2, MOD).keys(["Page Up"]);
    kit.row(2.0, 0.0, R3, MOD).keys(["Page Down"]);
    kit.row(3.25, 0.0, R4, ALPHA)
        // There is one on each half.
        .keys(["B"])
        .gap(0.25)
        .style(MOD)
        .wide(1.75, "Shift")
        .gap(0.25)
        .keys(["Fn", "Fn", "Alt"]);
    kit.row(0.0, 1.0, R4, MOD)
        .wide(1.5, "Ctrl")
        .wide(1.5, "Alt")
        .wide(1.5, "Alt")
        .wide(1.5, "Ctrl");
    kit.row(0.0, 2.0, R4, ALPHA)
        .wide(2.0, "Space")
        .wide(2.25, "Space")
        .wide(2.75, "Space");
    kit.build()
}

/// Two thumb keys that are higher than wide, and a second Shift.
fn split() -> KitFile {
    let mut kit = KitBuilder::new("Split");
    kit.row(0.0, 0.0, R4, ALPHA)
        // A spacebar's shape is for keys that are wider than high.
        .add("Space", |key| {
            (key.h, key.shape) = (1.5, Some(CapShape::Plain));
        })
        .style(ACCENT)
        .add("Enter", |key| key.h = 1.5)
        .style(MOD)
        .keys(["Shift"]);
    kit.build()
}

// ----------------------------------------------------------------------------------- projects

registry! {
    /// A project to start from.
    #[derive(Default)]
    pub enum ProjectTemplate ("template") {
        /// One kit for a 60% board.
        #[default]
        Minimal = "minimal",
        /// A tenkeyless base kit and a numpad.
        Tkl = "tkl",
    }
}

impl ProjectTemplate {
    /// The project's files, by their path in its folder, for a keyset of this name and profile, which
    /// can have another row at the bottom.
    pub fn files(
        self,
        name: &str,
        rows: impl Into<Rows>,
    ) -> Result<Vec<(String, String)>, FusioError> {
        let rows = rows.into();
        let kits: &[(&str, KitPreset, [f64; 2])] = match self {
            Self::Minimal => &[("base", KitPreset::Hhkb, [0.0, 0.0])],
            Self::Tkl => &[
                ("base", KitPreset::TklBase, [0.0, 0.0]),
                // In line with the base's own rows.
                ("numpad", KitPreset::Numpad, [18.75, 1.25]),
            ],
        };
        let entries = kits.iter().map(|(id, _, at)| KitEntry {
            kit: (*id).to_owned(),
            at: *at,
        });
        let keyset = keyset(name, rows, entries.collect());
        let mut files = vec![(KEYSET_FILE.to_owned(), schema::write(&keyset)?)];
        for (id, preset, _) in kits {
            files.push((
                format!("kits/{id}.json"),
                schema::write(&preset.kit_of(rows))?,
            ));
        }
        Ok(files)
    }
}

/// Light letters, blue-green modifiers and a warm accent, on a dark backdrop.
fn keyset(name: &str, rows: Rows, kits: Vec<KitEntry>) -> KeysetFile {
    let colours = [
        ("Oat", HexColour::new(0xE6, 0xDF, 0xD1)),
        ("Soot", HexColour::new(0x2C, 0x30, 0x34)),
        ("Lagoon", HexColour::new(0x3E, 0x68, 0x70)),
        ("Clay", HexColour::new(0xD8, 0x83, 0x5F)),
    ];
    let style = |cap: &str, legend: &str| Style {
        cap: cap.to_owned(),
        legend: legend.to_owned(),
        sub: None,
        sub2: None,
        process: BTreeMap::new(),
    };
    KeysetFile {
        schema: None,
        schema_version: SchemaVersion,
        name: name.to_owned(),
        profile: rows.profile,
        bottom_row: rows.own_bottom(),
        palette: colours
            .map(|(name, hex)| (name, hex.into()))
            .into_iter()
            .collect(),
        styles: [
            (ALPHA, style("Oat", "Soot")),
            (MOD, style("Lagoon", "Oat")),
            (ACCENT, style("Clay", "Soot")),
        ]
        .into_iter()
        .collect(),
        colourways: NameMap::default(),
        fonts: Fonts::default(),
        glyphs: NameMap::default(),
        icons: NameMap::default(),
        legends: NameMap::default(),
        kits,
        backdrop: ColourRef::Name("Soot".to_owned()),
        cameras: NameMap::default(),
        size: [4000, 3000],
        margin: 0.5,
        placements: NameMap::default(),
    }
}
