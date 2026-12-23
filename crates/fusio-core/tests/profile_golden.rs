//! Every catalogue cap's resolved parameters against golden values.
//!
//! `golden/profile_cherry.json` holds one cap per line, keyed by its canonical name. Corners are
//! listed counter-clockwise from the back right, bows front then back, and a dish as `along`,
//! `across` and `twist` in its frame.

use std::collections::BTreeSet;
use std::fmt::Write as _;

use fusio_core::profile::ProfileId;
use fusio_core::profile::params::{
    Axis, Bevel, Bow, Corners, Dish, Edges, Loft, Op, Part, PolyOutline, RectOutline, ResolvedCap,
    Solid,
};
use fusio_core::profile::spec::catalogue;
use glam::DVec2;
use serde_json::{Map, Value, json};

/// Millimetres (and their ratios).
const TOLERANCE: f64 = 1e-6;

/// The printed top is a closed form of a surface's box: a bow of the relegendable cap's top edge
/// reaches 1.8 microns past it, everything else stays within 0.3.
const TOP_RECT_TOLERANCE: f64 = 2e-3;

fn golden() -> Map<String, Value> {
    serde_json::from_str(include_str!("golden/profile_cherry.json")).unwrap()
}

fn corners<T: Copy>(c: &Corners<T>) -> [T; 4] {
    [c.back_right, c.back_left, c.front_left, c.front_right]
}

fn radii(c: &Corners<DVec2>) -> Value {
    json!(corners(c).map(|r| r.to_array()))
}

fn bows(bow: &Edges<Bow>) -> Value {
    json!([bow.front, bow.back])
}

fn rect_outline(o: &RectOutline) -> Value {
    let s = &o.sides;
    json!({"x": [s.left, s.right], "y": [s.front, s.back], "corners": radii(&o.corners),
           "bows": bows(&o.bow)})
}

fn poly_outline(o: &PolyOutline) -> Value {
    json!(o.map(|v| json!({"at": v.at.to_array(), "radii": v.radii.to_array(), "bow": v.bow})))
}

fn dish(d: &Dish) -> Value {
    json!({"centre": d.frame.centre.to_array(), "half": d.frame.half, "along": d.along,
           "across": d.across, "twist": d.twist})
}

fn loft<O>(cap: &Loft<O>, outline: impl Fn(&O) -> Value) -> Value {
    let Bevel { wall, dish: top } = cap.bevel;
    json!({"foot": outline(&cap.foot), "top": outline(&cap.top), "dish": dish(&cap.dish),
           "bevel": [wall, top], "foot_bevel": cap.foot_bevel, "lift": cap.lift})
}

fn part(part: &Part) -> Value {
    let (kind, solid) = match &part.solid {
        Solid::Cap(cap) => ("cap", loft(cap, rect_outline)),
        Solid::Poly(cap) => ("poly", loft(cap, poly_outline)),
        Solid::Capsule(c) => (
            "capsule",
            json!({"centre": c.centre.to_array(), "half": c.half, "radius": c.radius}),
        ),
        Solid::Prism(p) => (
            "prism",
            json!({"axis": match p.axis { Axis::Y => "y", Axis::Z => "z" }, "x": p.x, "y": p.y,
                   "z": p.z, "corners": corners(&p.corners)}),
        ),
        Solid::Tree(parts) => ("tree", parts_of(parts)),
    };
    let op = match part.op {
        Op::Union => "union",
        Op::Difference => "difference",
        Op::Intersect => "intersect",
    };
    json!({"op": op, kind: solid})
}

fn parts_of(parts: &[Part]) -> Value {
    parts.iter().map(part).collect()
}

fn as_json(cap: &ResolvedCap) -> Value {
    json!({"body": parts_of(&cap.body), "clear": parts_of(&cap.clear), "legend": cap.legend})
}

/// Every field where the two differ, as a line that names it.
fn compare(path: &str, want: &Value, got: &Value, differences: &mut Vec<String>) {
    match (want, got) {
        (Value::Object(w), Value::Object(g)) => {
            for key in w.keys().chain(g.keys()).collect::<BTreeSet<_>>() {
                let field = format!("{path}.{key}");
                let none = Value::Null;
                let (w, g) = (w.get(key).unwrap_or(&none), g.get(key).unwrap_or(&none));
                compare(&field, w, g, differences);
            }
        }
        (Value::Array(w), Value::Array(g)) if w.len() == g.len() => {
            for (i, (w, g)) in w.iter().zip(g).enumerate() {
                compare(&format!("{path}[{i}]"), w, g, differences);
            }
        }
        (Value::Number(w), Value::Number(g)) => {
            let off = g.as_f64().unwrap() - w.as_f64().unwrap();
            if off.abs() > TOLERANCE {
                differences.push(format!("{path}: want {w}, got {g} (off by {off:.2e})"));
            }
        }
        _ if want == got => {}
        _ => differences.push(format!("{path}: want {want}, got {got}")),
    }
}

#[test]
fn every_catalogue_cap_resolves_to_its_golden_values() {
    let mut golden = golden();
    let mut report = String::new();
    for spec in catalogue(ProfileId::Cherry) {
        let name = spec.to_string();
        let mut want = golden.remove(&name).expect("a golden entry for every cap");
        want.as_object_mut().unwrap().remove("top_rect");
        let mut differences = Vec::new();
        compare("", &want, &as_json(&spec.resolve()), &mut differences);
        for line in differences {
            writeln!(report, "{name}: {line}").unwrap();
        }
    }
    assert!(report.is_empty(), "{report}");
    assert!(
        golden.is_empty(),
        "not in the catalogue: {:?}",
        golden.keys()
    );
}

#[test]
fn every_catalogue_cap_has_its_golden_printed_top() {
    let golden = golden();
    for spec in catalogue(ProfileId::Cherry) {
        let name = spec.to_string();
        let r = spec.top_rect();
        let got = [r.x0, r.y0, r.x1, r.y1];
        let want: [f64; 4] = serde_json::from_value(golden[&name]["top_rect"].clone()).unwrap();
        let near = |(g, w): (f64, f64)| (g - w).abs() < TOP_RECT_TOLERANCE;
        assert!(
            got.into_iter().zip(want).all(near),
            "{name}: want {want:?}, got {got:?}"
        );
    }
}
