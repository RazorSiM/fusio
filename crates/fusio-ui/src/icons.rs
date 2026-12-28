//! The window's few icons, drawn once from SVGs.

use std::sync::LazyLock;

use iced::Color;
use iced::widget::image::{Handle, Image};
use resvg::tiny_skia::{Pixmap, Transform};
use resvg::usvg;

/// How many pixels an icon has for one of the window, so that it is sharp on fine screens too.
const FINER: f32 = 3.0;

/// Fusio's own.
pub static FUSIO: LazyLock<Handle> =
    LazyLock::new(|| drawn(include_str!("../assets/icons/fusio.svg"), 22.0));

static CHEVRON: LazyLock<Handle> = LazyLock::new(|| {
    let svg = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16"><path d="M4 6l4 4 4-4" fill="none" stroke="#8d8496" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round"/></svg>"##;
    drawn(svg, 12.0)
});

pub fn fusio() -> Image<Handle> {
    Image::new(FUSIO.clone()).width(22).height(22)
}

/// What opens a list.
pub fn chevron() -> Image<Handle> {
    Image::new(CHEVRON.clone()).width(12).height(12)
}

fn drawn(svg: &str, side: f32) -> Handle {
    let side = side * FINER;
    let tree = usvg::Tree::from_str(svg, &usvg::Options::default(), &usvg::Resolvers::default());
    let tree = tree.expect("an icon of the program is an SVG");
    let mut pixels = Pixmap::new(side as u32, side as u32).expect("an icon has a size");
    let scale = side / tree.size().width();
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
