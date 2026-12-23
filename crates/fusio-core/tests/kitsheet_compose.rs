//! Pictures are read exactly, and an overlay goes over one with a single rounding.

use std::fs::{self, File};
use std::io::BufReader;
use std::path::Path;

use fusio_core::preview::kitsheet::{Picture, compose};
use png::{BitDepth, ColorType, Filter, ScaledFloat};
use resvg::tiny_skia::Pixmap;

const DEPTHS: [BitDepth; 2] = [BitDepth::Eight, BitDepth::Sixteen];

/// Values without a pattern, with the lowest and the highest among them.
fn values(count: usize) -> Vec<u16> {
    let mut state = 0x2545_F491_4F6C_DD1D_u64;
    let noise = std::iter::repeat_with(move || {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        (state >> 32) as u16
    });
    let ends = [0, 1, 0x00FF, 0x0100, 0x7FFF, 0x8000, 0xFFFE, 0xFFFF];
    ends.into_iter().chain(noise).take(count).collect()
}

fn write(path: &Path, size: [u32; 2], bytes: &[u8], set: impl Fn(&mut png::Encoder<File>)) {
    let mut encoder = png::Encoder::new(File::create(path).unwrap(), size[0], size[1]);
    set(&mut encoder);
    let mut writer = encoder.write_header().unwrap();
    writer.write_image_data(bytes).unwrap();
    writer.finish().unwrap();
}

fn read(path: &Path) -> Vec<[u16; 3]> {
    let mut picture = Picture::open(path).unwrap();
    let [width, height] = picture.size_px().map(|side| side as usize);
    let mut pixels = vec![[0; 3]; width * height];
    for row in pixels.chunks_exact_mut(width) {
        picture.read_row(row).unwrap();
    }
    pixels
}

#[test]
fn every_value_of_every_kind_of_png_is_read_exactly() {
    const SIZE: [u32; 2] = [37, 23];
    let folder = tempfile::tempdir().unwrap();
    let file = folder.path().join("picture.png");
    for (colour, samples) in [
        (ColorType::Rgb, 3),
        (ColorType::Rgba, 4),
        (ColorType::Grayscale, 1),
        (ColorType::GrayscaleAlpha, 2),
    ] {
        let values = values((SIZE[0] * SIZE[1]) as usize * samples);
        for depth in DEPTHS {
            let bytes: Vec<u8> = match depth {
                BitDepth::Sixteen => values.iter().flat_map(|v| v.to_be_bytes()).collect(),
                _ => values.iter().map(|v| (v >> 8) as u8).collect(),
            };
            let expected: Vec<[u16; 3]> = values
                .chunks_exact(samples)
                .map(|pixel| {
                    let rgb = if samples < 3 {
                        [pixel[0]; 3]
                    } else {
                        [pixel[0], pixel[1], pixel[2]]
                    };
                    match depth {
                        BitDepth::Sixteen => rgb,
                        _ => rgb.map(|v| (v >> 8) * 0x0101),
                    }
                })
                .collect();
            for filter in [
                Filter::NoFilter,
                Filter::Sub,
                Filter::Up,
                Filter::Avg,
                Filter::Paeth,
                Filter::Adaptive,
            ] {
                write(&file, SIZE, &bytes, |encoder| {
                    encoder.set_color(colour);
                    encoder.set_depth(depth);
                    encoder.set_filter(filter);
                });
                assert!(
                    read(&file) == expected,
                    "{colour:?} at {depth:?} with {filter:?}"
                );
            }
        }
    }
}

#[test]
fn a_palette_is_looked_up() {
    let folder = tempfile::tempdir().unwrap();
    let file = folder.path().join("picture.png");
    write(&file, [4, 1], &[0b0001_1011], |encoder| {
        encoder.set_color(ColorType::Indexed);
        encoder.set_depth(BitDepth::Two);
        encoder.set_palette(vec![1, 2, 3, 40, 50, 60, 0, 0, 0, 255, 255, 255]);
    });
    let expected = [[1, 2, 3], [40, 50, 60], [0; 3], [255; 3]].map(|rgb| rgb.map(|v| v * 257));
    assert_eq!(read(&file), expected);
}

/// A render's values are encoded already, so nothing that its file says about them may make
/// Fusio encode or decode them again.
#[test]
fn the_values_are_the_same_whatever_colour_space_the_file_claims() {
    let folder = tempfile::tempdir().unwrap();
    let file = folder.path().join("picture.png");
    let values = values(64 * 3);
    let bytes: Vec<u8> = values.iter().flat_map(|v| v.to_be_bytes()).collect();
    let linear = |encoder: &mut png::Encoder<File>| {
        encoder.set_color(ColorType::Rgb);
        encoder.set_depth(BitDepth::Sixteen);
        encoder.set_source_gamma(ScaledFloat::new(1.0));
    };
    write(&file, [8, 8], &bytes, linear);
    assert_eq!(read(&file).as_flattened(), values);
}

#[test]
fn an_overlay_goes_over_with_one_rounding() {
    // Every alpha, with inks from none to all that it allows, over 16-bit values.
    const SIZE: [u32; 2] = [256, 64];
    let under = values((SIZE[0] * SIZE[1]) as usize * 3);
    let mut over = Pixmap::new(SIZE[0], SIZE[1]).unwrap();
    for (index, pixel) in over.data_mut().as_chunks_mut().0.iter_mut().enumerate() {
        let (alpha, share) = (index % 256, index / 256);
        let ink = |share: usize| (alpha * share / 63) as u8;
        *pixel = [ink(share), ink(63 - share), ink(63), alpha as u8];
    }

    let folder = tempfile::tempdir().unwrap();
    let (file, sheet) = (folder.path().join("a.png"), folder.path().join("b.png"));
    let bytes: Vec<u8> = under.iter().flat_map(|v| v.to_be_bytes()).collect();
    write(&file, SIZE, &bytes, |encoder| {
        encoder.set_color(ColorType::Rgb);
        encoder.set_depth(BitDepth::Sixteen);
    });
    compose(
        Picture::open(&file).unwrap(),
        &over,
        File::create(&sheet).unwrap(),
    )
    .unwrap();

    let decoder = png::Decoder::new(BufReader::new(File::open(&sheet).unwrap()));
    let mut reader = decoder.read_info().unwrap();
    let info = reader.info();
    assert_eq!(
        (info.color_type, info.bit_depth),
        (ColorType::Rgb, BitDepth::Eight)
    );
    assert!(info.srgb.is_some(), "the sheet says that it is sRGB");
    let mut mixed = vec![0; reader.output_buffer_size().unwrap()];
    reader.next_frame(&mut mixed).unwrap();

    // Of all 8-bit values, each is the nearest to under * (1 - alpha) + ink. Counted in
    // 65535ths of 255ths, that is a whole number.
    let inks = over.data().as_chunks::<4>().0.iter().flat_map(|p| {
        let alpha = p[3];
        p[..3].iter().map(move |ink| (i64::from(*ink), alpha))
    });
    for ((under, (ink, alpha)), mixed) in under.iter().zip(inks).zip(&mixed) {
        let exact = i64::from(*under) * i64::from(255 - alpha) + ink * 65535;
        let error = i64::from(*mixed) * 65535 - exact;
        assert!(
            2 * error.abs() <= 65535,
            "{ink} at {alpha} over {under} is {mixed}"
        );
    }
}

#[test]
fn what_is_no_picture_is_refused_by_name() {
    let folder = tempfile::tempdir().unwrap();
    let file = folder.path().join("render.png");
    let refused = |because: &str| {
        let error = Picture::open(&file).and_then(|mut picture| {
            let mut row = vec![[0; 3]; picture.size_px()[0] as usize];
            (0..picture.size_px()[1]).try_for_each(|_| picture.read_row(&mut row))
        });
        let error = error.unwrap_err().to_string();
        assert!(error.contains("render.png"), "{error}");
        assert!(error.contains(because), "{error}");
    };
    // Each system has its own words for it.
    let missing = fs::read(&file).unwrap_err().to_string();
    refused(&missing);
    fs::write(&file, "GIF89a").unwrap();
    refused("not a readable PNG");
    // Cut short, as by a render that is still being written.
    write(&file, [64, 64], &[7; 64 * 64 * 3], |encoder| {
        encoder.set_color(ColorType::Rgb);
        encoder.set_filter(Filter::NoFilter);
    });
    let bytes = fs::read(&file).unwrap();
    fs::write(&file, &bytes[..bytes.len() - 40]).unwrap();
    refused("not a readable PNG");
}

#[test]
fn an_overlay_of_another_size_is_refused() {
    let folder = tempfile::tempdir().unwrap();
    let file = folder.path().join("render.png");
    write(&file, [4, 4], &[7; 48], |encoder| {
        encoder.set_color(ColorType::Rgb);
    });
    let over = Pixmap::new(4, 3).unwrap();
    let error = compose(Picture::open(&file).unwrap(), &over, Vec::new()).unwrap_err();
    assert!(error.to_string().contains("4 x 3 px"), "{error}");
}
