//! The body of the example board against golden values, corner by corner.
//!
//! `golden/body_hhkb.tsv` has a line for each corner of its faces: where it is in the plate's
//! frame, in millimetres, and the normal of the surface there. Corners of several faces that agree
//! in both are one line. The level top is left out, as one way to cut it into faces is as good as
//! another.

use std::collections::BTreeSet;

use fusio_core::layout::model::Layout;
use fusio_core::mesh::CapMesh;
use fusio_core::profile::ProfileId;
use glam::DVec3;

/// How many steps a millimetre has, and the length of a normal. Numbers are rounded to them before
/// they are sorted. Otherwise two that differ by nothing but noise could swap places.
const STEPS: f64 = 1e6;

/// How many steps a number may be off.
const TOLERANCE: i64 = 2;

/// A corner's place and normal, in steps.
type Corner = [i64; 6];

/// Every corner but those of the level top, sorted: the order that a mesh has them in is nobody's
/// business.
fn corners(mesh: &CapMesh) -> BTreeSet<Corner> {
    let [_, highest] = mesh.bounds();
    let is_top = |at: DVec3, normal: DVec3| at.z > highest.z - 1e-9 && normal == DVec3::Z;
    let faces = mesh.faces.iter().map(|face| {
        let corners = mesh.corners_of(face).iter();
        corners.map(|corner| (mesh.positions[corner.vertex as usize], corner.normal))
    });
    faces
        .filter(|corners| !corners.clone().all(|(at, normal)| is_top(at, normal)))
        .flatten()
        .map(|(at, normal)| {
            let [x, y, z] = at.to_array();
            let [nx, ny, nz] = normal.to_array();
            [x, y, z, nx, ny, nz].map(|number| (number * STEPS).round() as i64)
        })
        .collect()
}

fn golden() -> Vec<Corner> {
    let lines = include_str!("golden/body_hhkb.tsv").lines().skip(1);
    let corner = |line: &str| {
        let numbers: Vec<_> = line
            .split('\t')
            .map(|number| (number.parse::<f64>().unwrap() * STEPS).round() as i64)
            .collect();
        numbers.try_into().unwrap()
    };
    lines.map(corner).collect()
}

#[test]
fn every_corner_of_the_example_board_is_where_it_was() {
    let example = "example:hhkb-7u".parse().unwrap();
    let layout = Layout::load(&example, ProfileId::Cherry).unwrap();
    let body = layout.body().unwrap();
    let got = corners(body.mesh());
    let want = golden();
    assert_eq!(got.len(), want.len());
    for (got, want) in got.iter().zip(&want) {
        let near = got
            .iter()
            .zip(want)
            .all(|(g, w)| (g - w).abs() <= TOLERANCE);
        assert!(near, "want {want:?}, got {got:?}");
    }
}
