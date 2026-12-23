//! The example board's case: a sound solid that no cap touches and that stands flat on the desk,
//! whatever its designer does to its numbers.

use std::collections::BTreeSet;

use fusio_core::layout::ExampleBoard;
use fusio_core::layout::hhkb::{Case, Design, Edge};
use fusio_core::layout::model::Layout;
use fusio_core::layout::stand::SEAT;
use fusio_core::mesh::export::gltf::Document;
use fusio_core::mesh::{self, CapMesh, Detail};
use fusio_core::profile::{ProfileId, SculptRow};
use glam::{DAffine3, DVec3};
use manifold3d::Manifold;
use serde_json::Value;

/// How far a switch lets its cap down, in mm.
const TRAVEL: f64 = 4.0;

fn layout() -> Layout {
    Layout::load(&"example:hhkb-7u".parse().unwrap(), ProfileId::Cherry).unwrap()
}

fn solid(mesh: &CapMesh, matrix: DAffine3) -> Manifold {
    let points = mesh.positions.iter();
    let points: Vec<f64> = points
        .flat_map(|p| matrix.transform_point3(*p).to_array())
        .collect();
    let triangles = mesh.triangles().into_iter();
    let triangles: Vec<u64> = triangles
        .flat_map(|t| t.corners.map(|c| mesh.corners[c as usize].vertex.into()))
        .collect();
    let solid = Manifold::from_mesh_f64(&points, 3, &triangles).unwrap();
    solid.status().unwrap();
    solid
}

/// Every cap of the layout on its seat, in the plate's frame, let down by `pressed`.
fn caps(pressed: f64) -> Vec<(String, Manifold)> {
    let layout = layout();
    let caps: Vec<_> = layout.seats.iter().map(|seat| seat.cap.resolve()).collect();
    let meshes = mesh::build_all(&caps, Detail::Normal);
    let down = DAffine3::from_translation(DVec3::NEG_Z * pressed);
    let caps = layout.seats.iter().zip(meshes);
    caps.map(|(seat, mesh)| {
        (
            seat.id.clone(),
            solid(&mesh.unwrap(), down * seat.on_plate()),
        )
    })
    .collect()
}

#[test]
fn it_is_one_watertight_solid() {
    let case = ExampleBoard::Hhkb7u.case();
    let mesh = case.mesh();
    assert_eq!(mesh.flaws(), []);
    let solid = solid(mesh, DAffine3::IDENTITY);
    assert_eq!(solid.decompose().len(), 1);
    // No tunnels.
    assert_eq!(solid.genus(), 0);
    assert!((solid.volume() - mesh.volume()).abs() < 1e-3);
    assert!(mesh.triangles().len() < 10_000);
}

#[test]
fn it_is_smooth_but_for_the_edges_that_are_meant() {
    let case = ExampleBoard::Hhkb7u.case();
    let mesh = case.mesh();
    // Flat faces have the normal of their plane. On a rounding, whose segments turn by at most
    // 90 / 8 degrees, a corner's normal is up to half of that off its face, and a little more where
    // two roundings meet.
    for face in &mesh.faces {
        let corners = mesh.corners_of(face);
        let flat = corners
            .iter()
            .all(|c| c.normal.abs_diff_eq(corners[0].normal, 1e-9));
        let at: Vec<DVec3> = (face.first..face.first + face.sides)
            .map(|corner| mesh.position(corner))
            .collect();
        let across: DVec3 = (0..at.len())
            .map(|i| (at[i] - at[0]).cross(at[(i + 1) % at.len()] - at[0]))
            .sum();
        for corner in corners {
            let off = corner.normal.angle_between(across).to_degrees();
            assert!(off < if flat { 1e-3 } else { 7.0 }, "{off} at {}", at[0]);
        }
    }
    // It only folds where the key field meets the plate, and at both ends of the plinth, out of
    // sight.
    let design = Design::default();
    let stand = layout().stand(case.points());
    let mut folds = [0; 3];
    for edge in mesh.sharp_edges() {
        let [a, b] = edge.map(|vertex| mesh.positions[vertex as usize]);
        let [low, high] = [a, b].map(|p| stand.transform_point3(p).z);
        let is = |height: f64| (low - height).abs() < 1e-9 && (high - height).abs() < 1e-9;
        if a.z == 0.0 && b.z == 0.0 {
            folds[0] += 1;
        } else if is(design.plinth_height) {
            folds[1] += 1;
        } else {
            assert!(is(0.0), "a fold from {a} to {b}");
            folds[2] += 1;
        }
    }
    let round_field = 8 * (8 + 1);
    let round_case = 4 * (16 + 1);
    assert_eq!(folds, [round_field, round_case, round_case]);
}

#[test]
fn no_cap_touches_it_pressed_or_not() {
    let case = solid(ExampleBoard::Hhkb7u.case().mesh(), DAffine3::IDENTITY);
    let layout = layout();
    let rows: BTreeSet<SculptRow> = layout.seats.iter().map(|seat| seat.cap.row()).collect();
    assert!(
        rows.iter()
            .map(ToString::to_string)
            .eq(["R1", "R2", "R3", "R4"])
    );

    let clearance = Design::default().clearance;
    for pressed in [0.0, TRAVEL] {
        let caps = caps(pressed);
        assert_eq!(caps.len(), 60);
        let mut at_the_frame = 0;
        for (name, cap) in &caps {
            assert!(cap.volume() > 100.0);
            let shared = case.intersection(cap);
            assert!(shared.is_empty() && shared.volume() == 0.0, "{name}");
            let gap = case.min_gap(cap, 3.0);
            assert!(gap > clearance - 0.02, "{name}: {gap}");
            at_the_frame += usize::from(gap < clearance + 1e-3);
        }
        // All of the first and the last row, the ends of the others, and the right Shift, which is
        // partly behind a block.
        assert_eq!(at_the_frame, 15 + 5 + 3 * 2 + 1, "at {pressed}");
    }
}

#[test]
fn it_hides_the_feet_of_the_caps_and_holds_the_switches() {
    let case = ExampleBoard::Hhkb7u.case();
    let [_, highest] = case.mesh().bounds();
    assert!(highest.z > SEAT + 1.0, "the frame is {highest} high");
    // The switches' pins end within the body, over at least a millimetre of floor.
    let layout = layout();
    let stand = layout.stand(case.points());
    let floor = Design::default().plinth_height + 1.0;
    for pin in layout.pins() {
        assert!(stand.transform_point3(pin).z > floor);
    }
}

/// Check that a case stands on the whole of its base.
fn stands_flat(case: &Case, layout: &Layout) {
    let stand = layout.stand(case.points());
    let points: Vec<DVec3> = case.points().map(|p| stand.transform_point3(p)).collect();
    let least = points.iter().fold(DVec3::INFINITY, |a, b| a.min(*b));
    let most = points.iter().fold(DVec3::NEG_INFINITY, |a, b| a.max(*b));
    assert!(least.z.abs() < 1e-9);
    let down = points.iter().filter(|p| p.z < 1e-9);
    let base = down.fold([DVec3::INFINITY, DVec3::NEG_INFINITY], |[min, max], p| {
        [min.min(*p), max.max(*p)]
    });
    let (base, all) = (base[1] - base[0], most - least);
    assert!(
        base.x > 0.8 * all.x && base.y > 0.6 * all.y,
        "{base} of {all}"
    );
    // The base is level, not just its corners.
    let mesh = case.mesh();
    let level = mesh.faces.iter().filter(|face| {
        let mut corners = mesh.corners_of(face).iter();
        corners.all(|c| {
            let at = mesh.positions[c.vertex as usize];
            stand.transform_point3(at).z < 1e-9
                && (stand.transform_vector3(c.normal) + DVec3::Z).length() < 1e-9
        })
    });
    assert_eq!(level.count(), 1);
}

#[test]
fn it_stands_flat_on_the_desk() {
    let (case, layout) = (ExampleBoard::Hhkb7u.case(), layout());
    stands_flat(&case, &layout);
    // The upper front edge is as high as the design says, less what the bevel takes.
    let design = Design::default();
    let stand = layout.stand(case.points());
    let front = case.points().map(|p| stand.transform_point3(p));
    let front = front
        .filter(|p| p.z > 1.0)
        .min_by(|a, b| a.y.total_cmp(&b.y))
        .unwrap();
    let below = design.front_height - front.z;
    assert!(
        below > 0.0 && below < design.top_edge.height + design.top_edge.softness,
        "{below}"
    );
}

/// A change to one number of the design.
type Change = fn(&mut Design);

#[test]
fn any_number_can_be_tuned() {
    let changes: [(&str, Change); 34] = [
        ("typing angle 0", |d| d.typing_angle_deg = 0.0),
        ("typing angle 11", |d| d.typing_angle_deg = 11.0),
        ("front 5", |d| d.front = 5.0),
        ("front 25", |d| d.front = 25.0),
        ("back 5", |d| d.back = 5.0),
        ("back 30", |d| d.back = 30.0),
        ("side 5", |d| d.side = 5.0),
        ("side 20", |d| d.side = 20.0),
        ("corner radius 1", |d| d.corner_radius = 1.0),
        ("corner radius 14", |d| d.corner_radius = 14.0),
        ("front height 16", |d| d.front_height = 16.0),
        ("front height 30", |d| d.front_height = 30.0),
        ("rim 4", |d| d.rim = 4.0),
        ("rim 10", |d| d.rim = 10.0),
        ("front tuck -6", |d| d.front_tuck_deg = -6.0),
        ("front tuck 30", |d| d.front_tuck_deg = 30.0),
        ("back tuck -10", |d| d.back_tuck_deg = -10.0),
        ("back tuck 20", |d| d.back_tuck_deg = 20.0),
        ("side tuck -5", |d| d.side_tuck_deg = -5.0),
        ("side tuck 20", |d| d.side_tuck_deg = 20.0),
        ("no bevels to speak of", |d| {
            let fine = Edge {
                width: 0.2,
                height: 0.2,
                softness: 0.0,
            };
            (d.top_edge, d.lower_edge, d.field_edge) = (fine, fine, fine);
        }),
        ("a wide top edge", |d| {
            d.top_edge = Edge {
                width: 5.0,
                height: 1.0,
                softness: 2.0,
            }
        }),
        ("a round top edge", |d| {
            d.top_edge = Edge {
                width: 3.0,
                height: 3.0,
                softness: 99.0,
            }
        }),
        ("a tall lower edge", |d| {
            d.lower_edge = Edge {
                width: 2.0,
                height: 8.0,
                softness: 5.0,
            }
        }),
        ("a round lower edge", |d| {
            d.lower_edge = Edge {
                width: 4.0,
                height: 4.0,
                softness: 99.0,
            }
        }),
        ("a wide field edge", |d| {
            d.field_edge = Edge {
                width: 0.9,
                height: 1.5,
                softness: 0.3,
            }
        }),
        ("clearance 0.3", |d| d.clearance = 0.3),
        ("clearance 1.5", |d| d.clearance = 1.5),
        ("field radius 0.3", |d| d.field_radius = 0.3),
        ("block radius 4", |d| d.block_radius = 4.0),
        ("plinth height 0.3", |d| d.plinth_height = 0.3),
        ("plinth height 4", |d| d.plinth_height = 4.0),
        ("plinth inset 0.5", |d| d.plinth_inset = 0.5),
        ("plinth inset 12", |d| d.plinth_inset = 12.0),
    ];
    let caps: Vec<Manifold> = caps(0.0).into_iter().map(|(_, cap)| cap).collect();
    let caps = Manifold::batch_union(&caps);
    for (name, change) in changes {
        let mut design = Design::default();
        change(&mut design);
        let case = Case::new(&design);
        assert_eq!(case.mesh().flaws(), [], "{name}");
        let solid = solid(case.mesh(), DAffine3::IDENTITY);
        assert_eq!((solid.genus(), solid.decompose().len()), (0, 1), "{name}");
        assert!(solid.intersection(&caps).is_empty(), "{name}");
        let mut layout = layout();
        layout.typing_angle_deg = design.typing_angle_deg;
        stands_flat(&case, &layout);
    }
}

#[test]
fn a_file_has_it_with_its_material() {
    let case = ExampleBoard::Hhkb7u.case();
    let mut document = Document::default();
    case.add_to(&mut document, "case", layout().stand(case.points()));
    let file = document.finish();
    let length = u32::from_le_bytes(file[12..16].try_into().unwrap()) as usize;
    let json: Value = serde_json::from_slice(&file[20..20 + length]).unwrap();
    assert_eq!(json["nodes"].as_array().unwrap().len(), 1);
    assert_eq!(json["nodes"][0]["name"], "case");
    assert_eq!(json["nodes"][0]["matrix"].as_array().unwrap().len(), 16);
    let surfaces = json["meshes"][0]["primitives"].as_array().unwrap();
    assert_eq!(
        (surfaces.len(), &surfaces[0]["material"]),
        (1, &Value::from(0))
    );
    let look = &json["materials"][0]["pbrMetallicRoughness"];
    let design = Design::default();
    assert_eq!(json["materials"][0]["name"], "case");
    assert_eq!(look["roughnessFactor"], design.roughness);
    let [red, _, _] = design.colour.to_linear();
    assert_eq!(look["baseColorFactor"][0], red);
}
