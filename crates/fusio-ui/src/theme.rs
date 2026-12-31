//! The design's tokens: its colours in both themes, its faces and its sizes.

use iced::border::Radius;
use iced::theme::Palette;
use iced::{Border, Color, Font, Theme, color, font};

/// The colours of a theme, by what they are for.
#[derive(Debug, PartialEq)]
pub struct Tokens {
    name: &'static str,
    /// Behind caps. It has no hue, so that it does not change how colours look.
    pub canvas: Color,
    pub canvas_grid: Color,
    pub canvas_ink: Color,
    pub chrome: Color,
    pub surface: Color,
    pub elevated: Color,
    pub hover: Color,
    pub divider: Color,
    pub border: Color,
    pub ink: Color,
    pub muted: Color,
    pub subtle: Color,
    pub brand: Color,
    pub brand_strong: Color,
    pub brand_fill: Color,
    pub on_fill: Color,
    pub brand_soft: Color,
    pub brand_line: Color,
    pub ok: Color,
    pub ok_soft: Color,
    pub warn: Color,
    pub warn_soft: Color,
    /// Another legend than a keyboard has: neither right nor wrong.
    pub stand_in: Color,
    pub stand_in_soft: Color,
    pub error: Color,
    pub error_soft: Color,
}

pub static DARK: Tokens = Tokens {
    name: "Fusio dark",
    canvas: color!(0x13_13_15),
    canvas_grid: color!(0x26_26_2a),
    canvas_ink: color!(0x9a_9a_a2),
    chrome: color!(0x18_15_1b),
    surface: color!(0x1e_1a_22),
    elevated: color!(0x27_22_2c),
    hover: color!(0x31_2b_38),
    divider: color!(0x31_2b_38),
    border: color!(0x48_40_50),
    ink: color!(0xec_e8_ef),
    muted: color!(0xb0_a7_b9),
    subtle: color!(0x7e_75_88),
    brand: color!(0xd3_a8_dc),
    brand_strong: color!(0xc1_92_cb),
    brand_fill: color!(0x7b_53_83),
    on_fill: color!(0xfa_f6_fb),
    brand_soft: color!(0xd3_a8_dc, 0.14),
    brand_line: color!(0xd3_a8_dc, 0.35),
    ok: color!(0x4a_de_80),
    ok_soft: color!(0x4a_de_80, 0.14),
    warn: color!(0xf5_9e_0b),
    warn_soft: color!(0xf5_9e_0b, 0.15),
    stand_in: color!(0x7c_b8_ea),
    stand_in_soft: color!(0x7c_b8_ea, 0.16),
    error: color!(0xf8_71_71),
    error_soft: color!(0xf8_71_71, 0.15),
};

pub static LIGHT: Tokens = Tokens {
    name: "Fusio light",
    canvas: color!(0xe7_e7_ea),
    canvas_grid: color!(0xd0_d0_d5),
    canvas_ink: Color::from_rgb8(0x5c, 0x5c, 0x64),
    chrome: color!(0xf3_f1_f6),
    surface: color!(0xfc_fb_fd),
    elevated: color!(0xff_ff_ff),
    hover: color!(0xec_e8_f2),
    divider: color!(0xe3_df_e7),
    border: color!(0xcb_c5_d1),
    ink: color!(0x2a_24_30),
    muted: color!(0x5d_55_66),
    subtle: color!(0x8d_84_96),
    brand: color!(0x7a_3f_82),
    brand_strong: color!(0x6a_35_72),
    brand_fill: color!(0x7a_3f_82),
    on_fill: color!(0xff_ff_ff),
    brand_soft: color!(0x7a_3f_82, 0.12),
    brand_line: color!(0x7a_3f_82, 0.35),
    ok: color!(0x15_80_3d),
    ok_soft: color!(0x15_80_3d, 0.12),
    warn: color!(0xb4_53_09),
    warn_soft: color!(0xb4_53_09, 0.12),
    stand_in: color!(0x1f_6f_a8),
    stand_in_soft: color!(0x1f_6f_a8, 0.12),
    error: color!(0xb9_1c_1c),
    error_soft: color!(0xb9_1c_1c, 0.12),
};

impl Tokens {
    pub fn is_dark(&self) -> bool {
        self.ink.r > 0.5
    }

    /// What iced's own widgets go by.
    pub fn theme(&self) -> Theme {
        let palette = Palette {
            background: self.chrome,
            text: self.ink,
            primary: self.brand_fill,
            success: self.ok,
            warning: self.warn,
            danger: self.error,
        };
        Theme::custom(self.name, palette)
    }
}

/// The corners of controls.
pub const SMALL: f32 = 5.0;
/// The corners of cards and pictures.
pub const MEDIUM: f32 = 8.0;
/// The corners of windows over the others.
pub const LARGE: f32 = 12.0;
/// The corners of pills.
pub const FULL: f32 = 999.0;

/// The sizes of type.
pub const TINY: f32 = 10.0;
pub const MONO_SMALL: f32 = 10.5;
pub const XS: f32 = 11.0;
pub const SM: f32 = 12.0;
pub const BASE: f32 = 13.0;
pub const MD: f32 = 15.0;
pub const LG: f32 = 18.0;
pub const XL: f32 = 26.0;

pub const SANS: Font = Font::with_name("Instrument Sans");
pub const SANS_MEDIUM: Font = weighing(SANS, font::Weight::Medium);
pub const SANS_SEMIBOLD: Font = weighing(SANS, font::Weight::Semibold);
pub const MONO: Font = Font::with_name("JetBrains Mono");
pub const MONO_MEDIUM: Font = weighing(MONO, font::Weight::Medium);

const fn weighing(font: Font, weight: font::Weight) -> Font {
    Font { weight, ..font }
}

/// The faces' files, for the window to load.
pub const FONTS: [&[u8]; 5] = [
    include_bytes!("../assets/fonts/InstrumentSans/InstrumentSans-Regular.ttf"),
    include_bytes!("../assets/fonts/InstrumentSans/InstrumentSans-Medium.ttf"),
    include_bytes!("../assets/fonts/InstrumentSans/InstrumentSans-SemiBold.ttf"),
    include_bytes!("../assets/fonts/JetBrainsMono/JetBrainsMono-Regular.ttf"),
    include_bytes!("../assets/fonts/JetBrainsMono/JetBrainsMono-Medium.ttf"),
];

/// A hairline round something.
pub fn line(colour: Color, radius: impl Into<Radius>) -> Border {
    Border {
        color: colour,
        width: 1.0,
        radius: radius.into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nothing_behind_caps_has_a_hue() {
        for tokens in [&DARK, &LIGHT] {
            for grey in [tokens.canvas, tokens.canvas_grid] {
                let [r, g, b, _] = grey.into_rgba8();
                assert!(r.abs_diff(g) <= 1 && b.abs_diff(g) <= 5, "{grey:?}");
            }
        }
    }
}
