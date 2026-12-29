//! Colours that a new keyset can begin with.

use std::collections::BTreeMap;

use fusio_core::colour::HexColour;
use fusio_core::schema::{ColourRef, KeysetFile, Style};

/// A cap and what is on it, by the names of their colours.
#[derive(Debug, PartialEq, Eq)]
struct Pair {
    cap: &'static str,
    legend: &'static str,
}

/// The colours of a new keyset, and which caps have which.
#[derive(Debug, PartialEq, Eq)]
pub struct Palette {
    pub name: &'static str,
    colours: &'static [(&'static str, HexColour)],
    letters: Pair,
    /// The colour of a second script on the letters.
    sub: &'static str,
    modifiers: Pair,
    /// Esc and Enter.
    accents: Pair,
    /// Behind the caps.
    backdrop: &'static str,
}

const fn hex(rgb: u32) -> HexColour {
    let [_, red, green, blue] = rgb.to_be_bytes();
    HexColour::new(red, green, blue)
}

const fn pair(cap: &'static str, legend: &'static str) -> Pair {
    Pair { cap, legend }
}

/// All of them are Fusio's own. The first one is that of every project that `fusio init` makes.
pub static PALETTES: [Palette; 6] = [
    Palette {
        name: "Oat & Lagoon",
        colours: &[
            ("Oat", hex(0xE6_DF_D1)),
            ("Soot", hex(0x2C_30_34)),
            ("Lagoon", hex(0x3E_68_70)),
            ("Clay", hex(0xD8_83_5F)),
            ("Rust", hex(0x9A_4A_2A)),
        ],
        letters: pair("Oat", "Soot"),
        sub: "Rust",
        modifiers: pair("Lagoon", "Oat"),
        accents: pair("Clay", "Soot"),
        backdrop: "Soot",
    },
    Palette {
        name: "Mist & Slate",
        colours: &[
            ("Mist", hex(0xDD_E1_E3)),
            ("Ink", hex(0x23_30_3B)),
            ("Slate", hex(0x46_58_6A)),
            ("Saffron", hex(0xE3_A8_3B)),
            ("Steel", hex(0x3A_66_85)),
            ("Rain", hex(0x92_A1_AC)),
        ],
        letters: pair("Mist", "Ink"),
        sub: "Steel",
        modifiers: pair("Slate", "Mist"),
        accents: pair("Saffron", "Ink"),
        backdrop: "Rain",
    },
    Palette {
        name: "Chalk & Brick",
        colours: &[
            ("Chalk", hex(0xED_EB_E6)),
            ("Graphite", hex(0x33_35_3A)),
            ("Ash", hex(0xB4_B3_AE)),
            ("Brick", hex(0xA8_41_2F)),
        ],
        letters: pair("Chalk", "Graphite"),
        sub: "Brick",
        modifiers: pair("Ash", "Graphite"),
        accents: pair("Brick", "Chalk"),
        backdrop: "Graphite",
    },
    Palette {
        name: "Cream & Moss",
        colours: &[
            ("Cream", hex(0xEF_E8_D6)),
            ("Bark", hex(0x38_30_2A)),
            ("Moss", hex(0x4F_61_44)),
            ("Marigold", hex(0xE2_A5_45)),
            ("Pine", hex(0x4B_6B_3C)),
        ],
        letters: pair("Cream", "Bark"),
        sub: "Pine",
        modifiers: pair("Moss", "Cream"),
        accents: pair("Marigold", "Bark"),
        backdrop: "Bark",
    },
    Palette {
        name: "Peat & Bone",
        colours: &[
            ("Peat", hex(0x45_41_3D)),
            ("Bone", hex(0xE9_E1_D2)),
            ("Coal", hex(0x24_22_20)),
            ("Fern", hex(0x86_A9_7C)),
            ("Amber", hex(0xDF_AE_63)),
            ("Straw", hex(0xB3_A6_8B)),
        ],
        letters: pair("Peat", "Bone"),
        sub: "Amber",
        modifiers: pair("Coal", "Bone"),
        accents: pair("Fern", "Coal"),
        backdrop: "Straw",
    },
    Palette {
        name: "Dusk & Apricot",
        colours: &[
            ("Dusk", hex(0x4A_48_70)),
            ("Shell", hex(0xF3_E6_DC)),
            ("Night", hex(0x26_25_3D)),
            ("Apricot", hex(0xF2_B9_8A)),
            ("Haze", hex(0x94_8F_B0)),
        ],
        letters: pair("Dusk", "Shell"),
        sub: "Apricot",
        modifiers: pair("Night", "Apricot"),
        accents: pair("Apricot", "Night"),
        backdrop: "Haze",
    },
];

impl Palette {
    /// The cap and the legend of letters, of modifiers and of the accents.
    #[must_use]
    pub fn chips(&self) -> [[HexColour; 2]; 3] {
        let pairs = [&self.letters, &self.modifiers, &self.accents];
        pairs.map(|pair| [pair.cap, pair.legend].map(|name| self.colour(name)))
    }

    /// The colour of this name. All that are named here are there, which a test sees to.
    fn colour(&self, name: &str) -> HexColour {
        let found = self.colours.iter().find(|(own, _)| *own == name);
        found.map_or(hex(0), |(_, hex)| *hex)
    }

    /// Give a keyset these colours, in the styles of the ready-made kits.
    pub(crate) fn dress(&self, keyset: &mut KeysetFile, has_script: bool) {
        let style = |of: &Pair, sub: Option<&str>| Style {
            cap: of.cap.to_owned(),
            legend: of.legend.to_owned(),
            sub: sub.map(str::to_owned),
            sub2: None,
            process: BTreeMap::new(),
        };
        let sub = has_script.then_some(self.sub);
        // The colour of a script is no use without one.
        let is_used = |name: &str| has_script || name != self.sub || self.has_other_use(name);
        let colours = self.colours.iter().filter(|(name, _)| is_used(name));
        keyset.palette = colours.map(|(name, hex)| (*name, (*hex).into())).collect();
        keyset.styles = [
            ("alpha", style(&self.letters, sub)),
            ("mod", style(&self.modifiers, None)),
            ("accent", style(&self.accents, None)),
        ]
        .into_iter()
        .collect();
        keyset.backdrop = ColourRef::Name(self.backdrop.to_owned());
    }

    /// Whether anything but a script has this colour.
    fn has_other_use(&self, name: &str) -> bool {
        let pairs = [&self.letters, &self.modifiers, &self.accents];
        let mut names = pairs.into_iter().flat_map(|pair| [pair.cap, pair.legend]);
        names.any(|own| own == name) || self.backdrop == name
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use fusio_core::colour::delta_e2000;

    /// How well one colour can be read on another, from 1 to 21, as the guidelines for web pages
    /// (WCAG 2) measure it. Text needs 4.5 there, and large text 3.
    fn contrast(a: HexColour, b: HexColour) -> f64 {
        let light = |colour: HexColour| {
            let [red, green, blue] = colour.to_linear();
            0.2126 * red + 0.7152 * green + 0.0722 * blue + 0.05
        };
        let (a, b) = (light(a), light(b));
        a.max(b) / a.min(b)
    }

    #[test]
    fn every_legend_of_every_palette_can_be_read() {
        for palette in &PALETTES {
            for [cap, legend] in palette.chips() {
                let found = contrast(cap, legend);
                assert!(
                    found >= 4.5,
                    "{}: {legend} on {cap} has {found:.2}",
                    palette.name
                );
            }
            let sub = contrast(
                palette.colour(palette.letters.cap),
                palette.colour(palette.sub),
            );
            assert!(sub >= 4.5, "{}: {sub:.2}", palette.name);
        }
    }

    #[test]
    fn kinds_of_caps_differ_from_each_other_and_from_what_is_behind_them() {
        for palette in &PALETTES {
            let caps = palette.chips().map(|[cap, _]| cap.to_lab());
            let backdrop = palette.colour(palette.backdrop).to_lab();
            for (n, cap) in caps.iter().enumerate() {
                for other in caps[n + 1..].iter().chain([&backdrop]) {
                    let found = delta_e2000(*cap, *other);
                    assert!(
                        found > 10.0,
                        "{}: {cap:?} {other:?} {found:.1}",
                        palette.name
                    );
                }
            }
        }
    }

    #[test]
    fn a_palette_names_only_its_own_colours_and_uses_all() {
        for palette in &PALETTES {
            let pairs = [&palette.letters, &palette.modifiers, &palette.accents];
            let mut named: Vec<&str> = pairs.iter().flat_map(|p| [p.cap, p.legend]).collect();
            named.extend([palette.sub, palette.backdrop]);
            for name in &named {
                assert!(palette.colours.iter().any(|(own, _)| own == name), "{name}");
            }
            for (name, _) in palette.colours {
                assert!(named.contains(name), "{}: {name}", palette.name);
            }
        }
    }
}
