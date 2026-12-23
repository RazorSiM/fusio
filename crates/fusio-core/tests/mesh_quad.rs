//! Every cap of the catalogue, and the solids that compound caps are made of, as meshes: closed,
//! outward, with exact normals, and equal to golden values.
//!
//! `golden/mesh_sizes.tsv` has the counts, bounding box and volume of each solid, and
//! `golden/mesh_points.tsv` every so many vertices of some of them, with their normals. A part of a
//! compound cap is named by its place in the cap's tree, such as `cherry R1 1u releg / body.1.0`.

use std::collections::{BTreeMap, BTreeSet};

use fusio_core::mesh::build;
use fusio_core::mesh::quad::{
    CapMesh, Corner, Detail, Face, Flaw, UNPRINTED, cap, capsule, poly_cap, prism,
};
use fusio_core::mesh::shape::{CapSurface, SurfacePoint};
use fusio_core::profile::ProfileId;
use fusio_core::profile::params::{Part, ResolvedCap, Solid};
use fusio_core::profile::spec::{CapSpec, catalogue};
use glam::{DVec2, DVec3, Vec3Swizzles};

/// Vertices and bounding boxes, in mm.
const NEAR: f64 = 2e-6;
/// Normals, as the distance between unit vectors.
const SAME_WAY: f64 = 1e-4;

fn resolve(name: &str) -> ResolvedCap {
    name.parse::<CapSpec>().unwrap().resolve()
}

fn mesh(name: &str, detail: Detail) -> CapMesh {
    build(&resolve(name), detail).unwrap()
}

/// The solid with a golden name.
fn solid(name: &str) -> Solid {
    let (spec, path) = name.split_once(" / ").unwrap_or((name, "body.0"));
    let resolved = resolve(spec);
    let mut path = path.split('.');
    let mut parts: &[Part] = match path.next() {
        Some("body") => &resolved.body,
        _ => &resolved.clear,
    };
    loop {
        let part = &parts[path.next().unwrap().parse::<usize>().unwrap()];
        match &part.solid {
            Solid::Tree(inner) => parts = inner,
            leaf => return leaf.clone(),
        }
    }
}

fn solid_mesh(solid: &Solid, detail: Detail) -> CapMesh {
    match solid {
        Solid::Cap(params) => cap(params, detail, None),
        Solid::Poly(params) => poly_cap(params, detail, None),
        Solid::Capsule(params) => capsule(params, detail, None),
        Solid::Prism(params) => prism(params, detail),
        Solid::Tree(_) => unreachable!("only leaves are meshed"),
    }
}

/// The rows of a golden table as solid, detail and numbers.
fn golden(table: &str) -> impl Iterator<Item = (&str, Detail, Vec<f64>)> {
    table.lines().skip(1).map(|line| {
        let mut fields = line.split('\t');
        let name = fields.next().unwrap();
        let detail = match fields.next() {
            Some("1") => Detail::Normal,
            _ => Detail::Fine,
        };
        (name, detail, fields.map(|f| f.parse().unwrap()).collect())
    })
}

#[test]
fn every_solid_is_closed_and_has_the_golden_size() {
    let mut seen = BTreeSet::new();
    for (name, detail, row) in golden(include_str!("golden/mesh_sizes.tsv")) {
        let mesh = solid_mesh(&solid(name), detail);
        assert_eq!(mesh.flaws(), [], "{name} {detail:?}");

        let faces = |sides: fn(u32) -> bool| mesh.faces.iter().filter(|f| sides(f.sides)).count();
        let counts = [
            mesh.positions.len(),
            faces(|n| n == 3),
            faces(|n| n == 4),
            faces(|n| n > 4),
        ];
        assert_eq!(counts.map(|n| n as f64), row[..4], "{name} {detail:?}");

        let [min, max] = mesh.bounds();
        let (low, high) = (DVec3::from_slice(&row[4..]), DVec3::from_slice(&row[7..]));
        assert!(
            min.abs_diff_eq(low, NEAR),
            "{name} {detail:?}: {min} is not {low}"
        );
        assert!(
            max.abs_diff_eq(high, NEAR),
            "{name} {detail:?}: {max} is not {high}"
        );
        let off = mesh.volume() / row[10] - 1.0;
        assert!(
            off.abs() < 1e-5,
            "{name} {detail:?}: volume off by {off:.1e}"
        );
        seen.insert(name);
    }
    // Nothing of the catalogue is missing: a cap is there itself or, if a compound, by its parts.
    for spec in catalogue(ProfileId::Cherry) {
        let resolved = spec.resolve();
        if resolved.body.len() == 1 && resolved.clear.is_empty() {
            assert!(seen.contains(spec.to_string().as_str()), "{spec}");
        }
    }
}

#[test]
fn vertices_and_normals_match_golden_values() {
    let mut meshes = BTreeMap::new();
    for (name, detail, row) in golden(include_str!("golden/mesh_points.tsv")) {
        let mesh = meshes
            .entry((name, detail == Detail::Fine))
            .or_insert_with(|| solid_mesh(&solid(name), detail));
        let vertex = row[0] as u32;
        let off = mesh.positions[vertex as usize].distance(DVec3::from_slice(&row[1..]));
        // A vertex of the foot also has the underside's normal, in the corner of that face.
        let turn = mesh
            .corners
            .iter()
            .filter(|c| c.vertex == vertex)
            .map(|c| c.normal.distance(DVec3::from_slice(&row[4..])))
            .fold(f64::INFINITY, f64::min);
        assert!(
            off < NEAR && turn < SAME_WAY,
            "{name} {detail:?} vertex {vertex}: off by {off:.1e}, turned by {turn:.1e}"
        );
    }
}

#[test]
fn the_surface_runs_smoothly_over_its_edges() {
    let Solid::Cap(lid) = solid("cherry R1 1u releg / clear.0") else {
        panic!("a lid is a rectangular cap");
    };
    let Solid::Poly(enter) = solid("cherry R3 1.5x2u iso") else {
        panic!("an ISO Enter is an L");
    };
    let same = |a: SurfacePoint, b: SurfacePoint| {
        a.at.abs_diff_eq(b.at, 1e-9) && a.normal.abs_diff_eq(b.normal, 1e-9)
    };
    for (surface, pieces) in [
        (CapSurface::from(&*lid), 8),
        (CapSurface::from(&*enter), 12),
    ] {
        // In the middle of every piece and at every joint.
        for u in (0..2 * pieces).map(|half| f64::from(half) / 2.0) {
            let rib = surface.rib(u);
            assert!(same(rib.wall(1.0), rib.bevel(0.0)), "{u}");
            let (end, dish) = (rib.bevel(1.0), surface.dish(rib.rim()));
            assert!(end.at.abs_diff_eq(dish.at, 1e-9), "{u}");
            // The arc ends along a chord of the dish, not quite along its tangent.
            assert!(end.normal.angle_between(dish.normal) < 0.02, "{u}");
            if let (Some(start), Some(end)) = (rib.foot_bevel(0.0), rib.foot_bevel(1.0)) {
                assert!(same(start, rib.wall(0.0)), "{u}");
                assert!(end.normal.abs_diff_eq(DVec3::NEG_Z, 1e-9), "{u}");
            }
            let steps = rib.bevel_steps(6).into_iter().map(|t| rib.bevel(t).at);
            let points: Vec<_> = steps.collect();
            let gaps: Vec<_> = points.windows(2).map(|p| p[0].distance(p[1])).collect();
            let mean = gaps.iter().sum::<f64>() / 6.0;
            assert!(
                gaps.iter().all(|gap| (gap / mean - 1.0).abs() < 0.01),
                "{u}: {gaps:?}"
            );
        }
    }
}

/// Three rings of a cap's mesh, each on an outline of its surface: the rim, the top of the wall and
/// the foot.
fn rings(mesh: &CapMesh, detail: Detail) -> [Vec<DVec3>; 3] {
    let [bevels, rows] = [6, 3].map(|n| if detail == Detail::Fine { 2 * n } else { n });
    let (underside, faces) = mesh.faces.split_last().unwrap();
    let ribs = underside.sides as usize;
    // The bands of faces from the rim down are the last, and each face ends at its upper left.
    let bands = &faces[faces.len() - ribs * (bevels + rows)..];
    let above = |band: usize| {
        let faces = bands[ribs * band..][..ribs].iter();
        faces.map(|face| mesh.position(face.first + 3)).collect()
    };
    let foot = mesh.corners_of(underside).iter();
    let foot = foot.map(|corner| mesh.positions[corner.vertex as usize]);
    [above(0), above(bevels), foot.collect()]
}

/// How far a point is from a closed ring of straight edges.
fn off_ring(ring: &[DVec3], at: DVec3) -> f64 {
    let edges = ring.iter().zip(ring.iter().cycle().skip(1));
    let distances = edges.map(|(from, to)| {
        let along = (at - from).dot(to - from) / from.distance_squared(*to);
        at.distance(from.lerp(*to, along.clamp(0.0, 1.0)))
    });
    distances.fold(f64::INFINITY, f64::min)
}

#[test]
fn a_mesh_keeps_to_the_outlines() {
    /// Places on each piece of an outline.
    const STEPS: u32 = 64;
    for (detail, near) in [(Detail::Normal, 0.011), (Detail::Fine, 0.003)] {
        for name in [
            "cherry R3 1u",
            "cherry R2 2.25u",
            "cherry R3 1.5x2u iso",
            "cherry R2 2.25x2u big-enter",
        ] {
            let solid = solid(name);
            let (surface, pieces) = match &solid {
                Solid::Cap(params) => (CapSurface::from(&**params), 8),
                Solid::Poly(params) => (CapSurface::from(&**params), 12),
                _ => unreachable!("it is a whole cap"),
            };
            let rings = rings(&solid_mesh(&solid, detail), detail);
            for step in 0..pieces * STEPS {
                let u = f64::from(step) / f64::from(STEPS);
                let rib = surface.rib(u);
                let outlines = [rib.bevel(1.0), rib.wall(1.0), rib.wall(0.0)];
                // Where an arc meets a side there is a vertex.
                let near = if step % STEPS == 0 { 1e-9 } else { near };
                for (ring, point) in rings.iter().zip(outlines) {
                    let off = off_ring(ring, point.at);
                    assert!(off < near, "{name} {detail:?} at {u}: off by {off:.4}");
                }
            }
        }
    }
}

#[test]
fn only_the_base_rim_of_a_cap_is_sharp() {
    for name in [
        "cherry R3 1u",
        "cherry R4 6.25u convex",
        "cherry R3 1.5x2u iso",
    ] {
        let mesh = mesh(name, Detail::Normal);
        let underside = mesh.corners_of(mesh.faces.last().unwrap());
        assert!(underside.iter().all(|c| c.normal == DVec3::NEG_Z), "{name}");
        let rim: BTreeSet<_> = underside.iter().map(|c| c.vertex).collect();
        assert!(
            rim.iter().all(|v| mesh.positions[*v as usize].z == 0.0),
            "{name}"
        );
        let sharp = mesh.sharp_edges();
        assert_eq!(sharp.len(), rim.len(), "{name}");
        assert!(sharp.iter().flatten().all(|v| rim.contains(v)), "{name}");
    }
    // A lid's rim is rounded into its underside.
    let lid = solid_mesh(&solid("cherry R1 1u releg / clear.0"), Detail::Normal);
    assert_eq!(lid.sharp_edges(), [[0; 2]; 0]);
}

#[test]
fn the_printed_top_spans_the_unit_square() {
    for name in ["cherry R3 1u", "cherry R2 2.25x2u big-enter"] {
        let resolved = resolve(name);
        let (rect, mesh) = (resolved.top_rect, mesh(name, Detail::Normal));
        let (mut printed, mut unprinted) = (0, 0);
        for corner in &mesh.corners {
            let at = mesh.positions[corner.vertex as usize].xy();
            if corner.uv == UNPRINTED {
                unprinted += 1;
                continue;
            }
            printed += 1;
            let back = DVec2::new(
                rect.x0 + corner.uv.x * rect.width(),
                rect.y0 + corner.uv.y * rect.height(),
            );
            assert!(
                back.abs_diff_eq(at, 1e-9),
                "{name}: {at} has uv {}",
                corner.uv
            );
        }
        // Per rib, 6 rings of the bevel are printed. 3 of the wall and one corner of the underside
        // are not.
        let ribs = mesh.faces.last().unwrap().sides as usize;
        assert_eq!(unprinted, ribs * (3 * 4 + 1), "{name}");
        assert_eq!(printed + unprinted, mesh.corners.len());

        // The rim, the last ring of the dish, touches all four sides of the square.
        let flat: Vec<_> = mesh.corners.iter().filter(|c| c.uv != UNPRINTED).collect();
        for side in [DVec2::X, DVec2::NEG_X, DVec2::Y, DVec2::NEG_Y] {
            let edge = side.max(DVec2::ZERO).length();
            let near = |c: &&&Corner| (c.uv.dot(side) - edge).abs() < 1e-3;
            assert!(flat.iter().any(|c| near(&c)), "{name}: nothing at {side}");
        }
    }
}

#[test]
fn a_part_without_a_legend_is_not_printed() {
    for part in ["body.0", "body.1"] {
        let mesh = solid_mesh(
            &solid(&format!("cherry R3 1u bar / {part}")),
            Detail::Normal,
        );
        assert!(mesh.corners.iter().all(|c| c.uv == UNPRINTED));
    }
    // The legend runs on over a homing bar.
    let resolved = resolve("cherry R3 1u bar");
    let Solid::Capsule(bar) = &resolved.body[1].solid else {
        panic!("the bar is a capsule");
    };
    let mesh = capsule(bar, Detail::Normal, Some(resolved.top_rect));
    let unit = DVec2::ZERO..=DVec2::ONE;
    assert!(
        mesh.corners
            .iter()
            .all(|c| c.uv.cmpge(*unit.start()).all() && c.uv.cmple(*unit.end()).all())
    );
}

#[test]
fn a_capsule_is_round() {
    for name in ["cherry R3 1u bar / body.1", "cherry R3 1u nub / body.1"] {
        let Solid::Capsule(params) = solid(name) else {
            panic!("{name} is a capsule");
        };
        let mesh = capsule(&params, Detail::Normal, None);
        for corner in &mesh.corners {
            let at = mesh.positions[corner.vertex as usize] - params.centre;
            let axis = DVec3::X * at.x.clamp(-params.half, params.half);
            assert!(
                (at - axis).abs_diff_eq(corner.normal * params.radius, 1e-12),
                "{name}"
            );
        }
    }
}

#[test]
fn a_prism_has_flat_faces_and_round_corners() {
    // Upright, and from front to back.
    for name in [
        "cherry R1 1u window / body.1.0",
        "cherry R1 1u window / body.1.1",
    ] {
        let Solid::Prism(params) = solid(name) else {
            panic!("{name} is a prism");
        };
        let mesh = prism(&params, Detail::Normal);
        let mut flat = 0;
        for face in &mesh.faces {
            let corners = mesh.corners_of(face);
            let [a, b, c] = [0, 1, 2].map(|i| mesh.positions[corners[i].vertex as usize]);
            let across = (b - a).cross(c - a).normalize();
            if corners.iter().all(|c| c.normal == corners[0].normal) {
                assert!(corners[0].normal.abs_diff_eq(across, 1e-12), "{name}");
                flat += 1;
            } else {
                // The mean of a round corner's normals is that of the chord between them.
                let mean: DVec3 = corners.iter().map(|c| c.normal).sum();
                assert!(mean.normalize().abs_diff_eq(across, 1e-9), "{name}");
            }
        }
        assert_eq!(flat, 6, "{name}");
    }
}

#[test]
fn every_kind_of_flaw_is_found() {
    let good = mesh("cherry R3 1u", Detail::Normal);
    let broken = |damage: &dyn Fn(&mut CapMesh)| {
        let mut mesh = good.clone();
        damage(&mut mesh);
        mesh.flaws()
    };
    let has = |flaws: &[Flaw], kind: fn(&Flaw) -> bool| flaws.iter().any(kind);

    // A face is missing, or looks the wrong way.
    let hole = broken(&|m| _ = m.faces.remove(100));
    assert_eq!(hole.len(), 4);
    assert!(hole.iter().all(|f| matches!(f, Flaw::Edge(_))));
    let turned = broken(&|m| m.corners[400..404].reverse());
    assert!(has(&turned, |f| matches!(f, Flaw::Edge(_))));
    assert!(has(&turned, |f| matches!(f, Flaw::Normal { .. })));

    // Two pieces touch in one vertex, or a vertex is not used at all.
    let pinched = broken(&|m| {
        let (vertices, corners) = (m.positions.len() as u32, m.corners.len() as u32);
        m.positions.extend(m.positions.clone());
        m.corners
            .extend(m.corners.clone().into_iter().map(|c| Corner {
                vertex: if c.vertex == 0 {
                    0
                } else {
                    c.vertex + vertices
                },
                ..c
            }));
        m.faces.extend(m.faces.clone().into_iter().map(|f| Face {
            first: f.first + corners,
            ..f
        }));
    });
    assert_eq!(
        pinched,
        [Flaw::Vertex(0), Flaw::Vertex(good.positions.len() as u32)]
    );

    // Two vertices of a face are in one place.
    let collapsed = broken(&|m| {
        let [a, b, ..] = m.corners[400..404] else {
            return;
        };
        m.positions[a.vertex as usize] = m.positions[b.vertex as usize];
    });
    assert!(collapsed.contains(&Flaw::Degenerate { face: 100 }));

    let long = broken(&|m| m.corners[7].normal *= 1.01);
    assert!(long.contains(&Flaw::Normal { corner: 7 }));

    // Mirrored, all its faces look inwards.
    let mirrored = broken(&|m| m.positions.iter_mut().for_each(|p| p.x = -p.x));
    assert!(mirrored.contains(&Flaw::InsideOut));
}
