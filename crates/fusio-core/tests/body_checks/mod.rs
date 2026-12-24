//! What every keyboard body has to be, whatever its outlines and its design.

use fusio_core::layout::body::{Body, Design, Outline, Plan};
use fusio_core::mesh::CapMesh;
use glam::{DAffine3, DVec3, Vec3Swizzles};
use manifold3d::Manifold;

/// Check a body with these outlines: a sound solid for each, smooth where it is round, that stands
/// flat on the desk.
pub fn check(name: &str, body: &Body, outlines: &[Outline], design: &Design) {
    is_sound(name, body, outlines.len());
    // The usual angles are the ones that the roundings are made for.
    let coarsest = if *design == Design::default() {
        7.0
    } else {
        7.5
    };
    has_exact_normals(name, body.mesh(), coarsest);
    folds_out_of_sight(name, body, outlines, design);
    stands_flat(name, body, outlines.len(), design);
}

fn is_sound(name: &str, body: &Body, pieces: usize) {
    let mesh = body.mesh();
    assert_eq!(mesh.flaws(), [], "{name}");
    let points: Vec<f64> = mesh.positions.iter().flat_map(DVec3::to_array).collect();
    let triangles = mesh.triangles().into_iter();
    let triangles: Vec<u64> = triangles
        .flat_map(|t| t.corners.map(|c| mesh.corners[c as usize].vertex.into()))
        .collect();
    let solid = Manifold::from_mesh_f64(&points, 3, &triangles).unwrap();
    solid.status().unwrap();
    assert!((solid.volume() - mesh.volume()).abs() < 1e-3, "{name}");
    let solids = solid.decompose();
    assert_eq!(solids.len(), pieces, "{name}");
    // No tunnels.
    assert!(solids.iter().all(|solid| solid.genus() == 0), "{name}");
}

/// Flat faces have the normal of their plane. On a rounding, whose segments turn by at most 90 / 8
/// degrees, a corner's normal is up to half of that off its face, and a little more where two
/// roundings meet: up to `coarsest` degrees.
fn has_exact_normals(name: &str, mesh: &CapMesh, coarsest: f64) {
    /// Longer than any segment of a rounding, in millimetres.
    const LONG: f64 = 3.0;
    for face in &mesh.faces {
        let corners = mesh.corners_of(face);
        let like = |a: DVec3, b: DVec3| a.abs_diff_eq(b, 1e-9);
        let flat = corners.iter().all(|c| like(c.normal, corners[0].normal));
        let at: Vec<DVec3> = (face.first..face.first + face.sides)
            .map(|corner| mesh.position(corner))
            .collect();
        let across: DVec3 = (0..at.len())
            .map(|i| (at[i] - at[0]).cross(at[(i + 1) % at.len()] - at[0]))
            .sum();
        for (i, corner) in corners.iter().enumerate() {
            let off = corner.normal.angle_between(across).to_degrees();
            let most = if flat { 1e-3 } else { coarsest };
            assert!(off < most, "{name}: {off} at {}", at[i]);
            // What goes straight on does not turn.
            let next = (i + 1) % at.len();
            let straight = at[i].distance(at[next]) > LONG;
            let turns = !like(corner.normal, corners[next].normal);
            assert!(
                !(straight && turns),
                "{name}: from {} to {}",
                at[i],
                at[next]
            );
        }
    }
}

/// It only folds where an opening meets the plate, which is where the plan has its walls, and at
/// both ends of the plinth.
fn folds_out_of_sight(name: &str, body: &Body, outlines: &[Outline], design: &Design) {
    let mesh = body.mesh();
    let on_desk = on_desk(body, design);
    let mut folds = [0; 3];
    for edge in mesh.sharp_edges() {
        let ends = edge.map(|vertex| mesh.positions[vertex as usize]);
        let level = |height: f64| {
            let height_of = |p| on_desk.transform_point3(p).z;
            ends.iter().all(|p| (height_of(*p) - height).abs() < 1e-9)
        };
        if ends.iter().all(|p| p.z == 0.0) {
            folds[0] += 1;
        } else if level(design.plinth_height) {
            folds[1] += 1;
        } else {
            assert!(level(0.0), "{name}: from {} to {}", ends[0], ends[1]);
            folds[2] += 1;
        }
    }
    let wells = outlines.iter().flat_map(|outline| Plan::of(outline).wells);
    let on_plate: Vec<_> = wells
        .flat_map(|well| [vec![well.edge], well.islands].concat().concat())
        .collect();
    assert_eq!(folds[0], on_plate.len(), "{name}");
    assert_eq!(folds[1], folds[2], "{name}");
    for at in on_plate {
        let mut plate = mesh.positions.iter().filter(|p| p.z == 0.0);
        assert!(plate.any(|p| p.xy().abs_diff_eq(at, 1e-9)), "{name}: {at}");
    }
}

/// Every piece stands on the whole of a level base.
fn stands_flat(name: &str, body: &Body, pieces: usize, design: &Design) {
    let mesh = body.mesh();
    let on_desk = on_desk(body, design);
    let bases = mesh.faces.iter().filter(|face| {
        mesh.corners_of(face).iter().all(|corner| {
            let at = on_desk.transform_point3(mesh.positions[corner.vertex as usize]);
            let down = on_desk.transform_vector3(corner.normal);
            at.z.abs() < 1e-9 && down.abs_diff_eq(DVec3::NEG_Z, 1e-9)
        })
    });
    assert_eq!(bases.count(), pieces, "{name}");
}

/// From the plate's frame to that of a desk which the lowest point of a body is on.
pub fn on_desk(body: &Body, design: &Design) -> DAffine3 {
    let lean = DAffine3::from_rotation_x(design.typing_angle_deg.to_radians());
    let heights = body.points().map(|p| lean.transform_point3(p).z);
    let lowest = heights.fold(f64::INFINITY, f64::min);
    DAffine3::from_translation(DVec3::NEG_Z * lowest) * lean
}
