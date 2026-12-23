//! `fusio cap inspect` reports the library's numbers.

use std::process::{Command, Output};

use fusio_core::mesh::{self, Detail};
use fusio_core::profile::spec::CapSpec;
use serde_json::{Value, json};

fn inspect(spec: &str, more: &[&str]) -> Output {
    let out = Command::new(env!("CARGO_BIN_EXE_fusio"))
        .args(["cap", "inspect", spec])
        .args(more)
        .output()
        .expect("fusio runs");
    assert_eq!(out.status.code(), Some(0), "{spec}");
    assert!(out.stderr.is_empty(), "{spec}");
    out
}

#[test]
fn its_numbers_are_the_librarys() {
    for (spec, footprint, features) in [
        ("cherry R3 1u", [18.1, 18.1], json!(["plain", null, false])),
        (
            "cherry R3 1.25u bar window",
            [22.8625, 18.1],
            json!(["plain", "bar", true]),
        ),
        (
            "cherry R3 1.5x2u iso",
            [27.625, 37.15],
            json!(["iso", null, false]),
        ),
        (
            "cherry R1 1u releg",
            [18.1, 18.1],
            json!(["releg", null, false]),
        ),
    ] {
        let out = inspect(spec, &["--json"]);
        let report: Value = serde_json::from_slice(&out.stdout).unwrap();
        let cap: CapSpec = spec.parse().unwrap();
        let [normal, fine] = [Detail::Normal, Detail::Fine]
            .map(|detail| mesh::build(&cap.resolve(), detail).unwrap());
        let [min, max] = fine.bounds();
        let top = cap.top_rect();
        let mark = cap.homing_mark();
        let counts = [(1, normal), (2, fine)].map(|(detail, mesh)| {
            json!({
                "detail": detail,
                "vertices": mesh.positions.len(),
                "faces": mesh.faces.len(),
                "triangles": mesh.triangles().len(),
            })
        });

        let size = report["footprint_mm"].as_array().unwrap();
        for (size, expected) in size.iter().zip(footprint) {
            let off = size.as_f64().unwrap() - expected;
            assert!(off.abs() < 1e-9, "{spec}: {size} is not {expected}");
        }
        assert_eq!(
            report,
            json!({
                "cap": spec,
                "shape": features[0],
                "homing": features[1],
                "window": features[2],
                "footprint_mm": size,
                "height_mm": max.z - min.z,
                "bounds_mm": { "min": min.to_array(), "max": max.to_array() },
                "top_rect_mm": [top.x0, top.y0, top.x1, top.y1],
                "homing_mark_mm": mark.map(|r| [r.x0, r.y0, r.x1, r.y1]),
                "meshes": counts,
            }),
            "{spec}"
        );
    }
}

#[test]
fn people_get_a_table() {
    let out = inspect("che r3 1U BAR", &[]);
    let text = String::from_utf8(out.stdout).unwrap();
    let lines: Vec<_> = text.lines().collect();
    assert_eq!(lines[0], "cherry R3 1u bar");
    for row in [
        "  homing       bar",
        "  footprint    18.10 x 18.10 mm",
        "  homing mark  x -1.94 to 1.94, y -4.06 to -3.38 mm",
    ] {
        assert!(lines.contains(&row), "{text}");
    }
    let plain = String::from_utf8(inspect("cherry R3 1u", &[]).stdout).unwrap();
    assert!(!plain.contains("homing mark"), "{plain}");
}
