//! Text and glyph measurements against golden values (`golden/fonts_*.tsv`): boxes are x0, y0, x1,
//! y1 with y down, in mm for lines of text and in ems for single glyphs.

use fusio_core::surface::fonts::{BundledFont, Condense, FontLibrary, svg_path};
use kurbo::{Affine, BezPath, Rect, Shape, Vec2};
use resvg::tiny_skia::{Pixmap, Transform};
use resvg::usvg;

/// The rows of a table: tab-separated fields, comments dropped.
fn rows(table: &'static str) -> impl Iterator<Item = Vec<&'static str>> {
    table
        .lines()
        .filter(|line| !line.starts_with('#'))
        .map(|line| line.split('\t').collect())
}

/// A field's number, `None` if it is empty.
fn number(field: &str) -> Option<f64> {
    (!field.is_empty()).then(|| field.parse().unwrap())
}

fn golden_box(fields: &[&str]) -> Option<Rect> {
    let edge = |i: usize| number(fields[i]);
    Some(Rect::new(edge(0)?, edge(1)?, edge(2)?, edge(3)?))
}

/// The largest distance between two boxes' edges.
fn apart(a: Rect, b: Rect) -> f64 {
    let edges = [a.x0 - b.x0, a.y0 - b.y0, a.x1 - b.x1, a.y1 - b.y1];
    edges.into_iter().map(f64::abs).fold(0.0, f64::max)
}

#[test]
fn proportions_match() {
    let library = FontLibrary::new();
    for row in rows(include_str!("golden/fonts_metrics.tsv")) {
        let metrics = library.face(row[0]).unwrap().metrics();
        let measured = [
            Some(metrics.cap),
            Some(metrics.x_height),
            metrics.kana,
            metrics.katakana,
        ];
        for (measured, golden) in measured.into_iter().zip(&row[1..]) {
            let close = match (measured, number(golden)) {
                (Some(a), Some(b)) => (a - b).abs() < 1e-5,
                (a, b) => a == b,
            };
            assert!(close, "{}: {measured:?} is not {golden}", row[0]);
        }
    }
}

/// Lines in every bundled face, at several weights, sizes, spacings and strokes: ink boxes and
/// advances within a fifth of a micrometre.
#[test]
fn lines_of_text_match() {
    const TOLERANCE: f64 = 2e-4;
    let library = FontLibrary::new();
    for row in rows(include_str!("golden/fonts_lines.tsv")) {
        let mut face = library.face(row[0]).unwrap().clone();
        if !row[1].is_empty() {
            face = face.at_weight(row[1].parse().unwrap()).unwrap();
        }
        let [size, spacing, stroke] = [2, 3, 4].map(|i| number(row[i]).unwrap());
        let text = row[5];
        let advance = face.advance(text, size, spacing).unwrap();
        let mut off = (advance - number(row[6]).unwrap()).abs();
        let ink = face.ink_box(text, size, spacing, stroke).unwrap();
        off = match (ink, golden_box(&row[7..])) {
            (Some(ink), Some(golden)) => off.max(apart(ink, golden)),
            (ink, golden) => {
                assert_eq!(ink, golden, "{row:?}");
                off
            }
        };
        assert!(off < TOLERANCE, "{row:?}: {off} mm off: {ink:?}, {advance}");

        let path = face.outline(text, (0.0, 0.0), size, spacing).unwrap();
        if let Some(ink) = ink {
            let drawn = path.bounding_box().inflate(stroke / 2.0, stroke / 2.0);
            assert!(apart(drawn, ink) < 1e-9, "{row:?}: drawn off its box");
        }
    }
}

/// The ink area of an outline in square ems, filled nonzero as an SVG renderer fills it.
fn inked_area(outline: &BezPath) -> f64 {
    const PIXELS_PER_EM: f64 = 1500.0;
    let place = Affine::scale(PIXELS_PER_EM) * Affine::translate((0.1, 1.0));
    let data = svg_path(&(place * outline));
    let svg = format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="1800" height="1800"><path d="{data}"/></svg>"#
    );
    let tree =
        usvg::Tree::from_str(&svg, &usvg::Options::default(), &usvg::Resolvers::default()).unwrap();
    let mut pixels = Pixmap::new(1800, 1800).unwrap();
    resvg::render(&tree, Transform::identity(), &mut pixels.as_mut());
    let ink: f64 = pixels.pixels().iter().map(|p| f64::from(p.alpha())).sum();
    ink / 255.0 / PIXELS_PER_EM.powi(2)
}

/// Hangul narrowed and shortened with its strokes kept: bounds, and the area actually inked, which
/// tells whether counters stay open and overlapping edges fill.
#[test]
fn condensed_glyphs_match() {
    let library = FontLibrary::new();
    let hangul = library.bundled(BundledFont::NotoSansKr);
    for row in rows(include_str!("golden/fonts_condensed.tsv")) {
        let value = |i: usize| number(row[i]).unwrap();
        let how = Condense {
            scale: Vec2::new(value(1), value(2)),
            stems: Vec2::new(value(3), value(4)),
            gap: number(row[5]),
        };
        let character = row[0].parse().unwrap();
        let outline = hangul.condensed(character, &how).unwrap();
        let off = apart(outline.bounding_box(), golden_box(&row[6..]).unwrap());
        assert!(off < 1e-5, "{character}: bounds {off} em off");
        let area = inked_area(&outline) / value(10);
        assert!((area - 1.0).abs() < 2e-3, "{character}: {area} of the area");
    }
}

/// The tail added to ヨ is one with its stem: solid from inside the bottom bar to its round end.
#[test]
fn the_yo_stem_runs_on_below_its_bar() {
    let library = FontLibrary::new();
    let stems = [
        (BundledFont::RoundedMplus, 0.795, 0.7315),
        (BundledFont::RoundedMplusMedium, 0.804, 0.7385),
        (BundledFont::RoundedMplusRegular, 0.8125, 0.747),
    ];
    for (font, large, small) in stems {
        for (character, stem) in [('ヨ', large), ('ョ', small)] {
            let outline = &library.bundled(font).glyph(character).unwrap().outline;
            for step in 0..=10 {
                let y = -0.05 + 0.01 * f64::from(step);
                let winding = outline.winding((stem, y).into());
                assert_ne!(winding, 0, "{font}: {character} at {y}");
            }
        }
    }
}

#[test]
fn path_data_is_short_and_stable() {
    let mut path = BezPath::new();
    path.move_to((0.0, -0.000_01));
    path.line_to((1.5, -2.0));
    path.quad_to((10.0, 0.123_44), (3.0, 1.0 / 3.0));
    path.curve_to((1.0, 2.0), (3.0, 4.0), (5.0, 100.0));
    path.close_path();
    assert_eq!(
        svg_path(&path),
        "M0 0L1.5 -2Q10 0.1234 3 0.3333C1 2 3 4 5 100Z"
    );
}
