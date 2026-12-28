//! SA profile caps: they are those of the drawing that their numbers are from, and what a profile
//! with spherical tops and bulging walls needs of the rules and the meshes.
//!
//! `golden/sa_drawing.tsv` has places on the curves of Signature Plastics' drawing of the family, in
//! millimetres: the walls and the top of each row from the side, y to the back. `golden/sa_sizes.tsv`
//! has the counts, the height and the volume of every cap.

use fusio_core::mesh::shape::{CapSurface, SurfacePoint};
use fusio_core::mesh::{CapMesh, Detail, Underside, of};
use fusio_core::profile::params::Solid;
use fusio_core::profile::spec::{CapSpec, catalogue};
use fusio_core::profile::{ProfileId, SculptRow};
use glam::{DVec2, DVec3, Vec3Swizzles};

fn cap(name: &str) -> CapSpec {
    format!("sa {name}").parse().unwrap()
}

fn mesh(cap: &CapSpec, detail: Detail) -> CapMesh {
    of(cap, Underside::Closed, detail).unwrap()
}

/// The surface of a cap's first loft, and how many pieces its outline has.
fn surface(cap: &CapSpec) -> (CapSurface, u32) {
    match &cap.resolve().body[0].solid {
        Solid::Cap(loft) => (CapSurface::from(&**loft), 8),
        Solid::Poly(loft) => (CapSurface::from(&**loft), 12),
        _ => panic!("{cap} begins with a loft"),
    }
}

/// The lines in which a mesh meets the plane x = 0, as pairs of y and z.
fn section(mesh: &CapMesh) -> Vec<[DVec2; 2]> {
    let lines = mesh.triangles().into_iter().filter_map(|triangle| {
        let corners = triangle.corners.map(|corner| mesh.position(corner));
        let ends: Vec<DVec2> = (0..3)
            .filter_map(|i| {
                let (from, to) = (corners[i], corners[(i + 1) % 3]);
                // A little beside the middle, where no vertex is.
                let [a, b] = [from, to].map(|at| at.x - 1e-7);
                (a * b < 0.0).then(|| from.lerp(to, a / (a - b)).yz())
            })
            .collect();
        ends.try_into().ok()
    });
    lines.collect()
}

fn distance(line: &[DVec2; 2], at: DVec2) -> f64 {
    let [from, to] = *line;
    let along = (at - from).dot(to - from) / from.distance_squared(to);
    at.distance(from.lerp(to, along.clamp(0.0, 1.0)))
}

#[test]
fn every_row_is_that_of_the_drawing() {
    /// In millimetres. The walls of the drawing are arcs, and those of the caps nearly.
    const NEAR: f64 = 0.03;
    let mut seen = 0;
    for row in ["R1 1u", "R2 1u", "R3 1u", "R4 1u", "R3 1u convex"] {
        let section = section(&mesh(&cap(row), Detail::Fine));
        let table = include_str!("golden/sa_drawing.tsv").lines().skip(1);
        for line in table {
            let fields: Vec<&str> = line.split('\t').collect();
            let [name, part, y, z] = fields[..] else {
                panic!("{line}");
            };
            if name != row {
                continue;
            }
            let at = DVec2::new(y.parse().unwrap(), z.parse().unwrap());
            let off = section.iter().map(|line| distance(line, at));
            let off = off.fold(f64::INFINITY, f64::min);
            assert!(off < NEAR, "{row} {part} at {at}: off by {off:.3}");
            seen += 1;
        }
    }
    assert_eq!(seen, 5 * 27);
}

#[test]
fn a_level_cap_is_the_same_from_all_sides() {
    let (surface, _) = surface(&cap("R3 1u"));
    let turned = |at: DVec3| DVec3::new(-at.y, at.x, at.z);
    for step in 0..32 {
        let u = f64::from(step) / 16.0;
        let (rib, next) = (surface.rib(u), surface.rib(u + 2.0));
        for t in [0.0, 0.3, 0.7, 1.0] {
            for (point, same) in [(rib.wall(t), next.wall(t)), (rib.bevel(t), next.bevel(t))] {
                let (at, normal) = (turned(point.at), turned(point.normal));
                // Round a corner, the edges at the sides come in before the others do.
                assert!(at.abs_diff_eq(same.at, 0.015), "{u} {t}: {at} {}", same.at);
                assert!(normal.abs_diff_eq(same.normal, 0.01), "{u} {t}");
            }
        }
    }
}

/// The normal of a surface from places near by, given by two parameters.
fn measured(place: impl Fn(f64, f64) -> DVec3, a: f64, b: f64) -> DVec3 {
    const STEP: f64 = 1e-5;
    let by_a = place(a + STEP, b) - place(a - STEP, b);
    let by_b = place(a, b + STEP) - place(a, b - STEP);
    by_a.cross(by_b).normalize()
}

#[test]
fn normals_are_those_of_the_surface() {
    let same = |point: SurfacePoint, normal: DVec3, place: &str| {
        let off = point.normal.angle_between(normal);
        assert!(off < 1e-4, "{place}: turned by {off:.1e}");
    };
    for name in [
        "R1 1u",
        "R4 2.25u",
        "R3 1x2u",
        "R3 1u scoop",
        "R3 6.25u convex",
        "R3 1.5x2u iso",
        "R2 2.25x2u big-enter",
    ] {
        let cap = cap(name);
        let (surface, pieces) = surface(&cap);
        for piece in 0..pieces {
            for t in [0.2, 0.5, 0.8] {
                let u = f64::from(piece) + t;
                let rib = surface.rib(u);
                let wall = measured(|u, t| surface.rib(u).wall(t).at, u, t);
                same(rib.wall(t), wall, &format!("{name}: wall at {u}, {t}"));
                let bevel = measured(|u, t| surface.rib(u).bevel(t).at, u, t);
                same(rib.bevel(t), bevel, &format!("{name}: edge at {u}, {t}"));
                // The wall goes on into the rounding without a fold.
                let (end, start) = (rib.wall(1.0), rib.bevel(0.0));
                assert!(end.at.abs_diff_eq(start.at, 1e-9), "{name} {u}");
                assert!(end.normal.angle_between(start.normal) < 0.01, "{name} {u}");
            }
        }
        let top = cap.top_rect();
        for (x, y) in [(0.1, 0.2), (0.5, 0.5), (0.8, 0.3), (0.95, 0.9)] {
            let (x, y) = (top.x0 + x * top.width(), top.y0 + y * top.height());
            let dish = measured(|x, y| surface.dish(DVec2::new(x, y)).at, x, y);
            same(
                surface.dish(DVec2::new(x, y)),
                dish,
                &format!("{name}: dish"),
            );
        }
    }
}

/// How far the dish rises from its middle to the middle of a side of the printed top.
fn depth(name: &str, way: DVec2) -> f64 {
    let cap = cap(name);
    let (surface, _) = surface(&cap);
    let top = cap.top_rect();
    let half = DVec2::new(top.width(), top.height()) / 2.0;
    surface.dish(half * way).at.z - surface.dish(DVec2::ZERO).at.z
}

#[test]
fn longer_caps_are_as_deep_as_short_ones() {
    let one = depth("R3 1u", DVec2::X);
    assert!((one - 0.497).abs() < 0.001, "{one}");
    for (name, way) in [
        ("R3 1u", DVec2::Y),
        ("R3 2.25u", DVec2::X),
        ("R3 2.25u", DVec2::Y),
        ("R3 1x2u", DVec2::Y),
        ("R3 1.5x2u iso", DVec2::X),
    ] {
        // The rounded edge is a smaller part of a longer one.
        let off = depth(name, way) - one;
        assert!((-0.001..0.06).contains(&off), "{name} {way}: {off}");
    }
    assert!(depth("R3 1u scoop", DVec2::X) > 1.7 * one);
}

#[test]
fn a_top_that_leans_is_wider_at_its_low_end() {
    let width = |name: &str, back: f64| {
        let (surface, _) = surface(&cap(name));
        // The ends of the right side, and those of the left one.
        let (right, left) = if back > 0.0 { (4.0, 7.0) } else { (3.0, 0.0) };
        surface.rib(right).rim().x - surface.rib(left).rim().x
    };
    let share = |name: &str| width(name, 1.0) / width(name, -1.0);
    // Measured on a photograph of a real R1: 0.845.
    assert!((share("R1 1u") - 0.86).abs() < 0.03, "{}", share("R1 1u"));
    assert!((share("R3 1u") - 1.0).abs() < 1e-6);
    assert!(share("R4 1u") > 1.0);
}

#[test]
fn sizes_that_nobody_makes_are_sound_too() {
    for name in [
        "R1 0.75u",
        "R1 10u",
        "R4 9.37x3u nub window",
        "R2 1.33x1.7u bar window",
        "R1 3.21u stepped window",
        "R3 1.25u stepped",
        "R3 9.99u convex bar window",
        "R3 0.75u convex",
        "R3 7.77x2.9u releg",
        "R1 1u scoop window",
        "R4 1u scoop",
    ] {
        for underside in [Underside::Closed, Underside::Hollow] {
            for detail in [Detail::Normal, Detail::Fine] {
                let mesh = of(&cap(name), underside, detail).unwrap();
                assert_eq!(mesh.flaws(), [], "{name} {underside:?} {detail:?}");
            }
        }
    }
}

#[test]
fn rows_that_the_profile_does_not_have_are_an_error() {
    for row in [SculptRow::R0, SculptRow::R5] {
        let error = format!("sa {row} 1u").parse::<CapSpec>().unwrap_err();
        assert_eq!(error.code(), "row-not-in-profile");
        assert_eq!(
            error.to_string(),
            format!("sa caps have no row {row} (allowed: R1, R2, R3, R4)")
        );
        assert!(format!("cherry {row} 1u").parse::<CapSpec>().is_ok());
    }
}

#[test]
fn every_cap_has_its_golden_size() {
    let line = |cap: &CapSpec| {
        let mesh = mesh(cap, Detail::Normal);
        let (vertices, faces) = (mesh.positions.len(), mesh.faces.len());
        let height = mesh.bounds()[1].z;
        format!(
            "{cap}\t{vertices}\t{faces}\t{height:.4}\t{:.2}",
            mesh.volume()
        )
    };
    let caps = catalogue(ProfileId::Sa);
    let golden: Vec<&str> = include_str!("golden/sa_sizes.tsv")
        .lines()
        .skip(1)
        .collect();
    assert_eq!(golden.len(), caps.len());
    for (cap, golden) in caps.iter().zip(golden) {
        assert_eq!(line(cap), golden);
    }
}
