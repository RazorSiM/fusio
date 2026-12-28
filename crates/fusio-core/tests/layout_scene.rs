//! Where caps stand: read back from the written `.glb` by a small reader of the test's own, and
//! held against numbers worked out by hand.

use std::collections::BTreeSet;
use std::f64::consts::FRAC_PI_6;

use fusio_core::kit::keyset::Keyset;
use fusio_core::kit::templates::ProjectTemplate;
use fusio_core::layout::model::Layout;
use fusio_core::layout::place::place;
use fusio_core::layout::scene;
use fusio_core::layout::stand::{PITCH, SEAT, rows};
use fusio_core::mesh::{self, Detail};
use fusio_core::profile::ProfileId;
use fusio_core::profile::spec::CapSpec;
use fusio_core::schema::LayoutFile;
use glam::{DAffine3, DMat3, DVec2, DVec3};
use serde_json::{Value, json};

use keyset_project::{keyset, kit, project};

#[expect(dead_code, reason = "it has projects for other tests too")]
mod keyset_project;

/// How far a place in the file may be off, in mm: what single precision leaves.
const NEAR: f64 = 2e-5;

/// A node of a file, in millimetres with z up.
#[derive(Debug)]
struct Node {
    name: String,
    mesh: usize,
    /// Where its mesh's origin is.
    at: DVec3,
    /// The points of its mesh, where they stand.
    points: Vec<DVec3>,
}

fn int(value: &Value) -> usize {
    value.as_u64().and_then(|n| n.try_into().ok()).unwrap()
}

/// From glTF's metres with y up.
fn z_up(at: DVec3) -> DVec3 {
    DVec3::new(at.x, -at.z, at.y) * 1000.0
}

fn read(file: &[u8]) -> (Value, Vec<Node>) {
    let word = |at: usize| u32::from_le_bytes(file[at..at + 4].try_into().unwrap()) as usize;
    let text = &file[20..20 + word(12)];
    let binary = &file[28 + text.len()..];
    let json: Value = serde_json::from_slice(text).unwrap();
    let positions = |accessor: usize| -> Vec<DVec3> {
        let accessor = &json["accessors"][accessor];
        let view = &json["bufferViews"][int(&accessor["bufferView"])];
        let bytes = &binary[int(&view["byteOffset"])..][..int(&view["byteLength"])];
        let number = |b: &[u8]| f64::from(f32::from_le_bytes(b.try_into().unwrap()));
        let points = bytes.chunks(12);
        points
            .map(|p| DVec3::new(number(&p[..4]), number(&p[4..8]), number(&p[8..])))
            .collect()
    };
    let shown = json["scenes"][0]["nodes"].as_array().unwrap().iter();
    let nodes = shown.map(|node| {
        let node = &json["nodes"][int(node)];
        let m: Vec<f64> = serde_json::from_value(node["matrix"].clone()).unwrap();
        // Column by column.
        let column = |n: usize| DVec3::new(m[4 * n], m[4 * n + 1], m[4 * n + 2]);
        assert_eq!([m[3], m[7], m[11], m[15]], [0.0, 0.0, 0.0, 1.0]);
        let turn = DMat3::from_cols(column(0), column(1), column(2));
        assert!((turn.determinant() - 1.0).abs() < 1e-9);
        assert!((turn * turn.transpose()).abs_diff_eq(DMat3::IDENTITY, 1e-9));
        let mesh = int(&node["mesh"]);
        let surfaces = json["meshes"][mesh]["primitives"].as_array().unwrap();
        let points = surfaces
            .iter()
            .flat_map(|surface| positions(int(&surface["attributes"]["POSITION"])))
            .map(|point| z_up(turn * point + column(3)));
        Node {
            name: node["name"].as_str().unwrap().to_owned(),
            mesh,
            at: z_up(column(3)),
            points: points.collect(),
        }
    });
    let nodes = nodes.collect();
    (json, nodes)
}

fn near(a: f64, b: f64) {
    assert!((a - b).abs() < NEAR, "{a} is not {b}");
}

/// The least and the greatest of a coordinate.
fn range(numbers: impl Iterator<Item = f64> + Clone) -> (f64, f64) {
    let least = numbers.clone().fold(f64::INFINITY, f64::min);
    (least, numbers.fold(f64::NEG_INFINITY, f64::max))
}

/// The caps of the example's own kit on the example, leaning by an angle.
fn example(angle: f64) -> (Value, Vec<Node>) {
    let files = ProjectTemplate::Minimal
        .files("Test", ProfileId::default())
        .unwrap();
    let files: Vec<(&str, String)> = files.iter().map(|(f, t)| (f.as_str(), t.clone())).collect();
    let keyset = Keyset::load(project(&files).path()).unwrap();
    let mut layout = Layout::load(&"example:hhkb-7u".parse().unwrap(), keyset.profile).unwrap();
    layout.typing_angle_deg = angle;
    let placed = place(&keyset, &layout, None);
    let stand = layout.stand(layout.pins());
    read(&scene::glb(&placed, stand, Detail::Normal).unwrap())
}

fn named<'a>(nodes: &'a [Node], name: &str) -> &'a Node {
    nodes.iter().find(|node| node.name == name).unwrap()
}

/// A plate leaning by the angle: the directions along it to the back, and up from it.
fn plate(angle: f64) -> (DVec3, DVec3) {
    let (sin, cos) = angle.to_radians().sin_cos();
    (DVec3::new(0.0, cos, sin), DVec3::new(0.0, -sin, cos))
}

#[test]
fn keys_are_a_pitch_apart_along_the_leaning_plate() {
    for angle in [6.0, 0.0, -4.0, 11.5] {
        let (_, nodes) = example(angle);
        assert_eq!(nodes.len(), 60);
        let (back, up) = plate(angle);
        let at = |name: &str| named(&nodes, name).at;
        let apart = |a: &str, b: &str, by: DVec3| {
            let is = at(b) - at(a);
            assert!(is.abs_diff_eq(by, NEAR), "{a} to {b}: {is} is not {by}");
        };
        apart("base.Q", "base.W", DVec3::X * 19.05);
        // A row further back, and what the wider keys at its left are wider by.
        apart("base.A", "base.Q", back * 19.05 - DVec3::X * 0.25 * 19.05);
        apart("base.Z", "base.A", back * 19.05 - DVec3::X * 0.5 * 19.05);
        apart("base.Esc", "base.`", DVec3::X * 14.0 * 19.05);
        apart("base.Space", "base.Alt", DVec3::X * -5.5 * 19.05);
        // Every cap is on one plane, square to it.
        for node in &nodes {
            near((node.at - at("base.Esc")).dot(up), 0.0);
        }
    }
}

#[test]
fn feet_are_on_the_seat_plane_and_the_board_on_the_desk() {
    // The board is 15 by 5 units with its middle over the origin. Leaning, it stands on the front
    // edge of what is 8.3 mm below its plate.
    let sin = 6.0_f64.to_radians().sin();
    let cos = 6.0_f64.to_radians().cos();
    let plate_middle = DVec3::Z * (2.5 * 19.05 * sin + 8.3 * cos);
    let (_, nodes) = example(6.0);
    let (back, up) = plate(6.0);
    for node in &nodes {
        let heights = node.points.iter().map(|p| (*p - plate_middle).dot(up));
        near(range(heights).0, SEAT);
    }
    let esc = named(&nodes, "base.Esc").at;
    let expected = plate_middle + DVec3::X * -7.0 * 19.05 + back * 2.0 * 19.05 + up * 6.6;
    assert!(esc.abs_diff_eq(expected, NEAR), "{esc} is not {expected}");
    near(esc.z, 23.779_08);
    // Nothing is below the desk, and the front row is nearest to it.
    let lowest = nodes
        .iter()
        .flat_map(|node| node.points.iter().map(|p| p.z));
    let (lowest, _) = range(lowest.collect::<Vec<_>>().into_iter());
    near(
        lowest,
        range(named(&nodes, "base.Space").points.iter().map(|p| p.z)).0,
    );
    assert!(lowest > 14.0);
}

#[test]
fn rows_have_their_own_heights() {
    let (_, nodes) = example(6.0);
    let (_, up) = plate(6.0);
    let height = |name: &str| {
        let heights = named(&nodes, name).points.iter().map(|p| p.dot(up));
        let (foot, top) = range(heights);
        top - foot
    };
    let mut heights = Vec::new();
    for (name, cap) in [
        ("base.1", "cherry R1 1u"),
        ("base.Q", "cherry R2 1u"),
        ("base.A", "cherry R3 1u"),
        ("base.Z", "cherry R4 1u"),
        ("base.F", "cherry R3 1u bar"),
        ("base.Space", "cherry R4 7u convex"),
    ] {
        let cap: CapSpec = cap.parse().unwrap();
        let mesh = mesh::build(&cap.resolve(), Detail::Normal).unwrap();
        let (foot, top) = range(mesh.positions.iter().map(|p| p.z));
        near(foot, 0.0);
        near(height(name), top);
        heights.push(top);
    }
    // The highest point of each row, to a hundredth: R1, R2, R3 and R4.
    for (height, expected) in heights.iter().zip([9.80, 7.87, 7.32, 8.59]) {
        assert!(
            (height - expected).abs() < 0.005,
            "{height} is not {expected}"
        );
    }
}

#[test]
fn a_turned_cluster_is_where_a_hand_puts_it() {
    // A 2u cap from (4, 1) to (6, 2), turned 30 degrees clockwise about (3, 2). From the pivot its
    // corners are at (1, -1), (3, -1), (3, 0) and (1, 0), its middle at (2, -0.5).
    let seats = json!([
        {"x": 0, "y": 0, "row": "R3", "accepted_legends": ["A"]},
        {"x": 4, "y": 1, "w": 2, "row": "R4", "accepted_legends": ["Shift"],
         "rotation_deg": 30, "rx": 3, "ry": 2},
    ]);
    let file = json!({"schema_version": 1, "name": "Split", "typing_angle_deg": 0, "seats": seats});
    let file: LayoutFile = serde_json::from_value(file).unwrap();
    let layout = Layout::new(&file, "split.json", ProfileId::Cherry).unwrap();
    let keys = json!([
        {"x": 0, "y": 0, "row": "R3", "style": "mod", "legend": "A"},
        {"x": 1, "y": 0, "w": 2, "row": "R4", "style": "mod", "legend": "Shift"},
    ]);
    let folder = project(&[
        ("keyset.json", keyset(json!({}))),
        ("kits/base.json", kit("Base", &keys)),
    ]);
    let keyset = Keyset::load(folder.path()).unwrap();
    let placed = place(&keyset, &layout, None);
    // In the plate's own frame, where a file's places are millimetres times the pitch.
    let file = scene::glb(&placed, DAffine3::IDENTITY, Detail::Normal).unwrap();
    let (_, nodes) = read(&file);
    let shift = named(&nodes, "base.Shift");

    let (sin, cos) = FRAC_PI_6.sin_cos();
    // Down is -y in space, and clockwise takes the right down.
    let right = DVec2::new(cos, -sin);
    let down = DVec2::new(-sin, -cos);
    let pivot = DVec2::new(3.0, -2.0) * 19.05;
    let from_pivot = |x: f64, y: f64| pivot + (right * x + down * y) * 19.05;
    let middle = from_pivot(2.0, -0.5);
    assert!(
        shift.at.abs_diff_eq(middle.extend(6.6), NEAR),
        "{} is not {middle}",
        shift.at
    );

    // The foot reaches to all four sides of the turned rectangle, less half the gap between caps.
    let foot: Vec<DVec2> = shift
        .points
        .iter()
        .filter(|p| p.z < 6.6 + 1e-3)
        .map(|p| p.truncate())
        .collect();
    let half = "cherry R4 2u".parse::<CapSpec>().unwrap().footprint()[2];
    let gap = 19.05 - half.x;
    assert!(gap > 0.1 && gap < 0.6);
    for (side, corners) in [
        (right, [(3.0, -1.0), (3.0, 0.0)]),
        (-right, [(1.0, -1.0), (1.0, 0.0)]),
        (down, [(1.0, 0.0), (3.0, 0.0)]),
        (-down, [(1.0, -1.0), (3.0, -1.0)]),
    ] {
        let reach = range(foot.iter().map(|p| p.dot(side))).1;
        for (x, y) in corners {
            near(reach, from_pivot(x, y).dot(side) - gap);
        }
    }
}

#[test]
fn equal_caps_share_a_mesh_and_equal_shapes_their_triangles() {
    let keys = json!([
        {"x": 0, "y": 0, "row": "R1", "style": "alpha", "legend": "1"},
        {"x": 1, "y": 0, "row": "R1", "style": "alpha", "legend": "2"},
        {"x": 2, "y": 0, "row": "R1", "style": "alpha", "legend": "2"},
        {"x": 3, "y": 0, "row": "R1", "style": "metal", "legend": "3"},
        {"x": 4, "y": 0, "row": "R1", "style": "metal", "legend": "4", "window": true},
    ]);
    let styles = json!({"styles": {
        "alpha": {"cap": "Chalk", "legend": "Slate"},
        "metal": {"cap": "Rust", "legend": "Slate"},
    }});
    let folder = project(&[
        ("keyset.json", keyset(styles)),
        ("kits/base.json", kit("Base", &keys)),
    ]);
    let keyset = Keyset::load(folder.path()).unwrap();
    let seat =
        |x: usize, legend: &str| json!({"x": x, "y": 0, "row": "R1", "accepted_legends": [legend]});
    let seats = [
        seat(0, "1"),
        seat(1, "2"),
        seat(2, "2"),
        seat(3, "3"),
        seat(4, "4"),
    ];
    let file = json!({"schema_version": 1, "name": "Row", "seats": seats});
    let file: LayoutFile = serde_json::from_value(file).unwrap();
    let layout = Layout::new(&file, "row.json", ProfileId::Cherry).unwrap();
    let placed = place(&keyset, &layout, None);
    let write = || scene::glb(&placed, layout.stand(layout.pins()), Detail::Normal).unwrap();
    let file = write();
    assert!(file == write(), "the same caps are the same file");
    let (json, nodes) = read(&file);

    let names: Vec<&str> = nodes.iter().map(|node| node.name.as_str()).collect();
    assert_eq!(names, ["base.1", "base.2", "base.2.2", "base.3", "base.4"]);
    let meshes: Vec<usize> = nodes.iter().map(|node| node.mesh).collect();
    assert_eq!(meshes, [0, 0, 0, 1, 2]);
    let names: Vec<&Value> = json["meshes"]
        .as_array()
        .unwrap()
        .iter()
        .map(|m| &m["name"])
        .collect();
    assert_eq!(
        names,
        [
            "cherry R1 1u alpha",
            "cherry R1 1u metal",
            "cherry R1 1u window metal"
        ]
    );

    let surface = |mesh: usize, n: usize| &json["meshes"][mesh]["primitives"][n];
    assert_eq!(surface(0, 0)["attributes"], surface(1, 0)["attributes"]);
    assert_eq!(surface(0, 0)["indices"], surface(1, 0)["indices"]);
    // Four lists for the plain cap, and for each part of the one with a window.
    assert_eq!(json["accessors"].as_array().unwrap().len(), 12);
    let used: BTreeSet<usize> = json["meshes"]
        .as_array()
        .unwrap()
        .iter()
        .flat_map(|mesh| mesh["primitives"].as_array().unwrap())
        .flat_map(|surface| {
            let attributes = surface["attributes"].as_object().unwrap().values();
            attributes
                .chain([&surface["indices"]])
                .map(int)
                .collect::<Vec<_>>()
        })
        .collect();
    assert_eq!(used.len(), 12, "and none that nothing shows");

    let materials = json["materials"].as_array().unwrap();
    let look = |n: usize| {
        let material = &materials[n];
        let pbr = &material["pbrMetallicRoughness"];
        (
            material["name"].as_str().unwrap(),
            pbr["baseColorFactor"].clone(),
            pbr["metallicFactor"].as_f64().unwrap(),
        )
    };
    let colour = |style: usize| {
        let [r, g, b] = keyset.styles[style].cap.linear_rgb;
        json!([r, g, b, 1.0])
    };
    assert_eq!(look(0), ("alpha", colour(0), 0.0));
    let (name, base, metallic) = look(1);
    assert_eq!((name, base), ("metal", colour(1)));
    assert!(metallic > 0.0);
    assert_eq!(look(2).0, "clear");
    assert_eq!(materials.len(), 3);
}

#[test]
fn a_manifests_matrix_is_a_list_of_rows() {
    let quarter = DAffine3::from_rotation_z(std::f64::consts::FRAC_PI_2);
    let matrix = DAffine3::from_translation(DVec3::new(19.05 * 3.0, -0.0, 7.0)) * quarter;
    let expected = [
        [0.0, -1.0, 0.0, 57.15],
        [1.0, 0.0, 0.0, 0.0],
        [0.0, 0.0, 1.0, 7.0],
        [0.0, 0.0, 0.0, 1.0],
    ];
    assert_eq!(rows(matrix), expected);
    let text = serde_json::to_string(&rows(matrix)).unwrap();
    assert!(!text.contains("-0.0"), "{text}");
}

#[test]
fn a_case_goes_where_its_caps_go() {
    // A box round the plate from its top down by 20 mm, and 10 mm further at the back: the caps
    // stand as before, and the box on the desk.
    let layout = Layout::load(&"example:hhkb-7u".parse().unwrap(), ProfileId::Cherry).unwrap();
    let (width, depth) = (15.0 * PITCH, 5.0 * PITCH);
    let corners = [
        (0.0, 0.0, -30.0),
        (width, 0.0, -30.0),
        (0.0, -depth, -20.0),
        (width, -depth, -20.0),
    ];
    let corners = corners.map(DVec3::from);
    let (on_case, on_pins) = (layout.stand(corners), layout.stand(layout.pins()));
    let (lowest, _) = range(corners.iter().map(|p| on_case.transform_point3(*p).z));
    near(lowest, 0.0);
    assert_eq!(on_case.matrix3, on_pins.matrix3);
    let lifted = on_case.translation - on_pins.translation;
    assert!(
        lifted.truncate().length() < 1e-9 && lifted.z > 10.0,
        "{lifted}"
    );
}
