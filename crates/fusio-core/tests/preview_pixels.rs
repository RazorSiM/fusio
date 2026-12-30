//! 2D previews as pixels: whole pictures at any scale, and each cap in layers of its own.

use fusio_core::kit::keyset::Keyset;
use fusio_core::layout::model::Layout;
use fusio_core::layout::place::place;
use fusio_core::preview::render2d::{
    Bitmap, CapSprite, KitSprites, Subject, draw, draw_rgba, draw_sprites, size_mm,
};
use serde_json::{Value, json};

use keyset_project::{keyset, kit, project};

#[expect(dead_code, reason = "it has projects for other tests too")]
mod keyset_project;

const UNIT: f64 = 19.05;
/// The scale of the PNGs.
const USUAL: f64 = 192.0 / UNIT;

/// Two kits with each odd cap, two of a kind, and one that is turned.
fn odd_caps() -> Keyset {
    let caps = [
        json!({"legend": "Q", "row": "R2"}),
        json!({"legend": "Q", "row": "R2"}),
        json!({"legend": "Q", "row": "R2", "rotation_deg": 20}),
        json!({"legend": "Caps Lock", "row": "R3", "w": 1.75, "shape": "stepped", "window": true}),
        json!({"legend": "Enter", "row": "R3", "w": 1.5, "h": 2, "shape": "iso"}),
        json!({"legend": "Esc", "row": "R1", "shape": "releg"}),
        json!({"legend": "Esc", "row": "R1", "art": "fusio/pour"}),
        json!({"legend": "Space", "row": "R4", "w": 6.25}),
    ];
    let caps = caps.into_iter().enumerate().map(|(n, mut cap)| {
        cap["x"] = json!(n as f64 * 4.0);
        cap["y"] = json!((n % 3) as f64 * 0.5);
        cap["style"] = json!("alpha");
        cap
    });
    let caps: Value = caps.collect();
    let more = json!([{"x": 0, "y": 0, "legend": "Q", "row": "R2", "style": "alpha"}]);
    let kits = json!([{"kit": "base", "at": [0, 0]}, {"kit": "more", "at": [-3.5, 4]}]);
    let folder = project(&[
        (
            "keyset.json",
            keyset(json!({"backdrop": "#7FA8B8", "kits": kits})),
        ),
        ("kits/base.json", kit("Odd", &caps)),
        ("kits/more.json", kit("More", &more)),
    ]);
    Keyset::load(folder.path()).unwrap()
}

fn pixels_of_png(png: &[u8]) -> Vec<u8> {
    let mut reader = png::Decoder::new(std::io::Cursor::new(png))
        .read_info()
        .unwrap();
    let mut pixels = vec![0; reader.output_buffer_size().unwrap()];
    reader.next_frame(&mut pixels).unwrap();
    pixels
}

#[test]
fn a_bitmap_has_the_pixels_of_the_png() {
    let keyset = odd_caps();
    let layout = "example:60-ansi".parse().unwrap();
    let layout = Layout::load(&layout, keyset.rows()).unwrap();
    let placed = place(&keyset, &layout, None);
    let subjects = [Subject::Kit(&keyset.kits[0]), Subject::Keyboard(&placed)];
    let pictures = draw(&keyset, &subjects).unwrap();
    let bitmaps = draw_rgba(&keyset, &subjects, USUAL).unwrap();
    assert_eq!(bitmaps.len(), 2);
    for ((picture, bitmap), subject) in pictures.iter().zip(&bitmaps).zip(subjects) {
        assert_eq!(picture.name, bitmap.name);
        assert_eq!(size_mm(&keyset, subject).unwrap(), bitmap.size_mm);
        assert_eq!(picture.size_mm, bitmap.size_mm);
        assert_eq!(picture.size_px, bitmap.size_px);
        let (rgba, rest) = bitmap.rgba.as_chunks::<4>();
        assert!(rest.is_empty() && rgba.iter().all(|pixel| pixel[3] == 255));
        let rgb: Vec<u8> = rgba.iter().flat_map(|&[r, g, b, _]| [r, g, b]).collect();
        assert!(rgb == pixels_of_png(&picture.png), "{}", picture.name);
    }
}

#[test]
fn a_bitmap_says_where_it_is_and_has_the_scale_it_was_asked_for() {
    let keyset = odd_caps();
    let bitmap = |scale| {
        draw_rgba(&keyset, &[Subject::Sheet], scale)
            .unwrap()
            .remove(0)
    };
    let (small, large) = (bitmap(2.0), bitmap(4.0));
    // The second kit starts 3.5 units to the left of the origin, and there is half a unit round all.
    assert!(
        (small.origin_mm[0] + 4.0 * UNIT).abs() < 0.1,
        "{:?}",
        small.origin_mm
    );
    assert!(
        (small.origin_mm[1] + 0.5 * UNIT).abs() < 0.1,
        "{:?}",
        small.origin_mm
    );
    assert_eq!(
        (small.origin_mm, small.size_mm),
        (large.origin_mm, large.size_mm)
    );
    for (bitmap, scale) in [(&small, 2.0), (&large, 4.0)] {
        for (px, mm) in bitmap.size_px.iter().zip(bitmap.size_mm) {
            assert!((f64::from(*px) - mm * scale).abs() <= 0.5);
        }
        let [width, height] = bitmap.size_px.map(|side| side as usize);
        assert_eq!(bitmap.rgba.len(), width * height * 4);
    }
    for wrong in [0.0, -1.0, f64::NAN, f64::INFINITY] {
        assert!(draw_rgba(&keyset, &[Subject::Sheet], wrong).is_err());
        assert!(draw_sprites(&keyset, wrong).is_err());
    }
}

#[test]
fn equal_caps_share_their_layers() {
    let keyset = odd_caps();
    let drawn = draw_sprites(&keyset, 4.0).unwrap();
    let names: Vec<_> = drawn.keys.iter().map(|key| (&*key.kit, key.key)).collect();
    let mut expected: Vec<_> = (0..8).map(|key| ("base", key)).collect();
    expected.push(("more", 0));
    assert_eq!(names, expected);

    let layers: Vec<_> = drawn.keys.iter().map(|key| key.layers).collect();
    assert_eq!(layers[0], layers[1]);
    assert_eq!(layers[0], layers[8], "whatever kit they are in");
    assert_ne!(
        layers[0].cap, layers[2].cap,
        "a turned cap has other light on it"
    );
    let clear: Vec<_> = layers.iter().map(|layers| layers.clear.is_some()).collect();
    let (window, lid) = (3, 5);
    assert!(
        clear
            .iter()
            .enumerate()
            .all(|(n, &clear)| clear == [window, lid].contains(&n))
    );
    assert!(layers[7].legend.is_none(), "a spacebar is blank");
    for sprite in &drawn.sprites {
        let [width, height] = sprite.size_px;
        assert_eq!(sprite.rgba.len() as u32, width * height * 4);
    }
}

/// Put a sprite over the pixels of a picture.
fn put(sprite: &CapSprite, middle: [i64; 2], bitmap: &mut Bitmap) {
    let [width, height] = bitmap.size_px.map(i64::from);
    let (pixels, _) = bitmap.rgba.as_chunks_mut::<4>();
    let (own, _) = sprite.rgba.as_chunks::<4>();
    for (n, [r, g, b, cover]) in own.iter().enumerate() {
        let n = i64::from(n as u32);
        let across = i64::from(sprite.size_px[0]);
        let x = middle[0] + i64::from(sprite.corner_px[0]) + n % across;
        let y = middle[1] + i64::from(sprite.corner_px[1]) + n / across;
        if (0..width).contains(&x) && (0..height).contains(&y) {
            let under = &mut pixels[(y * width + x) as usize];
            let share = f64::from(*cover) / 255.0;
            for (under, over) in under.iter_mut().zip([r, g, b]) {
                let mixed = f64::from(*over) * share + f64::from(*under) * (1.0 - share);
                *under = mixed.round() as u8;
            }
        }
    }
}

/// The kit sheet, put together from sprites as a window does it.
fn together(keyset: &Keyset, drawn: &KitSprites, whole: &Bitmap) -> Bitmap {
    let mut bitmap = whole.clone();
    let [r, g, b] = keyset.backdrop.hex.to_bytes();
    bitmap.rgba = [r, g, b, 255].repeat(whole.rgba.len() / 4);
    let middles = keyset.keys().map(|(kit, key)| {
        let at = (key.rect.center() + kit.at.to_vec2()).to_vec2() * UNIT;
        let on_page = [at.x - whole.origin_mm[0], at.y - whole.origin_mm[1]];
        on_page.map(|mm| (mm * drawn.px_per_mm).round() as i64)
    });
    let caps: Vec<_> = middles.zip(&drawn.keys).collect();
    for (middle, key) in &caps {
        put(&drawn.sprites[key.layers.shadow], *middle, &mut bitmap);
    }
    for (middle, key) in &caps {
        let layers = [Some(key.layers.cap), key.layers.legend, key.layers.clear];
        for layer in layers.into_iter().flatten() {
            put(&drawn.sprites[layer], *middle, &mut bitmap);
        }
    }
    bitmap
}

#[test]
fn sprites_put_together_are_the_whole_picture() {
    let keyset = odd_caps();
    let whole = draw_rgba(&keyset, &[Subject::Sheet], USUAL)
        .unwrap()
        .remove(0);
    assert!(
        whole.size_px[0] < 8192,
        "it has the scale that it was asked for"
    );
    let drawn = draw_sprites(&keyset, USUAL).unwrap();
    let own = together(&keyset, &drawn, &whole);
    let differences = whole.rgba.iter().zip(&own.rgba);
    let differences: Vec<u8> = differences.map(|(a, b)| a.abs_diff(*b)).collect();
    let mean = differences.iter().map(|&d| f64::from(d)).sum::<f64>() / differences.len() as f64;
    // Sprites are put to whole pixels, and the picture's caps to an eighth of one.
    assert!(mean < 0.5, "they differ by {mean} of 255");
}
