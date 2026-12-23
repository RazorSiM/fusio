//! The built-in icons against golden values (`golden/icons_ink.tsv`).

use fusio_core::surface::icons::{BuiltinIcon, Icon};
use kurbo::{Affine, PathEl};
use resvg::tiny_skia::{Color, Paint, PathBuilder, Pixmap, Transform};

/// The golden values come from rasters this fine, in pixels to the millimetre.
const FINE: f64 = 100.0;

/// The area an icon inks, in square millimetres.
fn area(icon: &Icon) -> f64 {
    let side = |length: f64| (length * FINE).ceil() as u32 + 2;
    let mut pixmap = Pixmap::new(side(icon.size.width), side(icon.size.height)).unwrap();
    let mut paint = Paint::default();
    paint.set_color(Color::WHITE);
    for shape in &icon.shapes {
        let mut path = PathBuilder::new();
        let to_pixels = Affine::translate((1.0, 1.0)) * Affine::scale(FINE);
        for element in &(to_pixels * &shape.path) {
            let at = |p: kurbo::Point| (p.x as f32, p.y as f32);
            match element {
                PathEl::MoveTo(p) => path.move_to(at(p).0, at(p).1),
                PathEl::LineTo(p) => path.line_to(at(p).0, at(p).1),
                PathEl::QuadTo(p, q) => path.quad_to(at(p).0, at(p).1, at(q).0, at(q).1),
                PathEl::CurveTo(p, q, r) => {
                    path.cubic_to(at(p).0, at(p).1, at(q).0, at(q).1, at(r).0, at(r).1);
                }
                PathEl::ClosePath => path.close(),
            }
        }
        let path = path.finish().unwrap();
        pixmap.fill_path(&path, &paint, shape.rule, Transform::identity(), None);
    }
    let covered: f64 = pixmap.pixels().iter().map(|p| f64::from(p.alpha())).sum();
    covered / 255.0 / (FINE * FINE)
}

/// Sizes to a hundredth of a millimetre (a golden box is whole pixels), areas to half a percent.
#[test]
fn ink_matches() {
    let mut rows = include_str!("golden/icons_ink.tsv")
        .lines()
        .filter(|line| !line.starts_with('#'));
    let mut seen = Vec::new();
    for row in &mut rows {
        let fields: Vec<&str> = row.split('\t').collect();
        let builtin = BuiltinIcon::named(fields[0]).unwrap_or_else(|| panic!("no {}", fields[0]));
        let [width, height, golden] = [1, 2, 3].map(|i| fields[i].parse::<f64>().unwrap());
        let icon = builtin.icon();
        let off = (icon.size.width - width)
            .abs()
            .max((icon.size.height - height).abs());
        assert!(
            off < 0.011,
            "{builtin}: {:?} is not {width} x {height}",
            icon.size
        );
        let area = area(icon);
        assert!(
            (area / golden - 1.0).abs() < 0.005,
            "{builtin}: {area} mm2 is not {golden}"
        );
        seen.push(builtin);
    }
    seen.sort();
    assert_eq!(seen, BuiltinIcon::ALL);
}

#[test]
fn every_outline_is_closed_and_starts_at_the_corner_of_its_box() {
    for builtin in BuiltinIcon::ALL {
        let icon = builtin.icon();
        for shape in &icon.shapes {
            assert!(shape.path.is_finite(), "{builtin}");
            for contour in shape.path.subpaths() {
                assert!(contour.len() > 2, "{builtin}");
                assert_eq!(contour.last(), Some(&PathEl::ClosePath), "{builtin}");
            }
        }
        let ink = fusio_core::surface::legends::shape::bounds(&icon.shapes).unwrap();
        assert!(ink.origin().to_vec2().hypot() < 1e-9, "{builtin}: {ink:?}");
        assert!((ink.size().to_vec2() - icon.size.to_vec2()).hypot() < 1e-9);
    }
}
