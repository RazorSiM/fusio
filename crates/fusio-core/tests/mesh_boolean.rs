//! Compound caps: their parts joined into sound solids, one per material, that look like the parts
//! they are made of.
//!
//! `golden/boolean_sizes.tsv` has the bounding box and the volume of every piece.

use std::collections::{BTreeMap, BTreeSet};

use fusio_core::mesh::quad::{self, UNPRINTED};
use fusio_core::mesh::shape::CapSurface;
use fusio_core::mesh::{CapMesh, Corner, Detail, Face, Flaw, MeshError, Slot, build, build_all};
use fusio_core::profile::ProfileId;
use fusio_core::profile::params::{Capsule, Op, Part, ResolvedCap, Solid};
use fusio_core::profile::spec::{CapSpec, catalogue};
use glam::{DVec2, DVec3, Vec3Swizzles};

/// Bounding boxes, in mm.
const NEAR: f64 = 2e-6;
const DETAILS: [Detail; 2] = [Detail::Normal, Detail::Fine];

fn resolve(name: &str) -> ResolvedCap {
    name.parse::<CapSpec>().unwrap().resolve()
}

/// The golden pieces: cap, detail and slot, then the bounding box and the volume.
fn golden() -> impl Iterator<Item = (&'static str, Detail, Slot, Vec<f64>)> {
    let table = include_str!("golden/boolean_sizes.tsv");
    table.lines().skip(1).map(|line| {
        let fields: Vec<_> = line.split('\t').collect();
        let detail = DETAILS[usize::from(fields[1] == "2")];
        let slot = [Slot::Cap, Slot::Clear][usize::from(fields[2] == "1")];
        let numbers = fields[3..].iter().map(|f| f.parse().unwrap());
        (fields[0], detail, slot, numbers.collect())
    })
}

/// The faces of one slot as a mesh of their own.
fn piece(mesh: &CapMesh, slot: Slot) -> CapMesh {
    let mut piece = CapMesh::default();
    let mut moved = BTreeMap::new();
    for face in mesh.faces.iter().filter(|f| f.slot == slot) {
        let first = piece.corners.len() as u32;
        for corner in mesh.corners_of(face) {
            let vertex = *moved.entry(corner.vertex).or_insert_with(|| {
                piece.positions.push(mesh.positions[corner.vertex as usize]);
                piece.positions.len() as u32 - 1
            });
            piece.corners.push(Corner { vertex, ..*corner });
        }
        piece.faces.push(Face { first, ..*face });
    }
    piece
}

#[test]
fn every_compound_is_a_sound_solid_of_the_golden_size_in_each_slot() {
    let mut seen = BTreeSet::new();
    for (name, detail, slot, row) in golden() {
        let resolved = resolve(name);
        let mesh = build(&resolved, detail).unwrap();
        assert_eq!(mesh.flaws(), [], "{name} {detail:?}");
        let clear = mesh.faces.iter().any(|f| f.slot == Slot::Clear);
        assert_eq!(clear, !resolved.clear.is_empty(), "{name} {detail:?}");

        let piece = piece(&mesh, slot);
        assert_eq!(piece.flaws(), [], "{name} {detail:?} {slot:?}");
        // Euler's formula: it is in one piece, without a tunnel through it.
        let edges = piece.corners.len() / 2;
        assert_eq!(
            piece.positions.len() + piece.faces.len(),
            edges + 2,
            "{name} {detail:?} {slot:?}"
        );

        let [min, max] = piece.bounds();
        let (low, high) = (DVec3::from_slice(&row), DVec3::from_slice(&row[3..]));
        assert!(
            min.abs_diff_eq(low, NEAR) && max.abs_diff_eq(high, NEAR),
            "{name} {detail:?} {slot:?}: {min} to {max} is not {low} to {high}"
        );
        let off = piece.volume() / row[6] - 1.0;
        assert!(
            off.abs() < 5e-7,
            "{name} {detail:?} {slot:?}: volume off by {off:.1e}"
        );
        seen.insert((name, detail == Detail::Fine, slot == Slot::Clear));
    }
    // Nothing of the catalogue is missing.
    for spec in catalogue(ProfileId::Cherry) {
        let resolved = spec.resolve();
        let name = spec.to_string();
        for fine in [false, true] {
            let has = |clear| seen.contains(&(name.as_str(), fine, clear));
            assert!(has(false) || resolved.body.len() == 1, "{name}");
            assert!(has(true) || resolved.clear.is_empty(), "{name}");
        }
    }
}

/// A triangle of a part, with the normals and UVs that its share of the cap should have.
struct Source([(DVec3, DVec3, DVec2); 3]);

impl Source {
    /// The shares of its corners in a point of its plane, and how far off the plane that is.
    fn shares(&self, at: DVec3) -> ([f64; 3], f64) {
        let [a, b, c] = self.0.map(|corner| corner.0);
        let across = (b - a).cross(c - a);
        let share = |from: DVec3, to: DVec3| {
            (from - at).cross(to - at).dot(across) / across.length_squared()
        };
        let off = (at - a).dot(across.normalize()).abs();
        ([share(b, c), share(c, a), share(a, b)], off)
    }

    fn contains(&self, at: DVec3) -> bool {
        let (shares, off) = self.shares(at);
        off < 1e-4 && shares.iter().all(|share| *share > -1e-3)
    }

    /// Whether a corner of the cap at this place looks as it does here.
    fn matches(&self, corner: &Corner, at: DVec3) -> bool {
        let shares = self.shares(at).0;
        let mean =
            |value: [DVec3; 3]| value[0] * shares[0] + value[1] * shares[1] + value[2] * shares[2];
        let normal = mean(self.0.map(|c| c.1)).normalize();
        let uv = mean(self.0.map(|c| c.2.extend(0.0))).xy();
        corner.normal.abs_diff_eq(normal, 1e-4) && corner.uv.abs_diff_eq(uv, 1e-4)
    }
}

/// The triangles of all the parts of a list, those of cutters turned inside out.
fn sources(cap: &ResolvedCap, parts: &[Part], cutting: bool, detail: Detail) -> Vec<Source> {
    let mut all = Vec::new();
    for part in parts {
        let cutting = cutting != (part.op == Op::Difference);
        let legend = std::ptr::eq(&raw const part.solid, cap.printed());
        let print = legend.then_some(cap.top_rect);
        let mesh = match &part.solid {
            Solid::Tree(parts) => {
                all.extend(sources(cap, parts, cutting, detail));
                continue;
            }
            Solid::Cap(params) => quad::cap(params, detail, print),
            Solid::Poly(params) => quad::poly_cap(params, detail, print),
            Solid::Capsule(params) => quad::capsule(params, detail, Some(cap.top_rect)),
            Solid::Prism(params) => quad::prism(params, detail),
        };
        let side = if cutting { -1.0 } else { 1.0 };
        all.extend(mesh.triangles().iter().map(|t| {
            Source(t.corners.map(|c| {
                let Corner { normal, uv, .. } = mesh.corners[c as usize];
                (mesh.position(c), normal * side, uv)
            }))
        }));
    }
    all
}

#[test]
fn every_face_looks_like_the_part_it_was_cut_from() {
    for name in [
        "cherry R3 1u nub",
        "cherry R3 1u bar window",
        "cherry R3 1.75u stepped window",
        "cherry R1 1u releg",
    ] {
        let cap = resolve(name);
        let mesh = build(&cap, Detail::Normal).unwrap();
        for (parts, slot) in [(&cap.body, Slot::Cap), (&cap.clear, Slot::Clear)] {
            let sources = sources(&cap, parts, false, Detail::Normal);
            for face in mesh.faces.iter().filter(|f| f.slot == slot) {
                let corners = mesh.corners_of(face);
                let at = |c: &Corner| mesh.positions[c.vertex as usize];
                let middle = corners.iter().map(at).sum::<DVec3>() / corners.len() as f64;
                let found = sources
                    .iter()
                    .filter(|s| s.contains(middle))
                    .any(|s| corners.iter().all(|c| s.matches(c, at(c))));
                assert!(found, "{name} {slot:?}: the face at {middle}");
            }
        }
    }
}

#[test]
fn legends_are_on_the_top_and_on_homing_bumps_only() {
    for (name, _, _, _) in golden().filter(|row| row.1 == Detail::Normal && row.2 == Slot::Cap) {
        let cap = resolve(name);
        let mesh = build(&cap, Detail::Normal).unwrap();
        let rect = cap.top_rect;
        let mut sides = [f64::INFINITY, f64::INFINITY, 0.0, 0.0];
        for face in &mesh.faces {
            let corners = mesh.corners_of(face);
            let printed = corners[0].uv != UNPRINTED;
            assert!(!printed || face.slot == Slot::Cap, "{name}");
            for corner in corners {
                assert_eq!(corner.uv != UNPRINTED, printed, "{name}");
                if !printed {
                    continue;
                }
                let place = DVec2::new(
                    rect.x0 + corner.uv.x * rect.width(),
                    rect.y0 + corner.uv.y * rect.height(),
                );
                let at = mesh.positions[corner.vertex as usize];
                assert!(place.abs_diff_eq(at.xy(), 1e-9), "{name}: {at}");
                let uv = corner.uv;
                sides = [
                    sides[0].min(uv.x),
                    sides[1].min(uv.y),
                    sides[2].max(uv.x),
                    sides[3].max(uv.y),
                ];
            }
        }
        // It covers the square, and the rounded edge round it.
        let [left, front, right, back] = sides;
        assert!(
            left < 0.0 && front < 0.0 && right > 1.0 && back > 1.0,
            "{name}"
        );
    }
}

/// The exact normal of a capsule at the point closest to `at`, and how far that is.
fn capsule_normal(capsule: &Capsule, at: DVec3) -> (DVec3, f64) {
    let from = at - capsule.centre;
    let out = from - DVec3::X * from.x.clamp(-capsule.half, capsule.half);
    (out.normalize(), (out.length() - capsule.radius).abs())
}

#[test]
fn normals_are_those_of_the_analytic_surface() {
    for name in [
        "cherry R3 1u bar",
        "cherry R3 1u nub",
        "cherry R3 1u scoop window",
    ] {
        let cap = resolve(name);
        let Solid::Cap(params) = cap.printed() else {
            panic!("{name} is rectangular");
        };
        let dish = CapSurface::from(&**params);
        let bump = cap.body.iter().find_map(|part| match &part.solid {
            Solid::Capsule(capsule) => Some(capsule),
            _ => None,
        });
        for (detail, most) in DETAILS.into_iter().zip([0.06_f64, 0.02]) {
            let mesh = build(&cap, detail).unwrap();
            let mut on_bump = 0;
            // Inside the printed top, away from its rounded edge.
            let inside = |c: &&Corner| {
                c.uv.cmpgt(DVec2::splat(0.1)).all() && c.uv.cmplt(DVec2::splat(0.9)).all()
            };
            for corner in mesh.corners.iter().filter(inside) {
                let at = mesh.positions[corner.vertex as usize];
                let turned = |normal: DVec3| normal.angle_between(corner.normal).to_degrees();
                let raised = bump.map(|bump| capsule_normal(bump, at));
                if raised.is_some_and(|(normal, off)| off < 0.01 && turned(normal) < 1e-4) {
                    on_bump += 1;
                    continue;
                }
                let turn = turned(dish.dish(at.xy()).normal);
                assert!(turn < most, "{name} {detail:?}: {turn} degrees at {at}");
            }
            assert_eq!(on_bump > 100, bump.is_some(), "{name}");
        }
    }
}

#[test]
fn a_bump_folds_the_top_along_its_seam_only() {
    let cap = resolve("cherry R3 1u bar");
    let mesh = build(&cap, Detail::Normal).unwrap();
    let Solid::Capsule(bar) = &cap.body[1].solid else {
        panic!("the bar is a capsule");
    };
    let mut ends: BTreeMap<u32, usize> = BTreeMap::new();
    let mut seam = 0;
    for edge in mesh.sharp_edges() {
        let [a, b] = edge.map(|v| mesh.positions[v as usize]);
        let rim = a.z == 0.0 && b.z == 0.0;
        let on_bar = |at| capsule_normal(bar, at).1 < 0.01;
        assert!(rim || (on_bar(a) && on_bar(b)), "{a} to {b}");
        seam += usize::from(!rim);
        for vertex in edge {
            *ends.entry(vertex).or_default() += 1;
        }
    }
    assert!(seam > 20);
    assert!(ends.values().all(|n| *n == 2), "the folds are closed loops");
}

#[test]
fn a_single_solid_keeps_its_quads() {
    let cap = resolve("cherry R3 1u scoop");
    let Solid::Cap(params) = &cap.body[0].solid else {
        panic!("it is rectangular");
    };
    let quads = quad::cap(params, Detail::Normal, Some(cap.top_rect));
    assert_eq!(build(&cap, Detail::Normal).unwrap(), quads);

    let cap = resolve("cherry R3 1.5x2u iso");
    let Solid::Poly(params) = &cap.body[0].solid else {
        panic!("it is an L");
    };
    let quads = quad::poly_cap(params, Detail::Normal, Some(cap.top_rect));
    assert_eq!(build(&cap, Detail::Normal).unwrap(), quads);
}

#[test]
fn a_cap_is_the_same_whenever_and_wherever_it_is_built() {
    let caps: Vec<_> = catalogue(ProfileId::Cherry)
        .iter()
        .map(CapSpec::resolve)
        .collect();
    let all = || -> Vec<CapMesh> {
        let built = build_all(&caps, Detail::Normal);
        built.into_iter().map(Result::unwrap).collect()
    };
    let together = all();
    let alone = rayon::ThreadPoolBuilder::new()
        .num_threads(1)
        .build()
        .unwrap()
        .install(all);
    for ((cap, a), b) in caps.iter().zip(&together).zip(&alone) {
        assert!(a == b && *a == build(cap, Detail::Normal).unwrap());
    }
}

#[test]
fn parts_that_do_not_join_are_an_error() {
    let window = resolve("cherry R1 1u window");
    let Solid::Tree(slot) = &window.body[1].solid else {
        panic!("a slot is where two prisms overlap");
    };
    let Solid::Prism(prism) = &slot[0].solid else {
        panic!("the first of them is a prism");
    };
    let with_slot = |z: [f64; 2]| {
        let mut cap = window.clone();
        cap.clear[1].solid = Solid::Prism(fusio_core::profile::params::Prism { z, ..*prism });
        build(&cap, Detail::Normal)
    };
    assert!(with_slot([1.0, 30.0]).is_ok());
    // Nothing of the cap is in there.
    assert!(matches!(
        with_slot([20.0, 30.0]),
        Err(MeshError::Unsound(flaws)) if flaws == [Flaw::InsideOut]
    ));
    assert!(matches!(
        with_slot([f64::NAN, 30.0]),
        Err(MeshError::Join(_))
    ));
}
