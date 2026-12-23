//! Layouts: seats resolved to a middle and an angle, and every problem of a file at once.

use fusio_core::layout::ExampleBoard;
use fusio_core::layout::model::Layout;
use fusio_core::profile::{CapShape, Homing, ProfileId};
use fusio_core::schema::{self, LayoutFile};
use fusio_core::{FusioError, ValidationError};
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

#[test]
fn the_seats_over_a_case_are_that_boards() {
    let mut board = ExampleBoard::Hhkb7u.layout();
    board.name = "Mine".to_owned();
    // Other legends, and not all of the seats, are fine.
    board.seats[0].accepted_legends = vec!["Tab".to_owned()];
    board.seats.pop();
    assert!(Layout::new(&board, "mine.json", ProfileId::Cherry).is_ok());
    for seat in &mut board.seats {
        seat.x += 0.25;
    }
    let problems = Layout::new(&board, "mine.json", ProfileId::Cherry).unwrap_err();
    assert_eq!(problems.len(), 1, "{problems}");
    let problem = &problems.diagnostics[0];
    assert_eq!((&*problem.path, &*problem.code), ("case", "seats-off-case"));
    assert!(problem.message.contains("seats[0]"), "{problem}");
}

#[test]
fn a_case_stands_at_its_own_angle_only() {
    let mut board = ExampleBoard::Hhkb7u.layout();
    board.typing_angle_deg += 1.5;
    let problems = Layout::new(&board, "mine.json", ProfileId::Cherry).unwrap_err();
    let found: Vec<_> = problems
        .diagnostics
        .iter()
        .map(|p| (&*p.path, &*p.code))
        .collect();
    assert_eq!(found, [("typing_angle_deg", "wrong-case-angle")]);
    board.case = None;
    assert!(Layout::new(&board, "mine.json", ProfileId::Cherry).is_ok());
}

#[test]
fn the_example_is_the_board_its_kit_is_made_for() {
    let layout = Layout::load(&"example:hhkb-7u".parse().unwrap(), ProfileId::Cherry).unwrap();
    assert_eq!(layout.seats.len(), 60);
    assert_eq!(layout.case, Some(ExampleBoard::Hhkb7u));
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
