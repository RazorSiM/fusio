//! Hollow caps: sound solids whose outside is that of the solid caps, with UVs inside that tell the
//! roof from the walls and where the lining begins.

use fusio_core::mesh::quad::{ROOF_U, UNPRINTED, WALL_UNIT, WALLS_U};
use fusio_core::mesh::shape::CapSurface;
use fusio_core::mesh::{CapMesh, Corner, Detail, Face, Slot, Underside, build_hollow, of};
use fusio_core::profile::params::Solid;
use fusio_core::profile::spec::{CapSpec, catalogue};
use fusio_core::profile::{CapShape, ProfileId};
use glam::DVec3;

const DETAILS: [Detail; 2] = [Detail::Normal, Detail::Fine];

fn cap(name: &str) -> CapSpec {
    name.parse().unwrap()
}

/// The caps of every profile.
fn every_cap() -> impl Iterator<Item = CapSpec> {
    ProfileId::ALL.iter().copied().flat_map(catalogue)
}

fn hollow(spec: &CapSpec, detail: Detail) -> CapMesh {
    of(spec, Underside::Hollow, detail).unwrap_or_else(|error| panic!("{spec}: {error}"))
}

fn solid(spec: &CapSpec, detail: Detail) -> CapMesh {
    of(spec, Underside::Closed, detail).unwrap()
}

/// Whether a solid cap is one loft, and so made of quads.
fn is_one_loft(spec: &CapSpec) -> bool {
    let cap = spec.resolve();
    let is_loft = matches!(cap.body[0].solid, Solid::Cap(_) | Solid::Poly(_));
    is_loft && cap.body.len() == 1 && cap.clear.is_empty()
}

/// A face by its corners, to compare it with one of another mesh.
fn corners(mesh: &CapMesh, face: &Face) -> Vec<(DVec3, DVec3, [f64; 2])> {
    let corners = mesh.corners_of(face).iter();
    corners
        .map(|corner| {
            let at = mesh.positions[corner.vertex as usize];
            (at, corner.normal, corner.uv.to_array())
        })
        .collect()
}

fn is_inside(corner: &Corner) -> bool {
    corner.uv.x > 1.5
}

#[test]
fn every_cap_can_be_hollow_and_is_made_of_sound_solids() {
    // One stem under the raised part, and three.
    let stepped = [
        "cherry R3 2u stepped",
        "cherry R3 3u stepped",
        "sa R3 2u stepped",
        "sa R3 3u stepped",
    ];
    let stepped = stepped.map(cap);
    for spec in every_cap().chain(stepped) {
        for detail in DETAILS {
            let mesh = hollow(&spec, detail);
            assert_eq!(mesh.flaws(), [], "{spec} {detail:?}");
            let closed = solid(&spec, detail);
            assert!(mesh.volume() < 0.75 * closed.volume(), "{spec} {detail:?}");
            // Nothing sticks out.
            let ([low, high], [least, most]) = (mesh.bounds(), closed.bounds());
            assert!(low.abs_diff_eq(least, 1e-5), "{spec}: {low} is not {least}");
            assert!(high.abs_diff_eq(most, 1e-5), "{spec}: {high} is not {most}");
        }
    }
}

#[test]
fn the_outside_of_a_cap_of_quads_stays_as_it_is_face_by_face() {
    let mut seen = 0;
    for spec in every_cap().filter(is_one_loft) {
        for detail in DETAILS {
            let (closed, open) = (solid(&spec, detail), hollow(&spec, detail));
            // All but the underside, which is the last face.
            let outside = &closed.faces[..closed.faces.len() - 1];
            for (face, same) in outside.iter().zip(&open.faces) {
                assert_eq!(corners(&closed, face), corners(&open, same), "{spec}");
            }
        }
        seen += 1;
    }
    assert!(seen > 140, "only {seen} caps are one loft");
}

#[test]
fn caps_of_quads_stay_caps_of_quads() {
    for spec in every_cap().filter(is_one_loft) {
        for detail in DETAILS {
            let mesh = hollow(&spec, detail);
            let others = mesh.faces.iter().filter(|face| face.sides != 4).count();
            if matches!(spec.shape(), CapShape::Iso | CapShape::BigEnter) {
                // Where the grid of their dish meets its edge, as on solid ones, and on the rim.
                assert!(others * 9 < mesh.faces.len(), "{spec}: {others}");
                assert!(mesh.faces.iter().all(|face| face.sides <= 4), "{spec}");
            } else {
                assert_eq!(others, 0, "{spec}");
            }
        }
    }
}

#[test]
fn the_uvs_inside_tell_roof_walls_and_lining_apart() {
    const BOW: f64 = 0.03;
    for spec in every_cap() {
        let lining = spec.profile().profile().underside.lining;
        let mesh = hollow(&spec, Detail::Normal);
        let (mut roof, mut walls) = (0, 0);
        for face in &mesh.faces {
            let corners = mesh.corners_of(face);
            if !corners.iter().any(is_inside) {
                continue;
            }
            assert!(corners.iter().all(is_inside), "{spec}");
            for corner in corners {
                let (at, uv) = (mesh.positions[corner.vertex as usize], corner.uv);
                // The edge of a roof bows a little out of the box round it.
                assert!((-BOW..=1.0 + BOW).contains(&uv.y), "{spec}: {uv}");
                if uv.x <= ROOF_U + 1.0 + BOW {
                    assert!(uv.x >= ROOF_U - BOW, "{spec}: {uv}");
                    roof += 1;
                } else {
                    let height = lining + (uv.x - WALLS_U) * WALL_UNIT;
                    assert!((height - at.z).abs() < 1e-5, "{spec}: {uv} at {at}");
                    walls += 1;
                }
            }
        }
        assert!(roof > 0 && walls > 0, "{spec}");
    }
}

#[test]
fn the_plastic_of_rim_stems_and_ribs_is_never_a_legends() {
    let mesh = hollow(&cap("cherry R4 2.25u"), Detail::Normal);
    // The foot, the ends of the stems and what is round the crosses.
    let below = mesh
        .corners
        .iter()
        .filter(|c| c.normal == DVec3::NEG_Z && mesh.positions[c.vertex as usize].z < 2.5);
    assert!(below.clone().count() > 100);
    assert!(below.into_iter().all(|corner| corner.uv == UNPRINTED));
}

#[test]
fn a_window_goes_through_the_wall_and_a_lid_stays_as_it_is() {
    let volume = |mesh: &CapMesh, slot: Slot| {
        let six_times = mesh.triangles().into_iter().map(|t| {
            let [a, b, c] = t.corners.map(|corner| mesh.position(corner));
            let own = mesh.faces[t.face as usize].slot == slot;
            if own { a.dot(b.cross(c)) } else { 0.0 }
        });
        six_times.sum::<f64>() / 6.0
    };
    let window = cap("cherry R1 1.75u window");
    let [insert, thin] =
        [solid, hollow].map(|of| volume(&of(&window, Detail::Normal), Slot::Clear));
    assert!(thin > 0.0 && thin < 0.7 * insert, "{thin} of {insert}");
    let releg = cap("cherry R1 1u releg");
    let [lid, same] = [solid, hollow].map(|of| volume(&of(&releg, Detail::Normal), Slot::Clear));
    assert!((lid - same).abs() < 1e-6 * lid);
}

#[test]
fn the_parts_can_be_put_together_by_hand() {
    let spec = cap("cherry R3 1u");
    let mesh = build_hollow(&spec.resolve(), &spec.hollow(), Detail::Normal).unwrap();
    assert_eq!(mesh, hollow(&spec, Detail::Normal));
}

/// Counts of vertices and faces, and the volume, of some caps: they change when a rule does.
#[test]
fn hollow_caps_have_the_golden_sizes() {
    let table = include_str!("golden/hollow_sizes.tsv");
    for line in table.lines().skip(1) {
        let mut fields = line.split('\t');
        let name = fields.next().unwrap();
        let numbers: Vec<f64> = fields.map(|field| field.parse().unwrap()).collect();
        let mesh = hollow(&cap(name), Detail::Normal);
        let counts = [mesh.positions.len(), mesh.faces.len()].map(|n| n as f64);
        assert_eq!(counts, numbers[..2], "{name}");
        let off = mesh.volume() / numbers[2] - 1.0;
        assert!(off.abs() < 1e-5, "{name}: volume off by {off:.1e}");
    }
}

#[test]
fn the_ledge_of_a_stepped_cap_is_lined_all_over() {
    let mesh = hollow(&cap("cherry R3 1.75u stepped"), Detail::Normal);
    let striped = mesh.corners.iter().filter(|c| (1.5..3.1).contains(&c.uv.x));
    let right = striped.map(|c| mesh.positions[c.vertex as usize].x);
    // The raised part ends here.
    assert!(right.fold(f64::MIN, f64::max) < 2.5);
}

/// Cutting the inside out of a cap must not turn a normal on its top.
#[test]
fn tops_are_shaded_the_same() {
    for spec in every_cap() {
        let cap = spec.resolve();
        // Some places have a bar on them or a hole in them.
        if matches!(cap.printed(), Solid::Poly(_)) || spec.homing().is_some() {
            continue;
        }
        let Solid::Cap(top) = cap.printed() else {
            continue;
        };
        let surface = CapSurface::from(&**top);
        let mesh = hollow(&spec, Detail::Normal);
        let mut seen = 0;
        for corner in &mesh.corners {
            let at = mesh.positions[corner.vertex as usize];
            let dish = surface.dish(at.truncate());
            let on_dish = (at.z - dish.at.z).abs() < 1e-6;
            let within = (0.05..0.95).contains(&corner.uv.x) && (0.05..0.95).contains(&corner.uv.y);
            // The walls of a window's slot begin on the dish as well.
            if on_dish && within && corner.normal.z > 0.5 {
                assert!(corner.normal.dot(dish.normal) > 0.999, "{spec} at {at}");
                seen += 1;
            }
        }
        assert!(seen > 20, "{spec}: {seen}");
    }
}
