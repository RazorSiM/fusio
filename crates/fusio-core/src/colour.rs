//! sRGB, linear RGB and CIE Lab colour math, and the CIEDE2000 colour difference.
//!
//! Every colour a user writes is a [`HexColour`]. Renderers want it linear
//! ([`HexColour::to_linear`]); comparing it with a rendered or measured colour goes through
//! [`Lab`] and [`delta_e2000`].

use std::fmt;
use std::str::FromStr;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// An sRGB colour as `#RRGGBB`.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, JsonSchema,
)]
#[serde(try_from = "String", into = "String")]
#[schemars(extend("pattern" = "^#[0-9A-Fa-f]{6}$"))]
pub struct HexColour([u8; 3]);

/// The text is not a `#RRGGBB` colour.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("'{0}' is not an sRGB colour such as #1A2B3C")]
pub struct ParseHexColourError(String);

impl HexColour {
    #[must_use]
    pub const fn new(red: u8, green: u8, blue: u8) -> Self {
        Self([red, green, blue])
    }

    /// The red, green and blue bytes.
    #[must_use]
    pub const fn to_bytes(self) -> [u8; 3] {
        self.0
    }

    /// The nearest 8-bit colour to sRGB channels in 0 to 1 (clamped).
    #[must_use]
    pub fn from_srgb(srgb: [f64; 3]) -> Self {
        Self(srgb.map(|channel| (channel.clamp(0.0, 1.0) * 255.0).round() as u8))
    }

    /// The gamma-encoded sRGB channels, 0 to 1.
    #[must_use]
    pub fn to_srgb(self) -> [f64; 3] {
        self.0.map(|byte| f64::from(byte) / 255.0)
    }

    /// The linear-light channels with sRGB primaries, 0 to 1: what renderers and glTF factors use.
    #[must_use]
    pub fn to_linear(self) -> [f64; 3] {
        self.to_srgb().map(srgb_to_linear)
    }

    #[must_use]
    pub fn to_lab(self) -> Lab {
        Lab::from_linear(self.to_linear())
    }
}

impl FromStr for HexColour {
    type Err = ParseHexColourError;

    fn from_str(text: &str) -> Result<Self, Self::Err> {
        // Checked digit by digit: from_str_radix alone would accept a sign.
        text.strip_prefix('#')
            .filter(|digits| digits.len() == 6 && digits.bytes().all(|b| b.is_ascii_hexdigit()))
            .and_then(|digits| u32::from_str_radix(digits, 16).ok())
            .map(|value| {
                let [_, red, green, blue] = value.to_be_bytes();
                Self([red, green, blue])
            })
            .ok_or_else(|| ParseHexColourError(text.to_owned()))
    }
}

impl TryFrom<String> for HexColour {
    type Error = ParseHexColourError;

    fn try_from(text: String) -> Result<Self, Self::Error> {
        text.parse()
    }
}

impl From<HexColour> for String {
    fn from(colour: HexColour) -> Self {
        colour.to_string()
    }
}

impl fmt::Display for HexColour {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let [red, green, blue] = self.0;
        write!(f, "#{red:02X}{green:02X}{blue:02X}")
    }
}

/// One gamma-encoded sRGB channel as linear light.
#[must_use]
pub fn srgb_to_linear(encoded: f64) -> f64 {
    if encoded <= 0.04045 {
        encoded / 12.92
    } else {
        ((encoded + 0.055) / 1.055).powf(2.4)
    }
}

/// One linear-light channel, clamped to 0 to 1, as gamma-encoded sRGB.
#[must_use]
pub fn linear_to_srgb(linear: f64) -> f64 {
    let linear = linear.clamp(0.0, 1.0);
    if linear <= 0.003_130_8 {
        linear * 12.92
    } else {
        1.055 * linear.powf(1.0 / 2.4) - 0.055
    }
}

/// A CIE 1976 L\*a\*b\* colour under the D65 white that sRGB is defined for.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Lab {
    /// Lightness, 0 (black) to 100 (white).
    pub l: f64,
    /// Green (negative) to red (positive).
    pub a: f64,
    /// Blue (negative) to yellow (positive).
    pub b: f64,
}

impl Lab {
    /// From linear-light channels with sRGB primaries.
    #[must_use]
    pub fn from_linear(rgb: [f64; 3]) -> Self {
        let [x, y, z] = linear_to_xyz(rgb);
        let [x, y, z] = [x / D65_WHITE[0], y / D65_WHITE[1], z / D65_WHITE[2]].map(lab_curve);
        Self {
            l: 116.0 * y - 16.0,
            a: 500.0 * (x - y),
            b: 200.0 * (y - z),
        }
    }

    /// From gamma-encoded sRGB channels, 0 to 1, such as the mean of a patch of a rendered image.
    #[must_use]
    pub fn from_srgb(srgb: [f64; 3]) -> Self {
        Self::from_linear(srgb.map(srgb_to_linear))
    }
}

/// The D65 reference white in CIE XYZ (2 degree observer), at luminance 1.
const D65_WHITE: [f64; 3] = [0.95047, 1.0, 1.08883];

/// Linear-light sRGB to CIE XYZ, white at luminance 1.
fn linear_to_xyz([red, green, blue]: [f64; 3]) -> [f64; 3] {
    [
        0.412_456_4 * red + 0.357_576_1 * green + 0.180_437_5 * blue,
        0.212_672_9 * red + 0.715_152_2 * green + 0.072_175_0 * blue,
        0.019_333_9 * red + 0.119_192_0 * green + 0.950_304_1 * blue,
    ]
}

/// The Lab lightness curve: a cube root, with a straight segment near black.
fn lab_curve(ratio: f64) -> f64 {
    const LINEAR_BELOW: f64 = 216.0 / 24389.0;
    const SLOPE: f64 = 24389.0 / 27.0;
    if ratio > LINEAR_BELOW {
        ratio.cbrt()
    } else {
        (SLOPE * ratio + 16.0) / 116.0
    }
}

/// The CIEDE2000 colour difference, with all three parametric factors at 1. About 1 is the
/// smallest difference people notice side by side.
#[must_use]
pub fn delta_e2000(first: Lab, second: Lab) -> f64 {
    // Near-neutral colours get their a* stretched, which evens out the hue of greys.
    let mean_chroma = f64::midpoint(first.a.hypot(first.b), second.a.hypot(second.b));
    let stretch = 1.0 + 0.5 * (1.0 - chroma_saturation(mean_chroma));
    let (chroma1, hue1) = chroma_and_hue(first.a * stretch, first.b);
    let (chroma2, hue2) = chroma_and_hue(second.a * stretch, second.b);

    let (hue_step, mean_hue) = if chroma1 * chroma2 == 0.0 {
        (0.0, hue1 + hue2) // a neutral has no hue: the other colour's counts
    } else {
        (signed_hue_step(hue1, hue2), mean_hue(hue1, hue2))
    };
    let lightness_diff = second.l - first.l;
    let chroma_diff = chroma2 - chroma1;
    let hue_diff = 2.0 * (chroma1 * chroma2).sqrt() * (hue_step / 2.0).to_radians().sin();

    let mean_chroma = f64::midpoint(chroma1, chroma2);
    let from_mid_grey = (f64::midpoint(first.l, second.l) - 50.0).powi(2);
    let hue_wave = |times: f64, phase: f64| (times * mean_hue + phase).to_radians().cos();
    let hue_weight =
        1.0 - 0.17 * hue_wave(1.0, -30.0) + 0.24 * hue_wave(2.0, 0.0) + 0.32 * hue_wave(3.0, 6.0)
            - 0.20 * hue_wave(4.0, -63.0);
    let lightness = lightness_diff / (1.0 + 0.015 * from_mid_grey / (20.0 + from_mid_grey).sqrt());
    let chroma = chroma_diff / (1.0 + 0.045 * mean_chroma);
    let hue = hue_diff / (1.0 + 0.015 * mean_chroma * hue_weight);

    // In saturated blues chroma and hue differences are not independent: a rotation term.
    let blueness = (-((mean_hue - 275.0) / 25.0).powi(2)).exp();
    let rotation = -2.0 * chroma_saturation(mean_chroma) * (60.0 * blueness).to_radians().sin();
    (lightness.powi(2) + chroma.powi(2) + hue.powi(2) + rotation * chroma * hue).sqrt()
}

/// 0 for neutrals, rising to 1 for saturated colours, half way (in its square) at chroma 25.
fn chroma_saturation(chroma: f64) -> f64 {
    let power = chroma.powi(7);
    (power / (power + 25_f64.powi(7))).sqrt()
}

/// Polar form of a*, b*: the chroma, and the hue in degrees, 0 to 360.
fn chroma_and_hue(a: f64, b: f64) -> (f64, f64) {
    (a.hypot(b), b.atan2(a).to_degrees().rem_euclid(360.0))
}

/// The step from one hue to another the short way round, -180 to 180 degrees.
fn signed_hue_step(from: f64, to: f64) -> f64 {
    let step = to - from;
    if step > 180.0 {
        step - 360.0
    } else if step < -180.0 {
        step + 360.0
    } else {
        step
    }
}

/// The hue half way between two, on the short side of the circle.
fn mean_hue(hue1: f64, hue2: f64) -> f64 {
    let mean = f64::midpoint(hue1, hue2);
    if (hue1 - hue2).abs() <= 180.0 {
        mean
    } else if mean < 180.0 {
        mean + 180.0
    } else {
        mean - 180.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hex(text: &str) -> HexColour {
        text.parse().unwrap()
    }

    fn assert_close(got: [f64; 3], want: [f64; 3]) {
        for (g, w) in got.into_iter().zip(want) {
            assert!((g - w).abs() < 1e-9, "{got:?} is not {want:?}");
        }
    }

    #[test]
    fn hex_colours_parse_in_any_case_and_print_uppercase() {
        let colour: HexColour = serde_json::from_str(r##""#e4572E""##).unwrap();
        assert_eq!(colour, HexColour::new(0xE4, 0x57, 0x2E));
        assert_eq!(serde_json::to_string(&colour).unwrap(), r##""#E4572E""##);
        assert_eq!(HexColour::from_srgb(colour.to_srgb()), colour);
        assert_eq!(
            HexColour::from_srgb([-0.1, 0.5, 1.2]).to_string(),
            "#0080FF"
        );
    }

    #[test]
    fn anything_else_is_not_a_colour() {
        for text in [
            "", "#", "E4572E", "#FFF", "#E4572", "#E4572E0", "#+12345", "#GGGGGG", "#é1234",
            " #E4572E", "red",
        ] {
            let error = text.parse::<HexColour>().unwrap_err().to_string();
            assert!(error.contains(&format!("'{text}'")), "{error}");
        }
    }

    #[test]
    fn the_schema_accepts_exactly_what_parses() {
        let schema = schemars::schema_for!(HexColour);
        let validator = jsonschema::validator_for(schema.as_value()).unwrap();
        for text in [
            "#E4572E", "#e4572e", "E4572E", "#FFF", "#+12345", "#E4572E0",
        ] {
            assert_eq!(
                validator.is_valid(&text.into()),
                text.parse::<HexColour>().is_ok(),
                "{text}"
            );
        }
        assert!(!validator.is_valid(&serde_json::json!(7)));
    }

    #[test]
    fn srgb_and_linear_are_inverses() {
        for byte in 0..=255_u8 {
            let encoded = f64::from(byte) / 255.0;
            assert!((linear_to_srgb(srgb_to_linear(encoded)) - encoded).abs() < 1e-7);
        }
        assert_close(
            [linear_to_srgb(-1.0), linear_to_srgb(2.0), 0.0],
            [0.0, 1.0, 0.0],
        );
    }

    #[test]
    fn golden_linear_and_lab_values() {
        #[rustfmt::skip]
        let golden = [
            ("#808080", [0.215_860_500_114, 0.215_860_500_114, 0.215_860_500_114],
             [53.585_015_771_669, -0.000_009_997_846, 0.000_003_999_139]),
            ("#252A36", [0.018_500_220_128, 0.023_153_366_178, 0.036_889_450_401],
             [17.062_878_533_377, 1.193_468_705_132, -8.453_264_560_700]),
            ("#26D07C", [0.019_382_360_957, 0.630_757_136_346, 0.201_556_253_794],
             [74.174_208_981_769, -60.036_018_790_166, 30.274_332_871_943]),
            // Dark enough for the straight segments of both curves.
            ("#0A0A0A", [0.003_035_269_835, 0.003_035_269_835, 0.003_035_269_835],
             [2.741_748_274_831, -0.000_001_181_788, 0.000_000_472_715]),
        ];
        for (text, linear, lab) in golden {
            assert_close(hex(text).to_linear(), linear);
            let Lab { l, a, b } = hex(text).to_lab();
            assert_close([l, a, b], lab);
        }
        for (first, second, want) in [
            ("#252A36", "#26D07C", 63.591_323_394_221),
            ("#808080", "#818181", 0.377_849_155_818),
            ("#E4572E", "#E2582F", 0.367_047_735_317),
        ] {
            let got = delta_e2000(hex(first).to_lab(), hex(second).to_lab());
            assert!((got - want).abs() < 1e-9, "{first} {second}: {got}");
        }
    }

    /// The published CIEDE2000 test data of Sharma, Wu and Dalal (2005): L\*a\*b\* of two colours
    /// and their difference, chosen to catch every known implementation mistake.
    #[test]
    fn ciede2000_matches_the_published_pairs() {
        let pairs = include_str!("../tests/colour_ciede2000_pairs.tsv");
        let mut count = 0;
        for line in pairs.lines() {
            let numbers: Vec<f64> = line.split('\t').map(|n| n.parse().unwrap()).collect();
            let &[l1, a1, b1, l2, a2, b2, want] = numbers.as_slice() else {
                panic!("not a pair: {line}");
            };
            let first = Lab {
                l: l1,
                a: a1,
                b: b1,
            };
            let second = Lab {
                l: l2,
                a: a2,
                b: b2,
            };
            for got in [delta_e2000(first, second), delta_e2000(second, first)] {
                assert!((got - want).abs() < 1e-4, "{line}: got {got}");
            }
            count += 1;
        }
        assert_eq!(count, 34);
    }
}
