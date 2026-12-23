//! 2D previews of keyboards: the caps on their seats, and what is missing.

use std::fs;

use fusio_core::colour::{HexColour, delta_e2000};
use fusio_core::kit::keyset::Keyset;
use fusio_core::layout::ExampleBoard;
use fusio_core::layout::hhkb::Design;
use fusio_core::layout::model::{Layout, Seat};
use fusio_core::layout::place::{Placed, place};
use fusio_core::preview::render2d::{Preview, Subject, draw};
use kurbo::{BezPath, ParamCurveNearest, Point, Shape as _, Vec2};
use resvg::tiny_skia::{Pixmap, Transform};
use roxmltree::{Document, Node};
use serde_json::{Value, json};
use tempfile::TempDir;

use keyset_project::{key_with, keyset, kit, project};
use preview_page::{Cap, Image, UNIT, check_colours, check_places, keys, parsed};

#[expect(dead_code, reason = "it has projects for other tests too")]
mod keyset_project;
mod preview_page;

/// A seat with the fields in `more`.
fn seat(x: f64, legend: &str, more: Value) -> Value {
    let mut seat = json!({"x": x, "y": 0, "row": "R3", "accepted_legends": [legend]});
    let Value::Object(more) = more else {
        panic!("fields")
    };
    seat.as_object_mut().unwrap().extend(more);
    seat
}

/// A keyset, and a layout with a turned half that it does not cover all of.
fn split() -> (TempDir, Keyset) {
    let keys = json!([
        key_with("A", json!({})),
        key_with("S", json!({"x": 1, "style": "mod"})),
        key_with("Enter", json!({"x": 2, "w": 1.5, "h": 2, "shape": "iso"})),
        key_with(
            "Shift",
            json!({"x": 4, "w": 2.25, "row": "R4", "style": "mod"})
        ),
        key_with("K", json!({"x": 7, "row": "R2"})),
        key_with("Esc", json!({"x": 8, "row": "R1"})),
    ]);
    let half = json!({"rotation_deg": -25, "rx": 6, "ry": 1, "y": 1});
    let with_half = |more: Value| {
        let mut fields = half.clone();
        let own = more.as_object().unwrap().clone();
        fields.as_object_mut().unwrap().extend(own);
        fields
    };
    let seats = json!([
        seat(0.0, "A", json!({})),
        seat(1.5, "S", json!({"rotation_deg": 10, "rx": 2, "ry": 0.5})),
        seat(3.0, "Enter", json!({"w": 1.5, "h": 2, "shape": "iso"})),
        seat(6.0, "Shift", with_half(json!({"w": 2.25, "row": "R4"}))),
        seat(8.25, "K", with_half(json!({}))),
        seat(9.25, "B", with_half(json!({}))),
        seat(0.0, "Space", json!({"y": 3, "w": 6.25, "row": "R4"})),
    ]);
    let layout = json!({"schema_version": 1, "name": "Split / 8", "seats": seats});
    let placements = json!({
        "desk": {"layout": "layouts/split.json", "kits": ["base"]},
        "filled": {"layout": "layouts/split.json", "kits": ["base"], "fill": "mod"},
    });
    let folder = project(&[
        ("keyset.json", keyset(json!({"placements": placements}))),
        ("kits/base.json", kit("Base", &keys)),
        ("layouts/split.json", layout.to_string()),
    ]);
    let keyset = Keyset::load(folder.path()).unwrap();
    (folder, keyset)
}

/// Where the middle of a seat is on a page with the same margin on all sides.
fn at(seat: &Seat, layout: &Layout, page: [f64; 2]) -> Point {
    let from_middle = seat.rect.center() - layout.bounds().center();
    (from_middle * UNIT + Vec2::from((page[0], page[1])) / 2.0).to_point()
}

/// Check that a keyboard's caps are on their seats.
fn check(keyset: &Keyset, placed: &Placed, preview: &Preview) {
    let caps = placed.caps.iter().map(|worn| Cap {
        at: at(worn.seat, placed.layout, preview.size_mm),
        turned_deg: worn.seat.rotation_deg,
        spec: worn.cap,
        form: &worn.form,
        inks: worn.inks(),
        colour: worn.style.cap.hex,
    });
    let caps: Vec<_> = caps.collect();
    check_places(&caps, preview);
    check_colours(keyset, &caps, preview);
}

#[test]
fn caps_are_on_their_seats_and_the_rest_is_empty() {
    let (_folder, keyset) = split();
    let layout = Layout::of(&keyset.placements[0].layout, keyset.profile).unwrap();
    let placed = place(&keyset, &layout, Some(&keyset.placements[0]));
    assert_eq!((placed.caps.len(), placed.missing.len()), (5, 2));
    let preview = draw(&keyset, &[Subject::Keyboard(&placed)])
        .unwrap()
        .remove(0);
    check(&keyset, &placed, &preview);
    parsed(&preview.svg);

    let titles: Vec<String> = keys(&preview.svg).into_iter().map(|k| k.title).collect();
    let expected = [
        "base.A (cherry R3 1u, alpha)",
        "base.S (cherry R3 1u, mod)",
        "base.Enter (cherry R3 1.5x2u iso, alpha)",
        "base.Shift (cherry R4 2.25u, mod)",
        "base.K (cherry R2 1u, alpha) on a seat in R3",
    ];
    assert_eq!(titles, expected);
    for title in [
        "B has no cap (cherry R3 1u)",
        "Space has no cap (cherry R4 6.25u",
    ] {
        assert_eq!(preview.svg.matches(title).count(), 1, "{title}");
    }

    // The board shows through a seat without a cap. It is the same right beside the seats, and
    // further out is its rim.
    let image = Image::of(&preview);
    let beside = |mm: f64| {
        let corner = layout.bounds().origin() - layout.bounds().center();
        let page = Vec2::new(preview.size_mm[0], preview.size_mm[1]) / 2.0;
        (corner * UNIT + page - Vec2::new(mm, -10.0)).to_point()
    };
    let (well, rim) = (image.at(beside(0.45)), image.at(beside(4.0)));
    for missing in &placed.missing {
        let middle = at(missing.seat, &layout, preview.size_mm);
        assert!(image.difference(middle, well) < 0.5, "{}", missing.seat.id);
    }
    assert!(image.difference(beside(0.45), rim) > 5.0);
    assert!(image.difference(Point::new(1.0, 1.0), rim) > 5.0);
}

/// A preview of the example board's layout, or of one with only some of its seats.
fn cased(keyset: &Keyset, seats: Option<usize>) -> (Layout, Preview) {
    let mut file = ExampleBoard::Hhkb7u.layout();
    file.seats.truncate(seats.unwrap_or(usize::MAX));
    let layout = Layout::new(&file, "layout.json", keyset.profile).unwrap();
    let preview = {
        let placed = place(keyset, &layout, None);
        draw(keyset, &[Subject::Keyboard(&placed)])
            .unwrap()
            .remove(0)
    };
    (layout, preview)
}

/// The colour that the SVG has at a place, drawn by itself.
fn in_svg(preview: &Preview) -> impl Fn(Point) -> HexColour {
    const PX_PER_MM: f64 = 4.0;
    let [width, height] = preview.size_mm.map(|mm| (mm * PX_PER_MM) as u32);
    let mut picture = Pixmap::new(width, height).unwrap();
    // The tree counts in CSS pixels.
    let scale = f64::from(width) / f64::from(parsed(&preview.svg).size().width());
    let scale = Transform::from_scale(scale as f32, scale as f32);
    resvg::render(&parsed(&preview.svg), scale, &mut picture.as_mut());
    move |at| {
        let [x, y] = [at.x, at.y].map(|mm| (mm * PX_PER_MM) as u32);
        let pixel = picture.pixel(x, y).unwrap();
        HexColour::new(pixel.red(), pixel.green(), pixel.blue())
    }
}

#[test]
fn a_board_has_the_colour_of_its_case() {
    let (_folder, keyset) = split();
    let board = ExampleBoard::Hhkb7u;
    let (_, preview) = cased(&keyset, None);
    let image = Image::of(&preview);
    let middle = Point::new(preview.size_mm[0] / 2.0, 0.0);
    // First comes the backdrop, and then the back of the frame. The caps have some shade on it.
    let down = (0..200).map(|step| middle + Vec2::new(0.0, f64::from(step) * 0.1));
    let of_case = down.filter(|place| image.at(*place) == board.colour());
    let tenths = of_case.count();
    let frame = (Design::default().back * 10.0) as usize;
    assert!((frame - 10..=frame + 1).contains(&tenths), "{tenths}");
}

#[test]
fn a_case_is_solid_in_the_front_corners_that_have_no_keys() {
    let (_folder, keyset) = split();
    let colour = ExampleBoard::Hhkb7u.colour();
    let (layout, preview) = cased(&keyset, None);
    let (image, svg) = (Image::of(&preview), in_svg(&preview));
    let page = Vec2::from((preview.size_mm[0], preview.size_mm[1]));
    let at = |x: f64, y: f64| {
        ((Point::new(x, y) - layout.bounds().center()) * UNIT + page / 2.0).to_point()
    };
    // Beside the front row, but for the shade of the caps next to it.
    for x in [0.0, 0.4, 0.8, 1.2] {
        for y in [4.25, 4.6, 5.0] {
            for x in [x, 15.0 - x] {
                assert_eq!(image.at(at(x, y)), colour, "{x}, {y}");
                assert_eq!(svg(at(x, y)), colour, "{x}, {y} in the SVG");
            }
        }
    }
    // Between the caps it is as dark as ever.
    let gap = at(2.5, 4.5);
    assert!(image.difference(gap, colour) > 30.0);
    assert!(delta_e2000(svg(gap).to_lab(), colour.to_lab()) > 30.0);
}

#[test]
fn a_well_is_the_key_field_of_the_case() {
    let (_folder, keyset) = split();
    let case = ExampleBoard::Hhkb7u.case();
    let mesh = case.mesh();
    // The plate, which is the floor of the key field, and all that is level at a height of 0.
    let plate = mesh.faces.iter().find(|face| {
        let mut corners = face.first..face.first + face.sides;
        corners.all(|corner| mesh.position(corner).z == 0.0)
    });
    let plate = plate.unwrap();
    let plate = (plate.first..plate.first + plate.sides).map(|corner| mesh.position(corner));
    let plate: Vec<Point> = plate.map(|at| Point::new(at.x, -at.y)).collect();
    let [low, high] = mesh.bounds();
    let middle = ExampleBoard::Hhkb7u.layout();
    let middle = Layout::new(&middle, "layout.json", keyset.profile).unwrap();
    let middle = middle.bounds().center().to_vec2() * UNIT;

    // Some of its seats do not make the board smaller.
    let pages = [None, Some(4)].map(|seats| {
        let (_, preview) = cased(&keyset, seats);
        let document = Document::parse(&preview.svg).unwrap();
        let title = |node: &Node| node.has_tag_name("title") && node.text() == Some("Board");
        let title = document.descendants().find(title).unwrap();
        let shapes = title.next_siblings().filter(Node::is_element);
        let shapes: Vec<_> = shapes.skip(2).collect();
        let [frame, well] = shapes[..] else {
            panic!("a frame and a well: {shapes:?}")
        };
        let number = |name| frame.attribute(name).unwrap().parse::<f64>().unwrap();
        // The page's corner in the plate's frame, with y down.
        let corner = middle - Vec2::from((preview.size_mm[0], preview.size_mm[1])) / 2.0;
        // The walls lean inwards on their way down, by up to 8 degrees, and begin under a bevel of
        // about 2 mm. So the solid is a little smaller than the edge that they are measured from.
        let [left, top] = [corner.x + number("x"), corner.y + number("y")];
        let [right, bottom] = [left + number("width"), top + number("height")];
        for further_in in [low.x - left, right - high.x, -high.y - top, bottom + low.y] {
            assert!((-2e-3..0.4).contains(&further_in), "{further_in}");
        }
        assert_eq!(number("rx"), Design::default().corner_radius);

        let well = BezPath::from_svg(well.attribute("d").unwrap()).unwrap();
        for at in &plate {
            let near = well.segments().map(|side| {
                let nearest = side.nearest(*at - corner, 1e-6);
                nearest.distance_sq.sqrt()
            });
            let off = near.fold(f64::MAX, f64::min);
            assert!(off < 4e-3, "{at} is off by {off}");
        }
        let area = |outline: &[Point]| {
            let next = outline.iter().cycle().skip(1);
            let sides = outline.iter().zip(next);
            let twice: f64 = sides.map(|(a, b)| a.to_vec2().cross(b.to_vec2())).sum();
            twice.abs() / 2.0
        };
        assert!((well.area().abs() - area(&plate)).abs() < 1.0);
        preview.size_mm
    });
    assert_eq!(pages[0], pages[1]);
}

#[test]
fn only_a_cap_from_another_row_has_a_mark() {
    let (_folder, keyset) = split();
    let layout = Layout::of(&keyset.placements[0].layout, keyset.profile).unwrap();
    let placed = place(&keyset, &layout, None);
    let preview = draw(&keyset, &[Subject::Keyboard(&placed)])
        .unwrap()
        .remove(0);
    assert_eq!(preview.svg.matches("<circle").count(), 1);
    let line = preview.svg.lines().find(|line| line.contains("<circle"));
    assert!(line.unwrap().contains("base.K "));
}

#[test]
fn files_have_names_of_their_own_that_any_system_takes() {
    let (folder, keyset) = split();
    let layout = Layout::of(&keyset.placements[0].layout, keyset.profile).unwrap();
    let mut placed: Vec<_> = keyset
        .placements
        .iter()
        .map(|placement| place(&keyset, &layout, Some(placement)))
        .collect();
    placed.push(place(&keyset, &layout, None));
    // With `fill`, no seat is empty.
    assert_eq!(placed[1].missing.len(), 0);
    let subjects: Vec<_> = placed.iter().map(Subject::Keyboard).collect();
    let pictures = draw(&keyset, &subjects).unwrap();
    let names: Vec<_> = pictures.iter().map(|picture| &*picture.name).collect();
    assert_eq!(names, ["layout_desk", "layout_filled", "layout_split-8"]);
    check(&keyset, &placed[1], &pictures[1]);
    for name in names {
        fs::write(folder.path().join(name), "").unwrap();
    }
}
