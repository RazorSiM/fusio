//! Ready-made modular kits for common keyboards, and projects to start from.

use std::collections::BTreeMap;

use super::iso::{IsoKitOptions, IsoLocale, IsoMods, ResolvedLocale, build_iso_kit};
use super::keyset::KEYSET_FILE;
use super::kit::KitBuilder;
use crate::FusioError;
use crate::colour::HexColour;
use crate::profile::SculptRow::{R1, R2, R3, R4};
use crate::profile::bottom_row::Rows;
use crate::profile::{CapShape, ProfileId};
use crate::registry::registry;
use crate::schema::{
    self, ColourRef, Fonts, KeysetFile, KitEntry, KitFile, LegendOptions, NameMap, SchemaVersion,
    Style,
};

/// The style of letters, digits and spacebars.
const ALPHA: &str = "alpha";
/// The style of modifiers and all other keys.
const MOD: &str = "mod";
/// The style of Esc and Enter.
const ACCENT: &str = "accent";

const DIGITS: &str = "1234567890-=";
const ARROWS: [&str; 3] = ["Left", "Down", "Right"];

registry! {
    /// A modular starter kit. Its keys have the styles `alpha`, `mod` and `accent`.
    pub enum KitPreset ("kit preset") {
        /// ANSI base covering 60/65/75/TKL, Tsangan, WKL, HHKB, F13, split BS and split right Shift: 126 keys.
        Base = "base",
        /// An HHKB-style 60% board with a 7u spacebar: 60 keys.
        Hhkb = "hhkb",
        /// A standard 17-key numpad with 1u Num 0, Num 00 and Num = for compact boards: 20 keys.
        Numpad = "numpad",
        /// Physical ISO conversion keys (ISO #, ISO \, 1.25u Shift, 1.25u/1u/1.5u `AltGr`, ISO Enter): 7 keys.
        Iso = "iso",
        /// Convex split spacebars (including 2x 3u and 6u), second B, and Alice bottom mods: 18 keys.
        Spacebars = "spacebars",
        /// Child kit for 40% staggered and ortholinear boards (row-correct 1u mods, arrows, core bars): 43 keys.
        Forty = "40s",
        /// Child kit for ergonomic and split boards (1.5u outer columns, vertical plain thumbs): 47 keys.
        Ergo = "ergo",
        /// Child kit with non-R1 F3-F10, Mac Command/Option, and extra accent keys: 24 keys.
        Extensions = "extensions",
    }
}

impl KitPreset {
    /// The kit for a profile, or for a keyset with another row at the bottom. Each preset tags
    /// fixed-row keys and bottom-row keys explicitly so packed multi-block kits keep exact sculpt
    /// rows under every profile.
    #[must_use]
    pub fn kit_of(self, rows: impl Into<Rows>) -> KitFile {
        let rows = rows.into();
        match self {
            Self::Base => base(rows),
            Self::Hhkb => hhkb(rows),
            Self::Numpad => numpad(rows),
            Self::Iso => iso_addon(rows),
            Self::Spacebars => spacebars(rows),
            Self::Forty => forty(rows),
            Self::Ergo => ergo(rows),
            Self::Extensions => extensions(rows),
        }
    }

    /// The kit for Cherry profile caps, whose rows are the names that layouts have for places.
    #[must_use]
    pub fn kit(self) -> KitFile {
        self.kit_of(Rows::from(ProfileId::Cherry))
    }
}

/// A full standalone 88-key TKL ISO kit for `kit iso --full`.
pub(crate) fn tkl_iso_kit(rows: Rows) -> KitFile {
    tenkeyless("ISO Base", true, rows)
}

/// Six rows, with the navigation keys on the right.
fn tenkeyless(name: &str, iso: bool, rows: Rows) -> KitFile {
    let mut kit = KitBuilder::new(name);
    fill_tenkeyless(&mut kit, iso, rows);
    kit.build()
}

fn fill_tenkeyless(kit: &mut KitBuilder, iso: bool, rows: Rows) {
    let bottom = rows.bottom;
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
    kit.row(0.0, 5.25, bottom, MOD)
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
}

/// ANSI base kit: TKL block plus compatibility keys for 60/65/75, Tsangan, WKL, HHKB, F13, split
/// backspace and split right shift (126 keys, bounds `18.25 x 10.75`).
fn base(rows: Rows) -> KitFile {
    let bottom = rows.bottom;
    let mut kit = KitBuilder::new("Base");
    fill_tenkeyless(&mut kit, false, rows);

    kit.row(0.0, 6.75, R1, MOD)
        .keys(["F13", "Backspace", "Delete", "\\", "End", "Page Down"]);
    kit.row(6.5, 6.75, R2, MOD)
        .wide(1.5, "Backspace")
        .keys(["Home", "Page Up", "Insert"]);

    kit.row(0.0, 7.75, R3, MOD)
        .add("Caps Lock", |key| {
            key.w = 1.75;
            key.shape = Some(CapShape::Stepped);
        })
        .wide(1.75, "Ctrl")
        .keys(["Page Down", "End", "Home", "Delete"]);
    kit.row(8.0, 7.75, R4, MOD)
        .wide(2.0, "Shift")
        .wide(1.75, "Shift")
        .keys(["Shift", "Fn", "End", "Page Down", "Delete"]);

    kit.row(0.0, 8.75, bottom, MOD)
        .wide(1.5, "Ctrl")
        .keys(["Win"])
        .wide(1.5, "Alt")
        .style(ALPHA)
        .wide(7.0, "Space")
        .style(MOD)
        .wide(1.5, "Alt")
        .keys(["Win"])
        .wide(1.5, "Ctrl");

    kit.row(0.0, 9.75, bottom, MOD)
        .wide(1.5, "Win")
        .wide(1.5, "Win")
        .keys(["Alt", "Alt", "Fn", "Ctrl", "Menu"])
        .wide(1.25, "Fn")
        .wide(1.5, "Fn");

    kit.build()
}

/// Five rows of 15u, the last one without its corners.
fn hhkb(rows: Rows) -> KitFile {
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
    kit.row(1.5, 4.0, rows.bottom, MOD)
        .keys(["Alt"])
        .wide(1.5, "Win")
        .style(ALPHA)
        .wide(7.0, "Space")
        .style(MOD)
        .wide(1.5, "Win")
        .keys(["Alt"]);
    kit.build()
}

fn numpad(rows: Rows) -> KitFile {
    let mut kit = numpad_board(rows);
    kit.row(0.0, 5.25, rows.bottom, ALPHA)
        .keys(["Num 0", "Num 00"]);
    kit.row(2.0, 5.25, R1, MOD).keys(["Num ="]);
    kit.build()
}

/// The 17 keys of a standard numpad (2u 0), without the compact-board extras.
fn numpad_board(rows: Rows) -> KitBuilder {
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
        .add("Num Enter", |key| {
            (key.h, key.row) = (2.0, rows.bottom);
        });
    kit.row(0.0, 4.0, rows.bottom, ALPHA)
        .wide(2.0, "Num 0")
        .keys(["Num ."]);
    kit
}

/// Physical ISO conversion kit delegated to the single ISO source of truth.
fn iso_addon(rows: Rows) -> KitFile {
    build_iso_kit(IsoKitOptions {
        name: Some("ISO".to_owned()),
        locales: vec![ResolvedLocale::builtin(IsoLocale::Iso)],
        rows,
        full: false,
        iso_mods: IsoMods::Basic,
        existing: None,
        dedupe: false,
        legends: LegendOptions::default(),
    })
    .expect("built-in ISO preset is valid")
    .kit
}

/// Convex split spacebars (including 2x 3u and 6u), a second B, and Alice bottom modifiers.
fn spacebars(rows: Rows) -> KitFile {
    let bottom = rows.bottom;
    let mut kit = KitBuilder::new("Spacebars & Alice");
    kit.row(0.0, 0.0, R4, ALPHA).keys(["B"]);
    kit.row(1.25, 0.0, bottom, MOD)
        .keys(["Fn"])
        .wide(1.25, "Fn")
        .wide(1.5, "Ctrl")
        .wide(1.5, "Alt");
    kit.row(6.75, 0.0, bottom, ALPHA)
        .keys(["Space", "Space"])
        .wide(1.25, "Space")
        .wide(1.75, "Space");
    kit.row(0.0, 1.0, bottom, ALPHA)
        .wide(2.0, "Space")
        .wide(2.0, "Space")
        .wide(2.25, "Space")
        .wide(2.25, "Space")
        .wide(2.75, "Space")
        .wide(2.75, "Space");
    kit.row(0.0, 2.0, bottom, ALPHA)
        .wide(3.0, "Space")
        .wide(3.0, "Space")
        .wide(6.0, "Space");
    kit.build()
}

/// Child kit for 40% staggered and ortholinear boards.
fn forty(rows: Rows) -> KitFile {
    let bottom = rows.bottom;
    let mut kit = KitBuilder::new("40s & Ortho");
    kit.row(0.0, 0.0, R2, ACCENT)
        .keys(["Esc"])
        .style(MOD)
        .keys(["Tab", "Backspace", "Delete"])
        .wide(1.25, "Tab")
        .wide(1.25, "Backspace")
        .wide(1.75, "Backspace");
    kit.row(0.0, 1.0, R3, ACCENT)
        .keys(["Esc"])
        .style(MOD)
        .keys(["Caps Lock", "Ctrl", "Tab"])
        .style(ACCENT)
        .keys(["Enter"])
        .style(MOD)
        .wide(1.25, "Tab")
        .wide(1.25, "Ctrl")
        .style(ACCENT)
        .wide(1.5, "Enter")
        .wide(1.75, "Enter");
    kit.row(0.0, 2.0, R4, MOD)
        .keys(["Shift"])
        .style(ACCENT)
        .keys(["Enter"])
        .style(MOD)
        .keys(["Backspace", "Fn"])
        .wide(1.25, "Shift")
        .wide(1.5, "Shift")
        .wide(1.75, "Shift");
    // Up is tagged as bottom row so inline-arrow ortho and 40s boards match SA R3 / Cherry R5.
    kit.row(0.0, 3.0, bottom, MOD)
        .keys([
            "Lower", "Raise", "Up", "Left", "Down", "Right", "Fn", "Ctrl", "Alt", "Win",
        ])
        .wide(1.25, "Lower")
        .wide(1.5, "Raise");
    kit.row(0.0, 4.0, bottom, ALPHA)
        .keys(["Space", "Space"])
        .wide(1.75, "Space")
        .wide(2.0, "Space")
        .wide(2.0, "Space")
        .wide(2.25, "Space")
        .wide(2.75, "Space")
        .wide(3.0, "Space");
    kit.build()
}

/// Child kit for ergonomic and split boards, with 1.5u outer columns and vertical plain thumbs.
fn ergo(rows: Rows) -> KitFile {
    let bottom = rows.bottom;
    let mut kit = KitBuilder::new("Ergo & Split");
    kit.row(0.0, 0.0, R1, ACCENT)
        .wide(1.5, "Esc")
        .style(MOD)
        .wide(1.5, "Backspace")
        .wide(1.5, "Delete")
        .wide(1.5, "Fn");
    kit.row(0.0, 1.0, R2, MOD)
        .keys(["Tab"])
        .style(ACCENT)
        .keys(["Esc"])
        .style(MOD)
        .keys(["Backspace", "Delete"])
        .wide(1.5, "Tab")
        .wide(1.5, "Delete")
        .wide(1.5, "Ctrl");
    kit.row(0.0, 2.0, R3, ACCENT)
        .keys(["Esc"])
        .style(MOD)
        .keys(["Tab", "Ctrl"])
        .style(ACCENT)
        .keys(["Enter"])
        .style(MOD)
        .wide(1.5, "Caps Lock")
        .wide(1.5, "Ctrl")
        .style(ACCENT)
        .wide(1.5, "Enter")
        .style(MOD)
        .wide(1.5, "Fn");
    kit.row(0.0, 3.0, R4, MOD)
        .keys(["Shift", "Shift"])
        .style(ACCENT)
        .keys(["Enter"])
        .style(MOD)
        .keys(["Backspace"])
        .wide(1.5, "Shift")
        .wide(1.5, "Shift")
        .wide(1.5, "Alt");
    kit.row(0.0, 4.0, bottom, MOD)
        .keys([
            "Lower",
            "Raise",
            "Ctrl",
            "Alt",
            "Win",
            "Fn",
            "Backspace",
            "Delete",
        ])
        .style(ACCENT)
        .keys(["Enter"])
        .style(ALPHA)
        .keys(["Space"]);
    kit.row(0.0, 5.0, bottom, ALPHA)
        .wide(1.25, "Space")
        .wide(1.5, "Space")
        .wide(1.75, "Space")
        .wide(2.0, "Space")
        .wide(2.0, "Space");
    // A convex spacebar profile is only valid when wider than high, so vertical thumbs are plain.
    kit.row(0.0, 6.0, bottom, ALPHA)
        .add("Space", |key| {
            (key.h, key.shape) = (1.5, Some(CapShape::Plain));
        })
        .style(ACCENT)
        .add("Enter", |key| key.h = 1.5)
        .gap(0.5)
        .style(ALPHA)
        .add("Space", |key| {
            (key.h, key.shape) = (2.0, Some(CapShape::Plain));
        })
        .add("Space", |key| {
            (key.h, key.shape) = (2.0, Some(CapShape::Plain));
        })
        .style(MOD)
        .add("Backspace", |key| key.h = 2.0)
        .style(ACCENT)
        .add("Enter", |key| key.h = 2.0);
    kit.build()
}

/// Child kit with non-R1 XT column function keys, Mac modifiers, and extra accents.
fn extensions(rows: Rows) -> KitFile {
    let bottom = rows.bottom;
    let mut kit = KitBuilder::new("Extensions");
    kit.row(0.0, 0.0, R2, MOD).keys(["F3", "F4"]);
    kit.row(2.0, 0.0, R3, MOD).keys(["F5", "F6"]);
    kit.row(4.0, 0.0, R4, MOD).keys(["F7", "F8"]);
    kit.row(6.0, 0.0, bottom, MOD).keys(["F9", "F10"]);

    kit.row(0.0, 1.0, bottom, MOD)
        .wide(1.25, "Command")
        .wide(1.25, "Option")
        .wide(1.25, "Option")
        .wide(1.25, "Command")
        .wide(1.5, "Command")
        .wide(1.5, "Command")
        .keys(["Option", "Command"]);

    kit.row(0.0, 2.0, R1, MOD)
        .keys(["Esc"])
        .style(ACCENT)
        .keys(["F13"]);
    kit.row(2.0, 2.0, R3, MOD).wide(2.25, "Enter");
    kit.row(4.25, 2.0, R4, ACCENT).keys(["Up"]);
    kit.row(5.25, 2.0, bottom, ACCENT)
        .keys(ARROWS)
        .wide(6.25, "Space");
    kit.build()
}

// ----------------------------------------------------------------------------------- projects

registry! {
    /// A project to start from.
    #[derive(Default)]
    pub enum ProjectTemplate ("template") {
        /// One kit for a 60% HHKB board.
        #[default]
        Minimal = "minimal",
        /// An ANSI base kit and a numpad.
        Tkl = "tkl",
        /// All modular kits (base, numpad, iso, spacebars, 40s, ergo and extensions).
        Complete = "complete",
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
        let built: Vec<(&str, KitFile, [f64; 2])> = match self {
            Self::Minimal => vec![("base", KitPreset::Hhkb.kit_of(rows), [0.0, 0.0])],
            Self::Tkl => vec![
                ("base", KitPreset::Base.kit_of(rows), [0.0, 0.0]),
                ("numpad", KitPreset::Numpad.kit_of(rows), [18.75, 1.25]),
            ],
            Self::Complete => complete_kits(rows),
        };
        let entries = built.iter().map(|(id, _, at)| KitEntry {
            kit: (*id).to_owned(),
            at: *at,
        });
        let keyset = keyset(name, rows, entries.collect());
        let mut files = vec![(KEYSET_FILE.to_owned(), schema::write(&keyset)?)];
        for (id, kit, _) in built {
            files.push((format!("kits/{id}.json"), schema::write(&kit)?));
        }
        Ok(files)
    }
}

fn complete_kits(rows: Rows) -> Vec<(&'static str, KitFile, [f64; 2])> {
    const GAP: f64 = 1.0;
    const MAX_WIDTH: f64 = 23.0;

    let base = KitPreset::Base.kit_of(rows);
    let numpad = KitPreset::Numpad.kit_of(rows);
    let first_bottom = kit_bounds(&base)[1].max(1.25 + kit_bounds(&numpad)[1]);
    let mut out = vec![
        ("base", base, [0.0, 0.0]),
        ("numpad", numpad, [18.75, 1.25]),
    ];

    let mut x = 0.0_f64;
    let mut y = round_quarter(first_bottom + GAP);
    let mut row_h = 0.0_f64;

    for preset in [
        KitPreset::Iso,
        KitPreset::Spacebars,
        KitPreset::Forty,
        KitPreset::Ergo,
        KitPreset::Extensions,
    ] {
        let kit = preset.kit_of(rows);
        let [w, h] = kit_bounds(&kit);
        if x > 0.0 && x + w > MAX_WIDTH {
            x = 0.0;
            y = round_quarter(y + row_h + GAP);
            row_h = 0.0;
        }
        out.push((preset.as_str(), kit, [x, y]));
        x = round_quarter(x + w + GAP);
        row_h = row_h.max(h);
    }
    out
}

fn kit_bounds(kit: &KitFile) -> [f64; 2] {
    kit.keys.iter().fold([0.0_f64; 2], |[w, h], key| {
        [w.max(key.x + key.w), h.max(key.y + key.h)]
    })
}

fn round_quarter(units: f64) -> f64 {
    ((units * 4.0 - 1e-9).ceil() / 4.0) + 0.0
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
