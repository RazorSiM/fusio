//! Templates: SVG files of a cap's printed top that novelties are drawn in.

use fusio_core::profile::spec::{CapSpec, catalogue};
use fusio_core::schema::{Art, NameMap, PaletteColour};
use fusio_core::surface::legends::shape::Shape;
use fusio_core::surface::novelties::{Novelty, template};
use fusio_core::{ValidationError, profile::ProfileId};
use kurbo::{BezPath, Point, Rect, Shape as _};
use roxmltree::{Document, Node};

const CAPS: [&str; 4] = [
    "cherry R1 1u",
    "cherry R3 2.25u",
    "cherry R3 1.5x2u iso",
    "cherry R3 1u bar",
];

fn parse(svg: &str) -> Result<Novelty, ValidationError> {
    Novelty::parse("new", svg, &NameMap::<PaletteColour>::default())
}

fn guide<'a>(document: &'a Document<'a>) -> Node<'a, 'a> {
    let mut layers = document.root_element().children();
    layers
        .find(|node| node.attribute("id") == Some("guide"))
        .expect("there is a guide")
}

/// The outline of the printed top in a template's guide.
fn edge(guide: Node) -> BezPath {
    let paths = guide.children().filter(|node| node.has_tag_name("path"));
    let edge = paths.filter_map(|path| path.attribute("d")).nth(1);
    BezPath::from_svg(edge.expect("an outline")).unwrap()
}

#[test]
fn a_template_is_a_page_of_the_printed_top_s_size_that_loads_as_an_empty_novelty() {
    for spec in CAPS {
        let cap: CapSpec = spec.parse().unwrap();
        let svg = template(&cap);
        let document = Document::parse(&svg).unwrap();
        let root = document.root_element();
        let top = cap.top_rect().size();
        for (attribute, wanted) in [("width", top.width), ("height", top.height)] {
            let mm = root.attribute(attribute).unwrap().strip_suffix("mm");
            let mm: f64 = mm.unwrap().parse().unwrap();
            assert!((mm - wanted).abs() < 1e-4, "{spec}: {attribute} {mm}");
        }
        assert!(document.descendants().all(|n| !n.has_tag_name("text")));

        let problems = parse(&svg).unwrap_err().diagnostics;
        let [problem] = problems.as_slice() else {
            panic!("{spec}: {problems:?}");
        };
        assert_eq!(
            (problem.file.as_str(), problem.path.as_str()),
            ("novelties/new.svg", "")
        );
        assert_eq!(problem.code, "empty-drawing");
        assert_eq!(problem.message, "nothing is drawn in its ink groups");
    }
}

/// A shape drawn in any layer loads, and in the middle of the cap it prints where it was drawn.
#[test]
fn a_shape_drawn_in_a_template_prints_where_it_was_drawn() {
    for spec in CAPS {
        let cap: CapSpec = spec.parse().unwrap();
        for ink in ["legend", "sub", "sub2"] {
            let layer = format!(r#"inkscape:label="{ink}"/>"#);
            let drawn = r##"><rect x="6" y="3" width="4" height="2" fill="#0A8F5C"/></g>"##;
            let filled = layer.replace("/>", drawn);
            let novelty = parse(&template(&cap).replace(&layer, &filled)).unwrap();
            let [only] = novelty.inks() else {
                panic!("{novelty:?}");
            };
            assert_eq!(only.channel().as_str(), ink);
            assert_eq!(only.colour().to_string(), "#0A8F5C");
            let off = only.bounds() - Rect::new(6.0, 3.0, 10.0, 5.0);
            assert!(off.x0.abs() + off.y0.abs() + off.x1.abs() + off.y1.abs() < 1e-5);
            assert_eq!(novelty.check(&cap, &Art::from("new".to_owned())), Ok(()));
        }
    }
}

/// The guide's edge is the printed top: a rectangle with round corners, or an L.
#[test]
fn the_guide_shows_the_top_of_every_cap() {
    for cap in ProfileId::ALL.iter().copied().flat_map(catalogue) {
        let svg = template(&cap);
        let document = Document::parse(&svg).unwrap_or_else(|e| panic!("{cap}: {e}"));
        let edge = edge(guide(&document));
        let top = cap.top_rect().size();
        let outline = edge.bounding_box();
        let off = outline - top.to_rect();
        // The sides of a tilted spherical top are not parallel: it is wider at its low end.
        let [sides, ends] = match cap.profile() {
            ProfileId::Cherry => [0.1, 0.1],
            ProfileId::Sa => [0.65, 0.2],
        };
        assert!(
            off.x0.abs().max(off.x1.abs()) < sides && off.y0.abs().max(off.y1.abs()) < ends,
            "{cap}: {outline:?} on {top}"
        );
        assert!(Shape::from(edge.clone()).covers());
        // Which of the corners the top fills, half a corner's radius in.
        let filled = [(1.0, 1.0), (top.width - 1.0, 1.0), (1.0, top.height - 1.0)]
            .map(|at| edge.contains(Point::from(at)));
        let expected = match cap.shape().as_str() {
            "iso" => [true, true, false],
            "big-enter" => [false, true, true],
            _ => [true; 3],
        };
        assert_eq!(filled, expected, "{cap}");
    }
}

#[test]
fn the_guide_shows_homing_marks_and_windows_where_they_are() {
    let marks = |spec: &str| -> Vec<[f64; 4]> {
        let svg = template(&spec.parse().unwrap());
        let document = Document::parse(&svg).unwrap();
        let rects = guide(&document).children();
        let rects = rects.filter(|node| node.has_tag_name("rect")).map(|rect| {
            ["x", "y", "width", "height"].map(|name| rect.attribute(name).unwrap().parse().unwrap())
        });
        rects.collect()
    };
    for plain in [
        "cherry R3 1u",
        "cherry R3 1u scoop",
        "cherry R4 6.25u convex",
    ] {
        assert!(marks(plain).is_empty(), "{plain}");
    }
    for spec in [
        "cherry R3 1u bar",
        "cherry R3 1u nub",
        "cherry R2 1.25u bar",
    ] {
        let cap: CapSpec = spec.parse().unwrap();
        let (top, bump) = (cap.top_rect(), cap.homing_mark().unwrap());
        let marks = marks(spec);
        let [[x, y, width, height]] = marks[..] else {
            panic!("{marks:?}");
        };
        // Its distances from the left and the front edge.
        assert!((x - (bump.x0 - top.x0)).abs() < 1e-3);
        assert!((top.height() - y - height - (bump.y0 - top.y0)).abs() < 1e-3);
        assert!((width - bump.width()).abs() < 1e-3 && (height - bump.height()).abs() < 1e-3);
    }
    // A bar is in the front half. A window goes on to the front edge.
    assert!(marks("cherry R3 1u bar")[0][1] > 8.0);
    let [[_, y, _, height]] = marks("cherry R3 1.75u stepped window")[..] else {
        panic!("one window");
    };
    let top: CapSpec = "cherry R3 1.75u stepped window".parse().unwrap();
    assert!((y + height - top.top_rect().height()).abs() < 1e-3);
}
