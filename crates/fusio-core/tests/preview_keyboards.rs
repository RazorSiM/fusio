//! 2D previews of keyboards: the caps on their seats, and what is missing.

use std::fs;

use fusio_core::colour::{HexColour, delta_e2000};
use fusio_core::kit::keyset::Keyset;
use fusio_core::layout::ExampleBoard;
use fusio_core::layout::body::Design;
use fusio_core::layout::model::{Layout, Seat};
use fusio_core::layout::place::{Placed, place};
use fusio_core::preview::render2d::{Preview, Subject, draw};
use fusio_core::profile::SculptRow;
use fusio_core::schema::{CaseEntry, CaseOptions, LayoutFile, SeatEntry};
use glam::DVec2;
use kurbo::{BezPath, ParamCurve, ParamCurveNearest, Point, Shape as _, Vec2};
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

/// A keyset, and a layout with a turned half that it does not cover all of. It has no case, so it is
/// in the middle of its page.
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
    let layout = json!({"schema_version": 1, "name": "Split / 8", "case": false, "seats": seats});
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

/// The example board's layout with a change, and a preview of it.
fn cased(keyset: &Keyset, change: impl FnOnce(&mut LayoutFile)) -> (Layout, Preview) {
    let mut file = ExampleBoard::Hhkb7u.layout();
    change(&mut file);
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
    let dark = HexColour::new(0x30, 0x34, 0x3A);
    let with = |colour| {
        Some(CaseEntry::Made(CaseOptions {
            colour,
            split: false,
        }))
    };
    let usual = Design::default().colour;
    for (case, colour) in [(None, usual), (with(None), usual), (with(Some(dark)), dark)] {
        let (_, preview) = cased(&keyset, |file| file.case = case);
        let image = Image::of(&preview);
        let middle = Point::new(preview.size_mm[0] / 2.0, 0.0);
        // First comes the backdrop, and then the back of the frame. The caps have some shade on it.
        let down = (0..200).map(|step| middle + Vec2::new(0.0, f64::from(step) * 0.1));
        let of_case = down.filter(|place| image.at(*place) == colour);
        let tenths = of_case.count();
        let frame = (Design::default().back * 10.0) as usize;
        assert!((frame - 10..=frame + 1).contains(&tenths), "{tenths}");
    }
}

#[test]
fn a_layout_that_wants_no_case_is_on_a_plain_board() {
    let (_folder, keyset) = split();
    let (layout, preview) = cased(&keyset, |file| file.case = Some(CaseEntry::None));
    let page = Vec2::from((preview.size_mm[0], preview.size_mm[1]));
    let seats = layout.bounds();
    let at = |x: f64, y: f64| ((Point::new(x, y) - seats.center()) * UNIT + page / 2.0).to_point();
    let image = Image::of(&preview);
    // Its rim is not of the case's colour, and it has no block where there is no key.
    let rim = image.at(at(7.5, -0.3));
    assert!(image.difference(at(7.5, -0.3), Design::default().colour) > 10.0);
    assert!(image.difference(at(0.4, 4.6), rim) > 5.0);
}

#[test]
fn a_case_is_solid_in_the_front_corners_that_have_no_keys() {
    let (_folder, keyset) = split();
    let colour = Design::default().colour;
    let (layout, preview) = cased(&keyset, |_| {});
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

/// A change to a layout file.
type Change = fn(&mut LayoutFile);

/// Keys round a gap of a unit, and two more at some distance from them.
fn with_an_island_and_a_second_opening(file: &mut LayoutFile) {
    let place = |n: usize| (n % 5, n / 5);
    let round = (0..15).map(place).filter(|place| *place != (2, 1));
    let places = round.map(|(x, y)| (x as f64, y as f64));
    let places = places.chain([(6.5, 1.0), (6.5, 2.0)]);
    let seat = |(x, y)| SeatEntry::new(x, y, SculptRow::R3, "A");
    file.seats = places.map(seat).collect();
}

#[test]
fn the_wells_are_the_openings_of_the_case() {
    let (_folder, keyset) = split();
    let boards: [(&str, Change, usize); 3] = [
        ("the example", |_| {}, 1),
        ("four of its seats", |file| file.seats.truncate(4), 1),
        ("an island", with_an_island_and_a_second_opening, 3),
    ];
    for (name, change, edges) in boards {
        let (layout, preview) = cased(&keyset, change);
        let body = layout.body().unwrap();
        let mesh = body.mesh();
        let document = Document::parse(&preview.svg).unwrap();
        let title = |node: &Node| node.has_tag_name("title") && node.text() == Some("Board");
        let title = document.descendants().find(title).unwrap();
        let shapes = title.next_siblings().filter(Node::is_element);
        let shapes: Vec<_> = shapes.skip(2).collect();
        let [frame, wells @ ..] = shapes.as_slice() else {
            panic!("{name}: {shapes:?}")
        };
        assert_eq!(wells.len(), edges, "{name}");
        let number = |name| frame.attribute(name).unwrap().parse::<f64>().unwrap();
        let [width, height] = [number("width"), number("height")];
        let of_frame = Vec2::new(number("x") + width / 2.0, number("y") + height / 2.0);
        // It is in the middle of the page.
        let page = Vec2::from((preview.size_mm[0], preview.size_mm[1]));
        assert!((of_frame - page / 2.0).hypot() < 0.2, "{name}: {of_frame}");
        // The page's corner in the plate's frame, with y down.
        let plans = layout.plan().unwrap();
        let corners = plans[0].frame.iter().map(|corner| corner.at);
        let corners = corners.fold(Vec2::ZERO, |sum, at| sum + Vec2::new(at.x, -at.y));
        let corner = corners / 4.0 - of_frame;
        let [low, high] = mesh.bounds();
        // The walls lean inwards on their way down, by up to 8 degrees, and begin under a bevel of
        // about 2 mm. So the solid is a little smaller than the edge that they are measured from.
        let [left, top] = [corner.x + number("x"), corner.y + number("y")];
        let [right, bottom] = [left + width, top + height];
        for further_in in [low.x - left, right - high.x, -high.y - top, bottom + low.y] {
            assert!((-2e-3..0.4).contains(&further_in), "{name}: {further_in}");
        }
        assert_eq!(number("rx"), Design::default().corner_radius);

        // The walls meet the plate where the wells and the islands have their edges.
        let foot = mesh.positions.iter().filter(|at| at.z == 0.0);
        let foot: Vec<Point> = foot.map(|at| Point::new(at.x, -at.y) - corner).collect();
        let paths = wells.iter().map(|well| well.attribute("d").unwrap());
        let paths: Vec<BezPath> = paths.map(|d| BezPath::from_svg(d).unwrap()).collect();
        for at in &foot {
            let sides = paths.iter().flat_map(BezPath::segments);
            let near = sides.map(|side| side.nearest(*at, 1e-6).distance_sq.sqrt());
            let off = near.fold(f64::MAX, f64::min);
            assert!(off < 4e-3, "{name}: {at} is off by {off}");
        }
        for side in paths.iter().flat_map(BezPath::segments) {
            let near = foot.iter().map(|at| at.distance(side.start()));
            assert!(near.fold(f64::MAX, f64::min) < 4e-3, "{name}: {side:?}");
        }
    }
}

/// Two blocks of keys that lean away from each other, and one key beside them.
fn with_a_slanted_front(file: &mut LayoutFile) {
    let block = |corner: f64, degrees: f64, first: f64| {
        (0..9).map(move |n| {
            let (across, down) = (f64::from(n % 3), f64::from(n / 3));
            let mut seat = SeatEntry::new(corner + first + across, down, SculptRow::R3, "A");
            (seat.rx, seat.rotation_deg) = (corner, degrees);
            seat
        })
    };
    let key = SeatEntry::new(-0.6, 0.8, SculptRow::R3, "A");
    file.seats = [key].into_iter().collect();
    file.seats.extend(block(1.0, 12.0, 0.0));
    file.seats.extend(block(8.0, -12.0, -3.0));
}

/// A block of keys and one that is turned, with a case round each.
fn with_two_cases(file: &mut LayoutFile) {
    with_a_slanted_front(file);
    for seat in &mut file.seats[10..] {
        (seat.x, seat.rx) = (seat.x + 2.0, seat.rx + 2.0);
    }
    file.case = Some(CaseEntry::Made(CaseOptions {
        colour: None,
        split: true,
    }));
}

#[test]
fn a_case_with_a_slanted_front_is_drawn_as_it_is() {
    is_drawn_as_it_is(with_a_slanted_front, 1);
}

#[test]
fn the_cases_of_two_halves_are_drawn_with_the_backdrop_between_them() {
    is_drawn_as_it_is(with_two_cases, 2);
}

/// Check that a case of so many pieces, and what is open in it, has its colour wherever it is and
/// nowhere else.
fn is_drawn_as_it_is(change: Change, pieces: usize) {
    let (_folder, keyset) = split();
    let (layout, preview) = cased(&keyset, change);
    let (image, svg) = (Image::of(&preview), in_svg(&preview));
    let plans = layout.plan().unwrap();
    let ring = |ring: &[DVec2]| {
        let mut path = BezPath::new();
        for (n, at) in ring.iter().enumerate() {
            let at = Point::new(at.x, -at.y);
            if n == 0 {
                path.move_to(at);
            } else {
                path.line_to(at);
            }
        }
        path.close_path();
        path
    };
    assert_eq!(plans.len(), pieces);
    let edges: Vec<BezPath> = plans.iter().map(|plan| ring(&plan.edge())).collect();
    assert!(edges.iter().all(|edge| edge.segments().count() >= 4 * 17));
    let wells = plans.iter().flat_map(|plan| &plan.wells);
    let wells: Vec<BezPath> = wells.map(|well| ring(&well.edge)).collect();
    // The page's corner in the plate's frame, with y down: the frame is in its middle.
    let page = Vec2::from((preview.size_mm[0], preview.size_mm[1]));
    let sharp = plans.iter().flat_map(|plan| &plan.frame);
    let sharp: Vec<DVec2> = sharp.map(|corner| corner.at).collect();
    let corner = ring(&sharp).bounding_box().center() - page / 2.0;
    let feet: Vec<_> = layout.seats.iter().map(Seat::footprint).collect();
    let feet = feet
        .iter()
        .flat_map(|foot| foot.cells().collect::<Vec<_>>());
    let feet = feet.map(|cell| ring(&cell.map(|at| DVec2::new(at.x * UNIT, -at.y * UNIT))));
    let feet: Vec<BezPath> = feet.collect();

    let colour = layout.case.unwrap().colour;
    let mut found = [0; 3];
    for x in 0..page.x as usize / 2 {
        for y in 0..page.y as usize / 2 {
            let on_page = Point::new(2.0 * x as f64 + 1.0, 2.0 * y as f64 + 1.0);
            let at = on_page + corner.to_vec2();
            // The caps are painted on top, and shadows fall next to them and to the frame.
            let off = |path: &BezPath| {
                let sides = path.segments();
                let off = sides.map(|side| side.nearest(at, 1e-6).distance_sq.sqrt());
                off.fold(f64::MAX, f64::min)
            };
            let in_frame = edges.iter().any(|edge| edge.contains(at));
            let near = if in_frame { 0.5 } else { 4.0 };
            let beside_frame = edges.iter().any(|edge| off(edge) < near);
            // In a well, a shadow is dark on dark.
            let in_well = wells.iter().any(|well| well.contains(at));
            let shade = if in_well { 0.3 } else { 3.0 };
            let under_cap = |foot: &BezPath| foot.contains(at) || off(foot) < shade;
            let on_wall = wells.iter().any(|well| off(well) < 0.5);
            if beside_frame || on_wall || feet.iter().any(under_cap) {
                continue;
            }
            for shown in [image.at(on_page), svg(on_page)] {
                let is_case = delta_e2000(shown.to_lab(), colour.to_lab()) < 1.0;
                assert_eq!(is_case, in_frame && !in_well, "{at}: {shown}");
            }
            found[if in_well {
                0
            } else {
                1 + usize::from(in_frame)
            }] += 1;
        }
    }
    let [of_well, beside, of_case] = found;
    assert!(of_well > 2 && beside > 200 && of_case > 200, "{found:?}");
}

#[test]
fn the_backdrop_reaches_the_ends_of_a_page_that_is_no_whole_number_of_pixels() {
    const PX_PER_MM: f64 = 192.0 / 19.05;
    let (_folder, mut keyset) = split();
    keyset.backdrop.hex = HexColour::new(255, 255, 255);
    let layout = Layout::of(&keyset.placements[0].layout, keyset.profile).unwrap();
    let mut ends_within_a_pixel = [false; 2];
    for step in 0..12 {
        keyset.margin = 1.0 + f64::from(step) * 0.05;
        let placed = place(&keyset, &layout, None);
        let preview = draw(&keyset, &[Subject::Keyboard(&placed)])
            .unwrap()
            .remove(0);
        let [width, height] = preview.size_px.map(f64::from);
        // The last pixel is in the last row and in the last column.
        let mm = preview.size_mm[0] / width;
        let last = Point::new((width - 0.5) * mm, (height - 0.5) * mm);
        let seen = Image::of(&preview).at(last);
        assert_eq!(seen, keyset.backdrop.hex, "margin {}", keyset.margin);
        for (seen, mm) in ends_within_a_pixel.iter_mut().zip(preview.size_mm) {
            *seen |= (0.5..0.75).contains(&(mm * PX_PER_MM).fract());
        }
    }
    assert_eq!(ends_within_a_pixel, [true; 2], "no page tests this");
}

#[test]
fn an_at_sign_in_a_seats_name_stays_one() {
    let (_folder, keyset) = split();
    let layout = json!({
        "schema_version": 1, "name": "One", "case": false, "seats": [seat(0.0, "@", json!({}))],
    });
    let layout: LayoutFile = serde_json::from_value(layout).unwrap();
    let layout = Layout::new(&layout, "layout.json", keyset.profile).unwrap();
    let placed = place(&keyset, &layout, None);
    let preview = draw(&keyset, &[Subject::Keyboard(&placed)])
        .unwrap()
        .remove(0);
    let document = Document::parse(&preview.svg).unwrap();
    let mut titles = document.descendants().filter_map(|node| node.text());
    assert!(titles.any(|title| title == "@ has no cap (cherry R3 1u)"));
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
