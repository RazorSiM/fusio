//! Colours by hue, saturation and value, as the colour field shows them.

use fusio_core::colour::HexColour;

/// A colour. Greys keep a hue, so that a colour that was dragged through grey comes out as it was.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Hsv {
    /// In degrees, up to 360.
    pub hue: f64,
    /// From grey, 0, to 1.
    pub saturation: f64,
    /// From black, 0, to 1.
    pub value: f64,
}

impl From<HexColour> for Hsv {
    fn from(hex: HexColour) -> Self {
        let [r, g, b] = hex.to_srgb();
        let (most, least) = (r.max(g).max(b), r.min(g).min(b));
        let range = most - least;
        // Which channel is the most is told by its own value, so these are the same numbers.
        let sixth = if range <= 0.0 {
            0.0
        } else if r >= most {
            ((g - b) / range).rem_euclid(6.0)
        } else if g >= most {
            (b - r) / range + 2.0
        } else {
            (r - g) / range + 4.0
        };
        Self {
            hue: sixth * 60.0,
            saturation: if most > 0.0 { range / most } else { 0.0 },
            value: most,
        }
    }
}

impl Hsv {
    pub fn hex(self) -> HexColour {
        let sixth = self.hue.rem_euclid(360.0) / 60.0;
        let full = self.value * self.saturation;
        let part = full * (1.0 - (sixth % 2.0 - 1.0).abs());
        let rgb = match sixth as u8 {
            0 => [full, part, 0.0],
            1 => [part, full, 0.0],
            2 => [0.0, full, part],
            3 => [0.0, part, full],
            4 => [part, 0.0, full],
            _ => [full, 0.0, part],
        };
        HexColour::from_srgb(rgb.map(|channel| channel + self.value - full))
    }

    /// The same colour if it still is this one, and else that one, with what a grey does not tell.
    pub fn of(self, hex: HexColour) -> Self {
        if self.hex() == hex {
            return self;
        }
        let new = Self::from(hex);
        Self {
            hue: if new.saturation > 0.0 {
                new.hue
            } else {
                self.hue
            },
            saturation: if new.value > 0.0 {
                new.saturation
            } else {
                self.saturation
            },
            ..new
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_colour_comes_back() {
        for r in (0..=255).step_by(15) {
            for g in (0..=255).step_by(17) {
                for b in (0..=255).step_by(5) {
                    let hex = HexColour::new(r, g, b);
                    assert_eq!(Hsv::from(hex).hex(), hex);
                }
            }
        }
        let orange = Hsv::from("#FF8000".parse::<HexColour>().unwrap());
        assert!((orange.hue - 30.1).abs() < 0.1, "{orange:?}");
    }

    #[test]
    fn a_grey_keeps_the_hue() {
        let blue = Hsv {
            hue: 220.0,
            saturation: 0.5,
            value: 0.5,
        };
        let grey = Hsv {
            saturation: 0.0,
            ..blue
        };
        assert_eq!(grey.of(grey.hex()), grey);
        assert!((grey.of("#777777".parse().unwrap()).hue - 220.0).abs() < 1e-9);
        assert!(blue.of("#FF0000".parse().unwrap()).hue.abs() < 1e-9);
    }
}
