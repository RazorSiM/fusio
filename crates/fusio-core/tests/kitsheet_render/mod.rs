//! Renders of flat colour for tests.

use std::fs;
use std::path::Path;

use fusio_core::preview::kitsheet::{KitSheets, Quality};

/// Write a render of one colour for a camera.
pub fn render(project: &Path, camera: &str, quality: Quality, colour: [u16; 3]) {
    let sheets = KitSheets::open(project).unwrap();
    let camera = sheets.cameras(&[camera.to_owned()]).unwrap()[0];
    let (size, depth) = match quality {
        Quality::Preview => (camera.size_px.map(|side| side / 2), png::BitDepth::Eight),
        Quality::Final => (camera.size_px, png::BitDepth::Sixteen),
    };
    let bytes = colour.map(u16::to_be_bytes);
    let pixel: Vec<u8> = match quality {
        Quality::Preview => bytes.iter().map(|[high, _]| *high).collect(),
        Quality::Final => bytes.as_flattened().to_vec(),
    };
    let path = sheets.render(camera, quality);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    let mut encoder = png::Encoder::new(fs::File::create(path).unwrap(), size[0], size[1]);
    encoder.set_color(png::ColorType::Rgb);
    encoder.set_depth(depth);
    encoder.set_compression(png::Compression::Fast);
    let pixels = pixel.repeat((size[0] * size[1]) as usize);
    let mut writer = encoder.write_header().unwrap();
    writer.write_image_data(&pixels).unwrap();
}
