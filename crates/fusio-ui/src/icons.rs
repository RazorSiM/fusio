//! The window's few icons, drawn once from SVGs.

use std::sync::LazyLock;

use iced::Color;
use iced::widget::image::{Handle, Image};
use resvg::tiny_skia::{Pixmap, Transform};
use resvg::usvg;

use crate::theme::Tokens;

/// How many pixels an icon has for one of the window, so that it is sharp on fine screens too.
const FINER: f32 = 3.0;

/// Fusio's own.
pub static FUSIO: LazyLock<Handle> =
    LazyLock::new(|| drawn(include_str!("../assets/icons/fusio.svg"), 22.0));

/// Its name, for a dark and for a light ground.
static LOGOS: LazyLock<[Handle; 2]> = LazyLock::new(|| {
    [
        drawn(include_str!("../assets/icons/logo-dark.svg"), 120.0),
        drawn(include_str!("../assets/icons/logo.svg"), 120.0),
    ]
});

pub fn logo(tokens: &Tokens) -> Image<Handle> {
    let logo = LOGOS[usize::from(!tokens.is_dark())].clone();
    Image::new(logo).width(120).height(24)
}

pub fn fusio() -> Image<Handle> {
    Image::new(FUSIO.clone()).width(22).height(22)
}

/// An SVG so many pixels of the window wide.
fn drawn(svg: &str, width: f32) -> Handle {
    let width = width * FINER;
    let tree = usvg::Tree::from_str(svg, &usvg::Options::default(), &usvg::Resolvers::default());
    let tree = tree.expect("an icon of the program is an SVG");
    let scale = width / tree.size().width();
    let height = tree.size().height() * scale;
    let pixels = Pixmap::new(width.ceil() as u32, height.ceil() as u32);
    let mut pixels = pixels.expect("an icon has a size");
    resvg::render(
        &tree,
        Transform::from_scale(scale, scale),
        &mut pixels.as_mut(),
    );
    let rgba: Vec<u8> = pixels
        .pixels()
        .iter()
        .flat_map(|pixel| {
            let pixel = pixel.demultiply();
            [pixel.red(), pixel.green(), pixel.blue(), pixel.alpha()]
        })
        .collect();
    Handle::from_rgba(pixels.width(), pixels.height(), rgba)
}

/// A colour of the keyset as one of the window.
pub fn colour(hex: fusio_core::colour::HexColour) -> Color {
    let [r, g, b] = hex.to_bytes();
    Color::from_rgb8(r, g, b)
}
