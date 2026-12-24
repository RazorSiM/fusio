//! Layouts: seats resolved to a middle and an angle, and every problem of a file at once.

use fusio_core::colour::HexColour;
use fusio_core::layout::ExampleBoard;
use fusio_core::layout::model::{Case, Layout};
use fusio_core::mesh::export::gltf::Document;
use fusio_core::profile::{CapShape, Homing, ProfileId};
use fusio_core::schema::{self, LayoutFile};
use fusio_core::{FusioError, ValidationError};
use glam::DAffine3;
use kurbo::Point;
use serde_json::{Value, json};

fn file(seats: &Value, more: &Value) -> LayoutFile {
    let mut file = json!({"schema_version": 1, "name": "Test", "seats": seats});
    file.as_object_mut()
        .unwrap()
        .extend(more.as_object().unwrap().clone());
    let mut problems = ValidationError::new();
    schema::read(&file.to_string(), "test.json", &mut problems).unwrap_or_else(|| {
        panic!("{problems}");
    })
}

fn layout(seats: &Value, more: &Value) -> Result<Layout, ValidationError> {
    Layout::new(&file(seats, more), "test.json", ProfileId::Cherry)
}

/// The problems as `(path, code)`.
fn problems(seats: &Value, more: &Value) -> Vec<(String, String)> {
    let problems = layout(seats, more).expect_err("problems").into_iter();
    problems
        .inspect(|p| assert_eq!(p.file, "test.json"))
        .map(|p| (p.path, p.code.into_owned()))
        .collect()
}

#[test]
fn a_seat_says_which_cap_belongs_there() {
    let seats = json!([
        {"x": 0, "y": 0, "row": "R3", "accepted_legends": ["F"]},
        {"x": 1, "y": 0, "row": "R4", "w": 6.25, "accepted_legends": ["Space"]},
        {"x": 7.25, "y": 0, "row": "R4", "w": 2, "shape": "plain", "accepted_legends": ["Space"]},
        {"x": 9.25, "y": 0, "row": "R3", "w": 1.75, "shape": "stepped", "accepted_legends": ["Caps Lock"]},
        {"x": 11, "y": 0, "row": "R3", "homing": "nub", "accepted_legends": ["J"]},
        {"x": 12, "y": 0, "w": 1.5, "h": 2, "row": "R3", "shape": "iso", "accepted_legends": ["Enter"]},
    ]);
    let layout = layout(&seats, &json!({})).unwrap();
    let caps: Vec<String> = layout
        .seats
        .iter()
        .map(|seat| seat.cap.to_string())
        .collect();
    assert_eq!(
        caps,
        [
            "cherry R3 1u",
            "cherry R4 6.25u convex",
            "cherry R4 2u",
            "cherry R3 1.75u stepped",
            "cherry R3 1u nub",
            "cherry R3 1.5x2u iso",
        ]
    );
    assert_eq!(layout.typing_angle_deg.to_bits(), 6.0_f64.to_bits());
    assert_eq!(layout.seats[5].path().to_string(), "seats[5]");

    // What the file does not say about homing is up to the kit.
    let plain = schema::LegendOptions::default();
    let kana: schema::LegendOptions =
        serde_json::from_value(json!({"script": "hiragana"})).unwrap();
    let homing = |seat: usize, options| layout.seats[seat].cap_from(options).homing();
    assert_eq!(homing(0, &plain), Some(Homing::Bar));
    assert_eq!(homing(0, &kana), Some(Homing::Scoop));
    assert_eq!(homing(4, &kana), Some(Homing::Nub));
    assert_eq!(homing(3, &plain), None);
}

#[test]
fn seats_without_a_name_have_that_of_their_legend() {
    let seats = json!([
        {"x": 0, "y": 0, "row": "R4", "accepted_legends": ["Shift"]},
        {"x": 1, "y": 0, "row": "R4", "accepted_legends": ["Shift"]},
        {"x": 2, "y": 0, "row": "R4", "accepted_legends": ["Shift"], "id": "Shift.2"},
        {"x": 3, "y": 0, "row": "R4", "accepted_legends": ["Win", "Super"], "id": "thumb"},
    ]);
    let layout = layout(&seats, &json!({})).unwrap();
    let ids: Vec<&str> = layout.seats.iter().map(|seat| seat.id.as_str()).collect();
    assert_eq!(ids, ["Shift", "Shift.3", "Shift.2", "thumb"]);
}

#[test]
fn a_seat_that_turns_about_a_pivot_turns_about_its_middle() {
    // A quarter turn clockwise about (2, 1) takes what is right of the pivot below it.
    let seats = json!([
        {"x": 3, "y": 1, "w": 2, "row": "R4", "accepted_legends": ["Space"],
         "rotation_deg": 90, "rx": 2, "ry": 1},
        {"x": 0, "y": 0, "row": "R4", "accepted_legends": ["A"], "rotation_deg": 45, "rx": 0.5, "ry": 0.5},
    ]);
    let layout = layout(&seats, &json!({})).unwrap();
    let near = |a: Point, b: (f64, f64)| assert!(a.distance(b.into()) < 1e-12, "{a:?} {b:?}");
    let [space, a] = &layout.seats[..] else {
        panic!("two seats")
    };
    near(space.rect.center(), (1.5, 3.0));
    assert!((space.rect.width() - 2.0).abs() < 1e-12);
    let bounds = space.footprint().bounds();
    near(bounds.origin(), (1.0, 2.0));
    near((bounds.x1, bounds.y1).into(), (2.0, 4.0));
    near(a.rect.center(), (0.5, 0.5));
}

#[test]
fn every_problem_comes_at_once() {
    let seat = |x: f64, more: Value| {
        let mut seat = json!({"x": x, "y": 0, "row": "R3", "accepted_legends": ["A"]});
        seat.as_object_mut()
            .unwrap()
            .extend(more.as_object().unwrap().clone());
        seat
    };
    let seats = json!([
        seat(0.0, json!({"id": "one"})),
        seat(0.5, json!({"id": "one"})),
        seat(0.25, json!({"rotation_deg": 400})),
        seat(3.0, json!({"w": 0.5})),
        seat(5.0, json!({"w": 2, "h": 2, "shape": "iso"})),
        seat(8.0, json!({"w": 1.5, "h": 2, "shape": "iso", "row": "R2"})),
        seat(
            10.0,
            json!({"w": 1.75, "shape": "stepped", "homing": "bar"})
        ),
        seat(13.0, json!({"w": 2, "h": 2, "shape": "convex"})),
    ]);
    let found = problems(&seats, &json!({"typing_angle_deg": 60}));
    let found: Vec<(&str, &str)> = found.iter().map(|(p, c)| (&**p, &**c)).collect();
    assert_eq!(
        found,
        [
            ("typing_angle_deg", "angle-out-of-range"),
            ("seats[1].id", "duplicate-seat"),
            ("seats[2].rotation_deg", "angle-out-of-range"),
            ("seats[3]", "cap-size-not-allowed"),
            ("seats[4]", "cap-size-not-allowed"),
            ("seats[5].row", "wrong-cap-row"),
            ("seats[6].homing", "homing-not-allowed"),
            ("seats[7]", "cap-size-not-allowed"),
            ("seats[1]", "overlapping-seats"),
            ("seats[2]", "overlapping-seats"),
        ]
    );
    let messages = layout(&seats, &json!({})).unwrap_err().to_string();
    assert!(
        messages.contains("'A' lies on 'one' (seats[0]) and 1 more"),
        "{messages}"
    );
    assert_eq!(
        problems(&json!([]), &json!({})),
        [("seats".to_owned(), "empty-list".to_owned())]
    );
}

#[test]
fn an_l_shaped_enter_leaves_room_beside_its_foot() {
    let seats = json!([
        {"x": 0, "y": 1, "row": "R3", "accepted_legends": ["ISO #"], "w": 0.75},
        {"x": 0.5, "y": 0, "w": 1.5, "h": 2, "row": "R3", "shape": "iso", "accepted_legends": ["Enter"]},
    ]);
    assert_eq!(layout(&seats, &json!({})).unwrap().seats.len(), 2);
}

/// The colour that a case has if nobody says another.
const USUAL: HexColour = HexColour::new(0xCF, 0xCA, 0xC0);
const DARK: HexColour = HexColour::new(0x30, 0x34, 0x3A);

/// Two keys side by side.
fn two() -> Value {
    json!([
        {"x": 0, "y": 0, "row": "R3", "accepted_legends": ["A"]},
        {"x": 1, "y": 0, "row": "R3", "accepted_legends": ["B"]},
    ])
}

/// The case of a layout with two keys and these fields.
fn case(more: &Value) -> Option<Case> {
    layout(&two(), more).unwrap().case
}

fn made(colour: HexColour, asked_for: bool) -> Case {
    Case {
        colour,
        asked_for,
        split: false,
    }
}

#[test]
fn a_layout_that_says_nothing_has_a_case_in_the_usual_colour() {
    assert_eq!(case(&json!({})), Some(made(USUAL, false)));
}

#[test]
fn a_layout_can_want_no_case() {
    let more = json!({"case": false});
    assert_eq!(case(&more), None);
    let layout = layout(&two(), &more).unwrap();
    assert!(layout.body().is_none() && layout.plan().is_none());
}

#[test]
fn a_layout_can_ask_for_a_case_and_its_colour() {
    assert_eq!(case(&json!({"case": true})), Some(made(USUAL, true)));
    assert_eq!(case(&json!({"case": {}})), Some(made(USUAL, true)));
    let more = json!({"case": {"colour": "#30343a"}});
    assert_eq!(case(&more), Some(made(DARK, true)));
}

#[test]
fn an_older_file_with_the_case_of_the_example_has_one_round_its_own_keys() {
    let more = json!({"case": "hhkb-7u"});
    assert_eq!(case(&more), Some(made(USUAL, true)));
    let [old, new] = [more, json!({})].map(|more| {
        let body = layout(&two(), &more).unwrap().body();
        body.unwrap().mesh().clone()
    });
    assert_eq!(old, new);
}

#[test]
fn a_body_has_the_colour_of_the_case() {
    for (more, colour) in [
        (json!({}), USUAL),
        (json!({"case": {"colour": "#30343A"}}), DARK),
    ] {
        let layout = layout(&two(), &more).unwrap();
        let mut document = Document::default();
        let body = layout.body().unwrap();
        body.add_to(&mut document, "case", DAffine3::IDENTITY);
        let file = document.finish();
        let length = u32::from_le_bytes(file[12..16].try_into().unwrap()) as usize;
        let json: Value = serde_json::from_slice(&file[20..20 + length]).unwrap();
        let own = &json["materials"][0]["pbrMetallicRoughness"]["baseColorFactor"];
        let [red, green, blue] = colour.to_linear();
        assert_eq!(*own, json!([red, green, blue, 1.0]));
        assert_eq!(layout.plan().unwrap().len(), 1);
    }
}

/// What a file can say to ask for a case.
fn asking() -> [Value; 3] {
    [json!(true), json!({"colour": "#30343A"}), json!("hhkb-7u")]
}

#[test]
fn a_case_that_is_asked_for_leans_no_further_than_one_can() {
    for angle in [-3.0, 15.5, 30.0] {
        assert_eq!(case(&json!({"typing_angle_deg": angle})), None);
        let none = json!({"typing_angle_deg": angle, "case": false});
        assert_eq!(case(&none), None);
        for asked in asking() {
            let more = json!({"typing_angle_deg": angle, "case": asked});
            let expected = ("typing_angle_deg".to_owned(), "wrong-case-angle".to_owned());
            assert_eq!(problems(&two(), &more), [expected], "{more}");
        }
    }
    for angle in [0.0, 15.0] {
        assert!(case(&json!({"typing_angle_deg": angle})).is_some());
        for asked in asking() {
            let more = json!({"typing_angle_deg": angle, "case": asked});
            assert!(case(&more).is_some(), "{more}");
        }
    }
    // No keyboard leans that far, whatever its case, so that is said once.
    let more = json!({"typing_angle_deg": 90, "case": true});
    let expected = (
        "typing_angle_deg".to_owned(),
        "angle-out-of-range".to_owned(),
    );
    assert_eq!(problems(&two(), &more), [expected]);
    let more = json!({"typing_angle_deg": 20, "case": true});
    let message = layout(&two(), &more).unwrap_err().to_string();
    let words = "from 0 to 15 degrees, not by 20";
    assert!(message.contains(words), "{message}");
}

/// Two keys with so many units between them.
fn far(gap: f64) -> Value {
    let key = |x: f64| json!({"x": x, "y": 0, "row": "R3", "accepted_legends": ["A"]});
    json!([key(0.0), key(1.0 + gap)])
}

#[test]
fn each_half_of_a_split_can_have_a_case() {
    let split = json!({"case": {"split": true}});
    let pieces = |more: &Value| layout(&far(2.0), more).unwrap().plan().unwrap().len();
    assert_eq!(pieces(&split), 2);
    assert_eq!(pieces(&json!({"case": {"split": false}})), 1);
    // Nobody gets two without asking.
    assert_eq!(pieces(&json!({})), 1);
    let dark = json!({"case": {"colour": "#30343A", "split": true}});
    let case = layout(&far(2.0), &dark).unwrap().case.unwrap();
    assert!(case.split && case.asked_for && case.colour == DARK);

    let expected = [("case.split".to_owned(), "halves-too-close".to_owned())];
    assert_eq!(problems(&far(0.5), &split), expected);
    // Two sides that are each 8.3 mm from the keys, and 2 mm: 0.98 units.
    let message = layout(&far(0.5), &split).unwrap_err().to_string();
    assert!(message.contains("by another 0.48u"), "{message}");
    assert!(layout(&far(0.98), &split).is_ok());
    let one = json!([{"x": 0, "y": 0, "row": "R3", "accepted_legends": ["A"]}]);
    assert_eq!(problems(&one, &split), expected);
    // It also leans too far, and both are said at once.
    let steep = json!({"typing_angle_deg": 20, "case": {"split": true}});
    let leans = ("typing_angle_deg".to_owned(), "wrong-case-angle".to_owned());
    let [too_close] = expected;
    assert_eq!(problems(&far(0.5), &steep), [leans, too_close]);
}

#[test]
fn turned_keys_have_a_case_like_any_others() {
    let seats = [0.0, 12.0, -30.0].iter().enumerate().map(|(n, degrees)| {
        json!({"x": 2 * n, "y": 0, "row": "R3", "accepted_legends": ["A"],
            "rotation_deg": degrees, "rx": 2 * n, "ry": 0})
    });
    let seats = Value::Array(seats.collect());
    assert!(layout(&seats, &json!({})).unwrap().case.is_some());
    for asked in asking() {
        let layout = layout(&seats, &json!({"case": asked})).unwrap();
        assert!(layout.case.is_some() && layout.body().is_some(), "{asked}");
    }
}

#[test]
fn the_example_is_the_board_its_kit_is_made_for() {
    let layout = Layout::load(&"example:hhkb-7u".parse().unwrap(), ProfileId::Cherry).unwrap();
    assert_eq!(layout.seats.len(), 60);
    // It says nothing about its case, as no layout has to.
    assert_eq!(ExampleBoard::Hhkb7u.layout().case, None);
    assert_eq!(layout.case, Some(made(USUAL, false)));
    let bounds = layout.bounds();
    assert_eq!(
        (bounds.x0, bounds.y0, bounds.x1, bounds.y1),
        (0.0, 0.0, 15.0, 5.0)
    );
    let space = layout
        .seats
        .iter()
        .find(|seat| seat.legend() == "Space")
        .unwrap();
    assert_eq!(
        (space.cap.width(), space.cap.shape()),
        (7.0, CapShape::Convex)
    );
    let win = layout
        .seats
        .iter()
        .filter(|seat| seat.legends == ["Win", "Super"]);
    assert_eq!(win.count(), 2);
}

#[test]
fn a_file_that_cannot_be_read_is_a_problem_of_the_input() {
    let folder = tempfile::tempdir().unwrap();
    let code = |name: &str, bytes: Option<&[u8]>| {
        let path = folder.path().join(name);
        if let Some(bytes) = bytes {
            std::fs::write(&path, bytes).unwrap();
        }
        let named = path.display().to_string();
        let error = Layout::load(&named.parse().unwrap(), ProfileId::Cherry).unwrap_err();
        let FusioError::Validation(problems) = error else {
            panic!("{error}")
        };
        assert!(problems.diagnostics.iter().all(|p| p.file == named));
        problems.diagnostics[0].code.clone()
    };
    assert_eq!(code("none.json", None), "missing-file");
    assert_eq!(code("bytes.json", Some(b"\xff\xfe")), "not-json");
    assert_eq!(
        code("empty.json", Some(b"{\"schema_version\": 1}")),
        "missing-field"
    );
}
