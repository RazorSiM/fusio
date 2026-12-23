//! The atlas's file.

use super::LegendAtlas;

impl LegendAtlas {
    /// `legends.png`: the image. It names no gamma or colour space, as its values are no colours.
    #[must_use]
    pub fn png(&self) -> Vec<u8> {
        let [width, height] = self.size;
        let mut file = Vec::new();
        let mut encoder = png::Encoder::new(&mut file, width, height);
        encoder.set_color(png::ColorType::Rgb);
        encoder.set_depth(png::BitDepth::Eight);
        // An eighth of the default's time, for a file a third larger.
        encoder.set_compression(png::Compression::Fast);
        let written = encoder.write_header().and_then(|mut writer| {
            writer.write_image_data(&self.pixels)?;
            writer.finish()
        });
        written.expect("the image has pixels, and memory takes all that is written to it");
        file
    }
}
