//! 2D previews of kits: every cap in its place, in its colours, with its legend where it is printed.

use fusio_core::kit::keyset::Keyset;
use fusio_core::kit::kit::Kit;
use fusio_core::kit::templates::ProjectTemplate;
use fusio_core::preview::render2d::{Preview, Subject, draw};
use fusio_core::profile::ProfileId;
use kurbo::{Point, Vec2};
use serde_json::{Value, json};

use keyset_project::{keyset, kit, project};
use preview_page::{Cap, Image, UNIT, check_colours, check_places, keys, parsed};

#[expect(dead_code, reason = "it has projects for other tests too")]
mod keyset_project;
mod preview_page;

fn template(template: ProjectTemplate) -> Keyset {
    let folder = tempfile::tempdir().unwrap();
    for (file, text) in template.files("Test", ProfileId::default()).unwrap() {
        fusio_core::files::save(&folder.path().join(file), text.as_bytes()).unwrap();
    }
    Keyset::load(folder.path()).unwrap()
}

/// One kit with each odd cap once, in a row, and some of them turned.
fn odd_caps() -> Keyset {
    let caps = [
        json!({"legend": "Caps Lock", "row": "R3", "w": 1.75, "shape": "stepped"}),
        json!({"legend": "Caps Lock", "row": "R3", "w": 1.75, "shape": "stepped", "window": true, "style": "mod"}),
        json!({"legend": "Enter", "row": "R3", "w": 1.5, "h": 2, "shape": "iso"}),
        json!({"legend": "Enter", "row": "R2", "w": 2.25, "h": 2, "shape": "big-enter", "style": "mod"}),
        json!({"legend": "Esc", "row": "R1", "shape": "releg"}),
        json!({"legend": "Space", "row": "R4", "w": 6.25, "window": true}),
        json!({"legend": "F", "row": "R3", "homing": "bar"}),
        json!({"legend": "J", "row": "R3", "homing": "nub", "style": "mod"}),
        json!({"legend": "D", "row": "R3", "homing": "scoop"}),
        json!({"legend": "Num +", "row": "R3", "h": 2}),
        json!({"legend": "Q", "row": "R2", "rotation_deg": 20}),
        json!({"legend": "Shift", "row": "R4", "w": 2.25, "rotation_deg": -32.5, "style": "mod"}),
        json!({"legend": "Enter", "row": "R3", "w": 1.5, "h": 2, "shape": "iso", "rotation_deg": 90}),
        json!({"legend": "Esc", "row": "R1", "art": "fusio/pour"}),
        json!({"legend": "text:<&>", "row": "R5"}),
    ];
    let caps = caps.into_iter().enumerate().map(|(n, mut cap)| {
        cap["x"] = json!(n as f64 * 7.0);
        cap["y"] = json!((n % 3) as f64 * 0.5);
        if cap.get("style").is_none() {
            cap["style"] = json!("alpha");
        }
        cap
    });
    let caps: Value = caps.collect();
    let folder = project(&[
        ("keyset.json", keyset(json!({"backdrop": "#7FA8B8"}))),
        ("kits/base.json", kit("Odd", &caps)),
    ]);
    Keyset::load(folder.path()).unwrap()
}

fn preview(keyset: &Keyset, subject: Subject) -> Preview {
    draw(keyset, &[subject]).unwrap().remove(0)
}

/// The caps of some kits on a page that shows them with the same margin on all sides.
fn caps<'a>(kits: &[&'a Kit], page: [f64; 2]) -> Vec<Cap<'a>> {
    let boxes = kits.iter().map(|kit| kit.bounds() + kit.at.to_vec2());
    let middle = boxes.reduce(|a, b| a.union(b)).unwrap().center();
    let caps = kits.iter().flat_map(|&kit| {
        kit.keys.iter().map(move |key| {
            let at = key.rect.center() + kit.at.to_vec2() - middle;
            Cap {
                at: (at * UNIT + Vec2::from((page[0], page[1])) / 2.0).to_point(),
                turned_deg: key.rotation_deg,
                spec: key.cap,
                form: &key.form,
                inks: key.inks(),
                colour: key.style.cap.hex,
            }
        })
    });
    caps.collect()
}

fn check(keyset: &Keyset, kits: &[&Kit], preview: &Preview) {
    let caps = caps(kits, preview.size_mm);
    check_places(&caps, preview);
    check_colours(keyset, &caps, preview);
}

#[test]
fn a_kit_alone_and_the_whole_sheet() {
    let keyset = template(ProjectTemplate::Tkl);
    let [base, numpad] = &keyset.kits[..] else {
        panic!("two kits")
    };
    let subjects = [Subject::Kit(base), Subject::Kit(numpad), Subject::Sheet];
    let pictures = draw(&keyset, &subjects).unwrap();
    let names: Vec<_> = pictures.iter().map(|picture| &*picture.name).collect();
    assert_eq!(names, ["kit_base", "kit_numpad", "kits"]);
    check(&keyset, &[base], &pictures[0]);
    check(&keyset, &[numpad], &pictures[1]);
    check(&keyset, &[base, numpad], &pictures[2]);

    for preview in &pictures {
        // The page is 1:1 in millimetres.
        let size = parsed(&preview.svg).size();
        let size = [size.width(), size.height()].map(|px| f64::from(px) * 25.4 / 96.0);
        assert!((size[0] - preview.size_mm[0]).abs() < 1e-2);
        assert!((size[1] - preview.size_mm[1]).abs() < 1e-2);
    }
    // A numpad (with the extra 1u Num 0 row) is 4 by 6.25 units, and there is a margin of half a unit.
    let units = pictures[1].size_mm.map(|mm| mm / UNIT);
    assert!((units[0] - 5.0).abs() < 0.01 && (units[1] - 7.25).abs() < 0.01);
    let alone = preview(&keyset, subjects[1]);
    assert!(
        alone == pictures[1],
        "it is the same whatever else is drawn"
    );
}

#[test]
fn odd_shapes_and_turned_caps_are_where_they_belong() {
    let keyset = odd_caps();
    let preview = preview(&keyset, Subject::Kit(&keyset.kits[0]));
    check(&keyset, &[&keyset.kits[0]], &preview);

    let image = Image::of(&preview);
    let shown = keys(&preview.svg);
    let backdrop = keyset.backdrop.hex;
    // In the corner that an L leaves out, there is nothing.
    for (n, cap, notch) in [(2, "iso", (-0.72, 0.9)), (3, "big-enter", (-0.9, -0.5))] {
        assert!(shown[n].title.contains(cap));
        let at = shown[n].at + Vec2::from(notch) * UNIT;
        let off = image.difference(at, backdrop);
        assert!(off < 1.0, "{cap}: {off}");
    }
    // A stepped cap has its ledge on the right, lower and so in the raised part's shadow.
    let wall = image.at(shown[0].at + Vec2::new(4.6, 0.0)).to_lab().l;
    let ledge = image.at(shown[0].at + Vec2::new(12.0, 0.0)).to_lab().l;
    assert!(
        wall < ledge - 5.0,
        "{wall} on the wall, {ledge} on the ledge"
    );
}

#[test]
fn walls_are_lit_from_the_back_left_however_a_cap_is_turned() {
    let side = |turned: f64| {
        let caps = json!([{"x": 0, "y": 0, "row": "R3", "legend": "A", "style": "alpha",
            "rotation_deg": turned}]);
        let folder = project(&[
            ("keyset.json", keyset(json!({}))),
            ("kits/base.json", kit("One", &caps)),
        ]);
        let keyset = Keyset::load(folder.path()).unwrap();
        let preview = preview(&keyset, Subject::Sheet);
        let (image, at) = (Image::of(&preview), keys(&preview.svg)[0].at);
        move |x: f64, y: f64| image.at(Point::new(at.x + x, at.y + y)).to_lab().l
    };
    // The left, the right and the front wall; a cap turned by a quarter shows others there.
    let (straight, turned) = (side(0.0), side(90.0));
    let [left, right, front] = [(-7.6, 0.0), (7.6, 0.0), (0.0, 7.8)].map(|(x, y)| straight(x, y));
    assert!(left > right && right > front, "{left} {right} {front}");
    // Its front is now on the left, in the light.
    assert!((turned(-7.6, 0.0) - left).abs() < 4.0);
    assert!(turned(8.9, 0.0) < straight(0.0, -8.9) - 8.0);
}

#[test]
fn edges_and_tops_have_no_steps() {
    let caps = json!([{"x": 0, "y": 0, "row": "R3", "legend": "Space", "style": "alpha"}]);
    let folder = project(&[
        ("keyset.json", keyset(json!({}))),
        ("kits/base.json", kit("One", &caps)),
    ]);
    let keyset = Keyset::load(folder.path()).unwrap();
    let preview = preview(&keyset, Subject::Sheet);
    let (image, middle) = (Image::of(&preview), keys(&preview.svg)[0].at);
    let line = |from: Vec2, to: Vec2, steps: u32| -> Vec<i32> {
        let places = (0..=steps).map(|i| from.lerp(to, f64::from(i) / f64::from(steps)));
        let colours = places.map(|place| image.at(middle + place).to_bytes());
        colours.map(|[_, green, _]| i32::from(green)).collect()
    };
    let changes = |shades: &[i32]| -> Vec<i32> {
        let pairs = shades.windows(2);
        pairs.map(|pair| (pair[0] - pair[1]).abs()).collect()
    };
    let span = |shades: &[i32]| shades.iter().max().unwrap() - shades.iter().min().unwrap();

    // From the top over the rounded edge to the wall, about a pixel at a time: the shade changes
    // little by little. The three ways begin where the corner at the front right turns round.
    let corner = Vec2::new(4.0, 3.7);
    for angle in [0.0_f64, 45.0, 90.0] {
        let out = Vec2::from_angle(angle.to_radians());
        let shades = line(corner + out, corner + out * 3.0, 20);
        let most = changes(&shades).into_iter().max().unwrap();
        assert!(span(&shades) > 40, "{angle}: {shades:?}");
        assert!(most * 2 < span(&shades), "{angle}: {shades:?}");
    }

    // Across the hollow top there are few shades. Each fades into the next one, where a plain
    // gradient has an edge between two bands.
    let shades = line(Vec2::new(-4.0, 3.0), Vec2::new(4.0, 3.0), 80);
    let times = changes(&shades)
        .iter()
        .filter(|change| **change == 1)
        .count();
    assert!(times > 3 * span(&shades) as usize, "{shades:?}");
}

#[test]
fn a_page_stands_alone_and_draws_what_repeats_once() {
    let keyset = template(ProjectTemplate::Tkl);
    let sheet = preview(&keyset, Subject::Sheet);
    let document = roxmltree::Document::parse(&sheet.svg).unwrap();
    for node in document.descendants().filter(roxmltree::Node::is_element) {
        let name = node.tag_name().name();
        assert!(
            !["text", "image", "style", "font"].contains(&name),
            "{name}"
        );
        for attribute in node.attributes() {
            let (name, value) = (attribute.name(), attribute.value());
            assert!(name != "href" || value.starts_with('#'), "{value}");
            assert!(
                !value.contains("url(") || value.starts_with("url(#"),
                "{value}"
            );
        }
    }
    // 146 caps (Base 126 + Numpad 20), and what is drawn of them.
    let symbols = |what: &str| {
        let ids = document
            .descendants()
            .filter_map(|node| node.attribute("id"));
        ids.filter(|id| id.starts_with(what) && !id.contains("-g"))
            .count()
    };
    assert_eq!(keys(&sheet.svg).len(), 146);
    assert!(symbols("cherry") < 40, "{}", symbols("cherry"));
    assert!(symbols("shadow") < 20, "{}", symbols("shadow"));
    assert!(symbols("legend") < 146, "{}", symbols("legend"));
    assert!(sheet.svg.len() < 750_000, "{}", sheet.svg.len());
}

#[test]
fn the_same_keyset_gives_the_same_bytes() {
    let keyset = odd_caps();
    let [first, second] = [(), ()].map(|()| preview(&keyset, Subject::Sheet));
    assert!(first == second, "they differ");
}

#[test]
fn a_sheet_larger_than_a_picture_can_be_is_drawn_smaller() {
    let caps = |x: f64| {
        json!([{"x": x, "y": 0, "row": "R3", "legend": "A", "style": "alpha"},
        {"x": x + 60.0, "y": 0, "row": "R3", "legend": "B", "style": "mod"}])
    };
    let folder = project(&[
        ("keyset.json", keyset(json!({"margin": 0}))),
        ("kits/base.json", kit("Wide", &caps(-3.0))),
    ]);
    let keyset = Keyset::load(folder.path()).unwrap();
    let preview = preview(&keyset, Subject::Sheet);
    assert_eq!(preview.size_px[0], 8192);
    check(&keyset, &[&keyset.kits[0]], &preview);
}
