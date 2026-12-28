//! The legend atlas as a whole: legends keep their distance, share drawings, and find their way to
//! the files.

use std::collections::BTreeSet;

use fusio_core::profile::ProfileId;
use fusio_core::profile::spec::CapSpec;
use fusio_core::schema::LegendUv;
use fusio_core::surface::InkChannel;
use fusio_core::surface::atlas::{CapLegend, GUARD, GUTTER, LegendAtlas, MAX_SIDE, PX_PER_MM};
use fusio_core::surface::legends::context::LegendContext;
use fusio_core::surface::legends::model::{Art, Form, Item, LegendSet, Text};
use fusio_core::surface::legends::standard::standard;
use kurbo::{Rect, Shape as _, Size};
use serde_json::{Value, json};

/// Pixels of an atlas: left, top, right, bottom.
type Box4 = [i64; 4];

fn cap<'a>(name: &'a str, form: &'a Form, top: Size) -> CapLegend<'a> {
    CapLegend { name, form, top }
}

fn build(caps: &[CapLegend]) -> LegendAtlas {
    LegendAtlas::build(caps, &LegendContext::default()).unwrap()
}

fn top(cap: &str) -> Size {
    let cap: CapSpec = format!("cherry {cap}").parse().unwrap();
    cap.top_rect().size()
}

fn set(options: &Value) -> LegendSet {
    let options = serde_json::from_value(options.clone()).unwrap();
    standard(
        &options,
        ProfileId::Cherry,
        &LegendContext::default(),
        "kit.json",
    )
    .unwrap()
}

/// A block of ink on a top of a size, `at` from its back left corner.
fn block(size: Size, at: Rect, ink: InkChannel) -> Form {
    let shapes = vec![at.to_path(0.1).into()];
    Item::new(Art { size, shapes }).ink(ink).into()
}

/// A rectangle of the atlas's UVs in pixels.
fn pixels(atlas: &LegendAtlas, [u0, v0, u1, v1]: [f64; 4]) -> Box4 {
    let [width, height] = atlas.size_px().map(f64::from);
    let edges = [
        u0 * width,
        (1.0 - v1) * height,
        u1 * width,
        (1.0 - v0) * height,
    ];
    for edge in edges {
        assert!(
            (edge - edge.round()).abs() < 1e-6,
            "{edge} is inside a pixel"
        );
    }
    edges.map(|edge| edge.round() as i64)
}

/// The different rectangles that the caps' legends are in.
fn rects(atlas: &LegendAtlas) -> BTreeSet<Box4> {
    let uvs = atlas.uvs().flatten();
    uvs.map(|uv| pixels(atlas, uv.atlas)).collect()
}

fn at(atlas: &LegendAtlas, x: i64, y: i64) -> [u8; 3] {
    let [width, height] = atlas.size_px().map(i64::from);
    // As a texture that repeats.
    let pixel = (y.rem_euclid(height) * width + x.rem_euclid(width)) as usize * 3;
    atlas.pixels()[pixel..pixel + 3].try_into().unwrap()
}

/// Every rectangle is on the image and has its gutter, and all ink is in one, inside its guard.
fn check_places(atlas: &LegendAtlas) {
    let [width, height] = atlas.size_px().map(i64::from);
    let (guard, gutter) = (i64::from(GUARD), i64::from(GUTTER));
    assert!(width.count_ones() == 1 && height % 4 == 0);
    assert!(width <= i64::from(MAX_SIDE) && height <= width);
    let rects = Vec::from_iter(rects(atlas));
    for (i, a) in rects.iter().enumerate() {
        assert!(
            a[0] >= 0 && a[1] >= 0 && a[2] <= width && a[3] <= height,
            "{a:?}"
        );
        for b in &rects[..i] {
            let across = (b[0] - a[2]).max(a[0] - b[2]);
            let down = (b[1] - a[3]).max(a[1] - b[3]);
            assert!(across.max(down) >= gutter, "{a:?} is next to {b:?}");
        }
    }
    let mut inside = vec![false; (width * height) as usize];
    for [left, top, right, bottom] in rects {
        for y in top + guard..bottom - guard {
            let row = (y * width) as usize;
            inside[row + (left + guard) as usize..row + (right - guard) as usize].fill(true);
        }
        // The ink fills its box, but for what is too thin at its edges to count.
        let inked = |x, y| at(atlas, x, y) != [0; 3];
        let [left, top, right, bottom] = [left + guard, top + guard, right - guard, bottom - guard];
        for y in [top, bottom - 2] {
            assert!((left..right).any(|x| inked(x, y) || inked(x, y + 1)));
        }
        for x in [left, right - 2] {
            assert!((top..bottom).any(|y| inked(x, y) || inked(x + 1, y)));
        }
    }
    let (all, _) = atlas.pixels().as_chunks::<3>();
    let mut pixels = all.iter().zip(inside);
    assert!(pixels.all(|(pixel, inside)| inside || *pixel == [0; 3]));
}

/// Numbers from 0 up to 1 that look random and are always the same (a multiplicative generator).
fn numbers() -> impl FnMut() -> f64 {
    let mut state = 20_261_223_u64;
    move || {
        state = state * 48_271 % 0x7FFF_FFFF;
        state as f64 / f64::from(0x7FFF_FFFF)
    }
}

#[test]
fn legends_of_any_size_keep_their_distance() {
    let mut number = numbers();
    for most in [1, 2, 30, 300] {
        let forms: Vec<(Form, Size)> = (0..most)
            .map(|i| {
                // Mostly like letters, some long like words and some as large as a wide cap.
                let long = if i % 7 == 0 { 30.0 } else { 6.0 };
                let size = Size::new(0.05 + long * number(), 0.05 + 6.0 * number());
                let ink = InkChannel::ALL[i % 3];
                let top = Size::new(40.0, 14.0);
                let at = Rect::from_origin_size((3.0 * number(), 3.0 * number()), size);
                (block(top, at, ink), top)
            })
            .collect();
        let caps: Vec<_> = forms
            .iter()
            .map(|(form, top)| cap("", form, *top))
            .collect();
        let atlas = build(&caps);
        assert_eq!(rects(&atlas).len(), most);
        check_places(&atlas);
    }
}

#[test]
fn every_standard_set_keeps_its_distance() {
    for (options, on) in [
        (json!({}), "R1 1u"),
        (json!({}), "R3 1.5x2u iso"),
        (json!({ "mods": "icon" }), "R4 2.25u"),
        (json!({ "mods": "both" }), "R4 2.25u"),
        (json!({ "script": "hiragana", "small_kana": true }), "R1 1u"),
        (
            json!({ "script": "katakana", "script_only": true }),
            "R1 1u",
        ),
        (json!({ "script": "hangul" }), "R1 1u"),
        (json!({ "script": "cyrillic" }), "R1 1u"),
        (json!({ "script": "greek-full" }), "R1 1u"),
    ] {
        let set = set(&options);
        let caps = set.iter().map(|(id, legend)| {
            let on: CapSpec = format!("cherry {on}").parse().unwrap();
            cap(id, legend.for_cap(&on), on.top_rect().size())
        });
        let atlas = build(&caps.collect::<Vec<_>>());
        assert!(rects(&atlas).len() > 150);
        check_places(&atlas);
    }
}

/// What a renderer reads near a legend's rectangle has none of its neighbours in it: bilinear, from
/// the image and from its mipmaps down to a quarter, as far out as inks' edges are softened.
#[test]
fn a_neighbour_never_shows() {
    let reach = 0.05 * PX_PER_MM;
    let size = Size::new(2.0, 2.0);
    let forms: Vec<Form> = (0..40)
        .map(|i| {
            let edge = 1.0 + 0.0125 * f64::from(i);
            block(size, Rect::new(0.0, 0.0, edge, edge), InkChannel::Legend)
        })
        .collect();
    let atlas = build(
        &forms
            .iter()
            .map(|form| cap("", form, size))
            .collect::<Vec<_>>(),
    );
    let [width, height] = atlas.size_px().map(i64::from);
    for own @ [left, top, right, bottom] in rects(&atlas) {
        // A pixel of a mipmap without this legend's own ink.
        let others = |x: i64, y: i64, pixel: i64| {
            let area = (0..pixel).flat_map(|dy| (0..pixel).map(move |dx| (dx, dy)));
            let area = area.map(|(dx, dy)| {
                let (x, y) = (
                    (x * pixel + dx).rem_euclid(width),
                    (y * pixel + dy).rem_euclid(height),
                );
                let mine = (own[0]..own[2]).contains(&x) && (own[1]..own[3]).contains(&y);
                if mine {
                    0
                } else {
                    u32::from(at(&atlas, x, y)[0])
                }
            });
            area.sum::<u32>()
        };
        for pixel in [1, 2, 4] {
            // Bilinear filtering takes the four pixels whose middles are round the point.
            let near =
                |edge: i64, out: f64| ((edge as f64 + out) / pixel as f64 - 0.5).floor() as i64;
            for x in near(left, -reach)..=near(right, reach) + 1 {
                for y in [near(top, -reach), near(bottom, reach) + 1] {
                    assert_eq!(others(x, y, pixel), 0, "{own:?} at {pixel}: {x} {y}");
                }
            }
            for y in near(top, -reach)..=near(bottom, reach) + 1 {
                for x in [near(left, -reach), near(right, reach) + 1] {
                    assert_eq!(others(x, y, pixel), 0, "{own:?} at {pixel}: {x} {y}");
                }
            }
        }
    }
}

/// The value an ink has at a point of a cap's UVs, as a renderer finds it: nothing outside the
/// legend's rectangle, bilinear inside.
fn shade(atlas: &LegendAtlas, uv: &LegendUv, u: f64, v: f64) -> f64 {
    let share = |i: usize, at: f64| (at - uv.cap[i]) / (uv.cap[i + 2] - uv.cap[i]);
    let (across, up) = (share(0, u), share(1, v));
    if !(0.0..=1.0).contains(&across) || !(0.0..=1.0).contains(&up) {
        return 0.0;
    }
    let [left, top, right, bottom] = pixels(atlas, uv.atlas).map(|edge| edge as f64);
    let x = left + across * (right - left) - 0.5;
    let y = bottom - up * (bottom - top) - 0.5;
    let value = |dx: f64, dy: f64| {
        f64::from(at(atlas, (x.floor() + dx) as i64, (y.floor() + dy) as i64)[0]) / 255.0
    };
    let (fx, fy) = (x - x.floor(), y - y.floor());
    let row = |dy| value(0.0, dy) * (1.0 - fx) + value(1.0, dy) * fx;
    row(0.0) * (1.0 - fy) + row(1.0) * fy
}

#[test]
fn nothing_prints_beyond_the_top() {
    let size = top("R3 1u");
    let all = size.to_rect().inflate(5.0, 5.0);
    let half = Rect::new(-3.0, -3.0, size.width / 2.0, size.height / 2.0);
    let beside = Rect::new(size.width + 1.0, 2.0, size.width + 3.0, 4.0);
    let [all, half, beside] = [all, half, beside].map(|at| block(size, at, InkChannel::Legend));
    let mixed = Form::new([
        half.items[0].clone(),
        beside.items[0].clone().ink(InkChannel::Sub),
    ]);
    let caps = [&all, &half, &beside, &mixed].map(|form| cap("", form, size));
    let atlas = build(&caps);
    check_places(&atlas);
    let uvs: Vec<_> = atlas.uvs().collect();
    let all = uvs[0].unwrap();
    for along in [0.05, 0.5, 0.95] {
        for (inside, outside) in [(0.005, -0.005), (0.995, 1.005)] {
            for (at, inked) in [(inside, 1.0), (outside, 0.0)] {
                assert!(
                    (shade(&atlas, &all, at, along) - inked).abs() < 1e-9,
                    "u {at}"
                );
                assert!(
                    (shade(&atlas, &all, along, at) - inked).abs() < 1e-9,
                    "v {at}"
                );
            }
        }
    }
    // The faces of a cap that do not print have their UVs here.
    let unprinted = fusio_core::mesh::quad::UNPRINTED;
    assert!(shade(&atlas, &all, unprinted.x, unprinted.y).abs() < 1e-9);
    // The back left quarter is at low u and high v.
    let half = uvs[1].unwrap();
    assert!(shade(&atlas, &half, 0.25, 0.75) > 0.99);
    assert!(shade(&atlas, &half, 0.75, 0.25) < 0.01);
    assert_eq!(uvs[2], None);
    assert_eq!(uvs[3].map(|uv| uv.cap), uvs[1].map(|uv| uv.cap));
}

#[test]
fn caps_that_print_the_same_share_a_drawing() {
    let set = set(&json!({}));
    let on = |id: &str| set[id].for_width(1.0);
    let (first, third) = (top("R1 1u"), top("R3 1u"));
    assert_ne!(first, third);
    let caps = [
        cap("A", on("A"), third),
        cap("A again", on("A"), third),
        cap("A on another row", on("A"), first),
        cap("B", on("B"), third),
        cap("blank", on("Space"), third),
        cap("Ctrl", on("Ctrl"), third),
        cap("Ctrl on another row", on("Ctrl"), first),
    ];
    let atlas = build(&caps);
    let uvs: Vec<_> = atlas.uvs().collect();
    assert_eq!(uvs.len(), caps.len());
    assert_eq!(uvs[0], uvs[1]);
    // A letter hangs from the back left corner: the same ink, at another share of a longer top.
    let [here, there] = [uvs[0].unwrap(), uvs[2].unwrap()];
    assert_eq!(here.atlas, there.atlas);
    assert_ne!(here.cap, there.cap);
    let from_back = |uv: LegendUv, top: Size| (1.0 - uv.cap[3]) * top.height;
    assert!((from_back(here, third) - from_back(there, first)).abs() < 1e-9);
    assert_ne!(uvs[0], uvs[3]);
    assert_eq!(uvs[4], None);
    // A word is in the middle, which is elsewhere.
    assert_ne!(uvs[5].unwrap().atlas, uvs[6].unwrap().atlas);
    assert_eq!(rects(&atlas).len(), 4);
}

#[test]
fn the_same_caps_give_the_same_bytes() {
    let sets = [json!({ "mods": "both" }), json!({ "script": "hangul" })].map(|o| set(&o));
    let top = top("R4 1.25u");
    let caps = sets.iter().flat_map(|set| {
        let legends = set.iter().take(60);
        legends.map(|(id, legend)| cap(id, legend.for_width(1.25), top))
    });
    let caps: Vec<_> = caps.collect();
    let files = [1, 2, 7].map(|threads| {
        let pool = rayon::ThreadPoolBuilder::new().num_threads(threads).build();
        let atlas = pool.unwrap().install(|| build(&caps));
        atlas.png()
    });
    assert!(files[0] == files[1] && files[0] == files[2]);
}

#[test]
fn an_atlas_can_be_empty() {
    let atlas = build(&[]);
    assert_eq!(atlas.uvs().len(), 0);
    assert!(atlas.pixels().iter().all(|value| *value == 0));
    let image = png::Decoder::new(std::io::Cursor::new(atlas.png()));
    let info = image.read_info().unwrap().info().size();
    assert_eq!([info.0, info.1], atlas.size_px());
}

#[test]
fn what_cannot_be_built_says_so() {
    let context = LegendContext::default();
    let size = Size::new(150.0, 150.0);
    let blocks = [0.0, 1.0].map(|x| {
        let at = Rect::new(x, 0.0, 149.0, 149.0);
        block(size, at, InkChannel::Legend)
    });
    let caps = blocks.each_ref().map(|form| cap("", form, size));
    let error = LegendAtlas::build(&caps, &context).unwrap_err();
    assert_eq!(error.code(), "atlas-too-large");
    let message = error.diagnostic("keyset.json", "").message;
    assert!(message.contains("8192 x 8192 px"), "{message}");
    assert!(
        message.contains("export fewer kits or layouts at once"),
        "{message}"
    );
    // One of them fits.
    LegendAtlas::build(&caps[..1], &context).unwrap();

    let [good, bad] = ["A", "\u{4E00}"].map(|text| Item::new(Text::new(text, 5.0)).into());
    let caps = [cap("good", &good, size), cap("bad", &bad, size)];
    let error = LegendAtlas::build(&caps, &context).unwrap_err();
    assert_eq!(error.code(), "missing-glyph");
    assert!(error.to_string().starts_with("bad: "), "{error}");
}

#[test]
fn the_file_holds_the_image() {
    let set = set(&json!({ "script": "hiragana" }));
    let (first, tall) = (top("R1 1u"), top("R3 1x2u"));
    let odd = "<\u{1}\"&\"> on cherry R1 1u";
    let caps = [
        cap("Q", set["Q"].for_width(1.0), first),
        cap(odd, set[","].for_width(1.0), first),
        cap("Space", set["Space"].for_width(1.0), first),
        cap("Plus", set["Num +"].for_width(1.0), tall),
        cap("Q too", set["Q"].for_width(1.0), first),
    ];
    let atlas = build(&caps);

    // The image: plain numbers, so nothing in it may tell a viewer to convert them.
    let decoder = png::Decoder::new(std::io::Cursor::new(atlas.png()));
    let mut image = decoder.read_info().unwrap();
    let info = image.info();
    assert_eq!(
        (info.color_type, info.bit_depth),
        (png::ColorType::Rgb, png::BitDepth::Eight)
    );
    assert!(info.srgb.is_none() && info.gama_chunk.is_none() && info.icc_profile.is_none());
    let mut pixels_read = vec![0; image.output_buffer_size().unwrap()];
    image.next_frame(&mut pixels_read).unwrap();
    assert_eq!(pixels_read, atlas.pixels());

    let entry = atlas.describe("legends.png");
    assert_eq!(
        (&*entry.image, entry.size_px, entry.px_per_mm),
        ("legends.png", atlas.size_px(), PX_PER_MM)
    );
}
