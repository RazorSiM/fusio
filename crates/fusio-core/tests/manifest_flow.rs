//! Metallic caps have marks where the melt met: behind their legends and at the foot of the front
//! wall, the same in every export.

use fusio_core::kit::keyset::Keyset;
use fusio_core::manifest::{Export, Target, Underside};
use fusio_core::profile::spec::CapSpec;
use fusio_core::schema::{CapInstance, FlowMarks};
use kurbo::Rect;
use serde_json::{Value, json};

#[expect(dead_code, reason = "shared with tests of broken projects")]
mod keyset_project;

use keyset_project::{key_with, keyset, kit, project};

/// Styles of metallic plastic, one with each process.
fn styles() -> Value {
    json!({
        "alpha": {"cap": "Chalk", "legend": "Slate"},
        "metal": {"cap": "Rust", "legend": "Slate"},
        "printed": {"cap": "Rust", "legend": "Slate", "process": {"legend": "uv-print"}},
    })
}

fn caps(keys: &Value) -> Vec<CapInstance> {
    let folder = project(&[
        ("keyset.json", keyset(json!({"styles": styles()}))),
        ("kits/base.json", kit("Base", keys)),
    ]);
    let keyset = Keyset::load(folder.path()).unwrap();
    let export = Export::new(&keyset, Target::Kits, Underside::Closed, String::new());
    export.unwrap().manifest.kit_sheet.unwrap().caps
}

fn metal(legend: &str, more: &Value) -> Value {
    let mut key = key_with(legend, json!({"style": "metal"}));
    let fields = more.as_object().unwrap().clone();
    key.as_object_mut().unwrap().extend(fields);
    key
}

fn marks(cap: &CapInstance) -> &FlowMarks {
    cap.flow_marks.as_ref().unwrap()
}

/// The box round a cap's legend, in millimetres in its frame, y to the back.
fn ink(cap: &CapInstance) -> Rect {
    let top = cap.mesh.parse::<CapSpec>().unwrap().top_rect();
    let [left, front, right, back] = cap.legend_uv.unwrap().cap;
    Rect::new(
        top.x0 + left * top.width(),
        top.y0 + front * top.height(),
        top.x0 + right * top.width(),
        top.y0 + back * top.height(),
    )
}

#[test]
fn only_metallic_caps_have_marks() {
    let caps = caps(&json!([
        key_with("Q", json!({"x": 0})),
        metal("Q", &json!({"x": 1})),
        metal("Q", &json!({"x": 2, "style": "printed"})),
        metal("Blank", &json!({"x": 3})),
        metal("F1", &json!({"x": 4, "row": "R1", "shape": "releg"})),
    ]));
    assert_eq!(caps[0].flow_marks, None);
    // One behind the letter, and chance decides about a second one in its counter.
    assert!(matches!(marks(&caps[1]).lines.len(), 1 | 2));
    // Nothing parts the melt of a cap that is printed on, or that has its legend under a lid.
    for cap in &caps[2..] {
        assert_eq!(marks(cap).lines, [], "{}", cap.name);
    }
}

#[test]
fn lines_run_from_the_legend_to_the_front() {
    let legends = ["I", "O", "A", "B", "8", "%", "Enter", "Backspace"];
    let keys = legends
        .iter()
        .zip(0..)
        .map(|(legend, n)| metal(&format!("text:{legend}"), &json!({"x": 2 * n, "w": 2})));
    for cap in caps(&keys.collect()) {
        let (ink, lines) = (ink(&cap), &marks(&cap).lines);
        assert!((1..=4).contains(&lines.len()), "{}: {lines:?}", cap.name);
        assert!(lines.is_sorted_by(|a, b| a.strength >= b.strength));
        assert!(lines.iter().any(|line| line.end_y_mm.is_none()));
        for line in lines {
            let ([x, y], [_, to_y]) = (line.from_mm, line.to_mm);
            assert!((ink.x0..=ink.x1).contains(&x), "{}: {line:?}", cap.name);
            // A cell of 0.1 mm more than the ink, which has a guard round it.
            assert!((ink.y0..=ink.y1).contains(&y), "{}: {line:?}", cap.name);
            assert!(to_y < y && line.strength > 0.0 && line.strength <= 1.0);
            assert!(line.end_y_mm.is_none_or(|end| end < y && end > ink.y0));
        }
    }
}

#[test]
fn a_line_shows_in_a_letters_counter() {
    let caps = caps(&json!([
        metal("text:I", &json!({"x": 0})),
        metal("text:O", &json!({"x": 1})),
    ]));
    let begins = |cap: &CapInstance| {
        let (ink, lines) = (ink(cap), &marks(cap).lines);
        let mut through = lines.iter().filter(|line| line.end_y_mm.is_none());
        let line = through.next().unwrap();
        assert!(
            through.next().is_none(),
            "one piece of ink parts the melt once"
        );
        (line.from_mm[1] - ink.y0) / ink.height()
    };
    let (bar, ring) = (begins(&caps[0]), begins(&caps[1]));
    assert!(bar < 0.2, "behind an I, but {bar}");
    assert!(
        (0.6..0.95).contains(&ring),
        "at the back of an O's inside, but {ring}"
    );
}

#[test]
fn an_arc_stands_on_either_side_of_the_front_walls_middle() {
    let caps = caps(&json!([
        metal("Q", &json!({"x": 0})),
        metal("Blank", &json!({"x": 1, "w": 2.25})),
        metal("Enter", &json!({"x": 4, "w": 1.5, "h": 2, "shape": "iso"})),
    ]));
    // The front of an ISO Enter is its lower part, 1.25u wide and on the right.
    for (cap, middle) in caps.iter().zip([0.0, 0.0, 0.125 * 19.05]) {
        let [left, right] = marks(cap).arcs;
        assert!(left.foot_x_mm < middle && left.lean < 0.0, "{}", cap.name);
        assert!(right.foot_x_mm > middle && right.lean > 0.0, "{}", cap.name);
        for arc in [left, right] {
            assert!((arc.foot_x_mm - middle).abs() < 4.0);
            assert!((0.2..=1.0).contains(&arc.strength));
        }
    }
}

#[test]
fn chance_goes_by_a_caps_name() {
    let keys = |x: f64| json!([metal("E", &json!({"x": x})), metal("E", &json!({"x": 5}))]);
    let (here, there) = (caps(&keys(0.0)), caps(&keys(2.0)));
    assert_eq!(marks(&here[0]), marks(&there[0]));
    // `base.E` and `base.E.2` print the same, and are not the same cap.
    assert_eq!(here[0].legend_uv, here[1].legend_uv);
    assert_ne!(marks(&here[0]), marks(&here[1]));
}
