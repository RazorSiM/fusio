//! What an export says of the keyboards that wear a keyset's caps.

use std::collections::{BTreeSet, HashMap, HashSet};

use fusio_core::kit::keyset::Keyset;
use fusio_core::kit::templates::ProjectTemplate;
use fusio_core::layout::model::Layout;
use fusio_core::layout::stand::{PITCH, SEAT};
use fusio_core::manifest::{ATLAS_FILE, CAPS_FILE, Export, MANIFEST_FILE, Target, Underside};
use fusio_core::material::Grain;
use fusio_core::mesh::{self, Detail};
use fusio_core::profile::ProfileId;
use fusio_core::profile::spec::CapSpec;
use fusio_core::schema::{self, CapInstance, KeyboardCamera, Manifest, PlacedCamera, PlacedLayout};
use fusio_core::{FusioError, ValidationError};
use glam::{DVec2, DVec3, DVec4, Vec3Swizzles};
use serde_json::{Value, json};

#[expect(dead_code, reason = "shared with tests of broken projects")]
mod keyset_project;

use keyset_project::project;

/// The keyset made for the example board, with these placements on it and without some of its keys.
/// Its Esc is a novelty.
fn keyset(placements: &Value, without: &[&str]) -> Keyset {
    let files = ProjectTemplate::Minimal
        .files("Test", ProfileId::default())
        .unwrap();
    let files = files.into_iter().map(|(file, text)| {
        let mut json: Value = serde_json::from_str(&text).unwrap();
        if file == "keyset.json" {
            json["placements"] = placements.clone();
        } else {
            let keys = json["keys"].as_array_mut().unwrap();
            keys.retain(|key| !without.contains(&key["legend"].as_str().unwrap()));
            let esc = keys.iter_mut().find(|key| key["legend"] == "Esc");
            esc.unwrap()["art"] = json!("fusio/pour");
        }
        (file, json.to_string())
    });
    let files: Vec<(String, String)> = files.collect();
    let files: Vec<(&str, String)> = files.iter().map(|(f, t)| (f.as_str(), t.clone())).collect();
    let folder = project(&files);
    Keyset::load(folder.path()).unwrap_or_else(|problems| panic!("{problems}"))
}

fn on_example(more: &Value) -> Value {
    let mut placement = json!({"layout": "example:hhkb-7u", "kits": ["base"]});
    merge(&mut placement, more);
    placement
}

fn merge(object: &mut Value, more: &Value) {
    let more = more.as_object().unwrap().clone();
    object.as_object_mut().unwrap().extend(more);
}

/// A layout file with two keys, one in front of the other, that says nothing about a case.
fn two_keys() -> Value {
    json!({"schema_version": 1, "name": "Two", "typing_angle_deg": 0,
        "seats": [{"x": 3, "y": 9, "row": "R4", "accepted_legends": ["A"]},
                  {"x": 3, "y": 10, "row": "R4", "accepted_legends": ["B"]}]})
}

/// A keyset with a placement on each of these layout files, with a cap for every seat.
fn on_layouts(layouts: &[(&str, Value)]) -> Keyset {
    let file = |name: &str| format!("{name}.json");
    let placements = layouts.iter().map(|(name, _)| {
        let placement = json!({"layout": file(name), "kits": ["base"], "fill": "alpha"});
        ((*name).to_owned(), placement)
    });
    let placements = Value::Object(placements.collect());
    let base = json!([keyset_project::key(0.0, "A")]);
    let mut files = vec![
        (
            "keyset.json".to_owned(),
            keyset_project::keyset(json!({"placements": placements})),
        ),
        (
            "kits/base.json".to_owned(),
            keyset_project::kit("Base", &base),
        ),
    ];
    let layouts = layouts.iter();
    files.extend(layouts.map(|(name, layout)| (file(name), layout.to_string())));
    let files: Vec<(&str, String)> = files.iter().map(|(f, t)| (f.as_str(), t.clone())).collect();
    let folder = project(&files);
    Keyset::load(folder.path()).unwrap_or_else(|problems| panic!("{problems}"))
}

/// A keyboard for which the kit lacks a letter that nothing else prints and the only spacebar.
fn with_made_up_caps() -> Keyset {
    let placements = json!({"desk": on_example(&json!({"fill": "accent"}))});
    keyset(&placements, &["Q", "Space"])
}

fn export(keyset: &Keyset, target: Target) -> Export {
    Export::new(keyset, target, Underside::Closed, "0".repeat(64)).unwrap()
}

fn problems(keyset: &Keyset, target: Target) -> Vec<String> {
    match Export::new(keyset, target, Underside::Closed, "0".repeat(64)) {
        Err(FusioError::Validation(problems)) => {
            let problems = problems.diagnostics.iter();
            problems
                .map(|p| format!("{} {} {}", p.file, p.path, p.code))
                .collect()
        }
        other => panic!("{other:?}"),
    }
}

fn stand(matrix: &[[f64; 4]; 4], point: DVec3) -> DVec3 {
    let [x, y, z, _] = matrix.map(|row| DVec4::from(row).dot(point.extend(1.0)));
    DVec3::new(x, y, z)
}

fn direction(matrix: &[[f64; 4]; 4], axis: DVec3) -> DVec3 {
    stand(matrix, axis) - stand(matrix, DVec3::ZERO)
}

fn bytes<'a>(export: &'a Export, name: &str) -> &'a [u8] {
    let file = export.files.iter().find(|file| file.name == name);
    &file.unwrap_or_else(|| panic!("no {name}")).bytes
}

/// The JSON of a `.glb` file, and what is left of the file: its binary part.
fn parts(file: &[u8]) -> (Value, &[u8]) {
    let length = u32::from_le_bytes(file[12..16].try_into().unwrap()) as usize;
    let (json, rest) = file[20..].split_at(length);
    (serde_json::from_slice(json).unwrap(), &rest[8..])
}

fn gltf(export: &Export, name: &str) -> Value {
    parts(bytes(export, name)).0
}

fn int(value: &Value) -> usize {
    value.as_u64().unwrap().try_into().unwrap()
}

/// The points of a node that stands at its file's origin, in millimetres with z up.
fn points_of(export: &Export, name: &str, node: &str) -> Vec<DVec3> {
    let (json, binary) = parts(bytes(export, name));
    let nodes = json["nodes"].as_array().unwrap();
    let node = nodes.iter().find(|n| n["name"] == node).unwrap();
    assert!(node.get("matrix").is_none());
    let surfaces = json["meshes"][int(&node["mesh"])]["primitives"].as_array();
    let views = surfaces.unwrap().iter().map(|surface| {
        let accessor = &json["accessors"][int(&surface["attributes"]["POSITION"])];
        &json["bufferViews"][int(&accessor["bufferView"])]
    });
    let bytes = views.flat_map(|view| {
        let view = &binary[int(&view["byteOffset"])..][..int(&view["byteLength"])];
        view.chunks(12)
    });
    let points = bytes.map(|point| {
        let [x, y, z] = [0, 4, 8].map(|at| {
            let number = f32::from_le_bytes(point[at..at + 4].try_into().unwrap());
            f64::from(number) * 1000.0
        });
        DVec3::new(x, -z, y)
    });
    points.collect()
}

fn node_names(gltf: &Value) -> Vec<&str> {
    let nodes = gltf["nodes"].as_array().unwrap().iter();
    nodes.map(|node| node["name"].as_str().unwrap()).collect()
}

fn file_names(export: &Export) -> Vec<&str> {
    export.files.iter().map(|file| file.name.as_str()).collect()
}

#[test]
fn every_seat_has_a_cap_that_is_all_there() {
    let keyset = with_made_up_caps();
    let export = export(&keyset, Target::All);
    let manifest = &export.manifest;
    let [desk] = manifest.placements.as_slice() else {
        panic!("one placement")
    };
    assert_eq!(
        (desk.name.as_str(), desk.layout.as_str()),
        ("desk", "HHKB 7u")
    );
    assert!((desk.typing_angle_deg - 6.0).abs() < 1e-12);
    assert_eq!(desk.caps.len(), 60);

    let names: HashSet<_> = desk.caps.iter().map(|cap| &cap.name).collect();
    assert_eq!(names.len(), 60);
    let models = gltf(&export, CAPS_FILE);
    let nodes: BTreeSet<_> = node_names(&models).into_iter().collect();
    assert_eq!(nodes, manifest.meshes.names().collect());
    for cap in &desk.caps {
        assert!(manifest.meshes.contains(&cap.mesh), "{}", cap.mesh);
        assert!(manifest.styles.contains(&cap.style));
        assert_eq!(cap.unit_rect, None);
        assert_eq!(cap.legend_uv.is_none(), cap.legend == "Space");
    }

    // What the placement made up is in no kit, and yet in the atlas and among the meshes.
    let made_up = desk.caps.iter().filter(|cap| cap.kit.is_none());
    let made_up: Vec<_> = made_up
        .map(|cap| (cap.name.as_str(), cap.mesh.as_str(), cap.style.as_str()))
        .collect();
    assert_eq!(
        made_up,
        [
            ("fill.Q", "cherry R2 1u", "accent"),
            ("fill.Space", "cherry R4 7u convex", "accent")
        ]
    );
    let sheet = manifest.kit_sheet.as_ref().unwrap();
    assert_eq!(sheet.caps.len(), 58);
    assert!(
        sheet
            .caps
            .iter()
            .all(|cap| cap.mesh != "cherry R4 7u convex")
    );
    let place = |cap: &CapInstance| cap.legend_uv.map(|uv| uv.atlas.map(f64::to_bits));
    let on_sheet: HashSet<_> = sheet.caps.iter().filter_map(place).collect();
    for cap in &desk.caps {
        let own = cap.name == "fill.Q" || cap.name == "fill.Space";
        assert_eq!(
            place(cap).is_some_and(|uv| on_sheet.contains(&uv)),
            !own,
            "{}",
            cap.name
        );
    }

    // A cap of a kit is the one on the kit sheet, wherever it is.
    let by_name: HashMap<_, _> = sheet.caps.iter().map(|cap| (&cap.name, cap)).collect();
    let esc = desk.caps.iter().find(|cap| cap.legend == "Esc").unwrap();
    let flat = by_name[&esc.name];
    assert_eq!(esc.art.as_deref(), Some("fusio/pour"));
    assert!(esc.inks.is_some());
    let there = CapInstance {
        matrix: flat.matrix,
        unit_rect: flat.unit_rect,
        ..esc.clone()
    };
    assert_eq!(there, *flat);
}

#[test]
fn caps_stand_on_a_leaning_plate_as_in_the_file_for_people() {
    let export = export(&with_made_up_caps(), Target::All);
    let desk = &export.manifest.placements[0];
    let (sin, cos) = 6_f64.to_radians().sin_cos();
    let (up, back) = (DVec3::new(0.0, -sin, cos), DVec3::new(0.0, cos, sin));
    for cap in &desk.caps {
        assert!(direction(&cap.matrix, DVec3::X).distance(DVec3::X) < 1e-6);
        assert!(direction(&cap.matrix, DVec3::Y).distance(back) < 1e-6);
        assert!(direction(&cap.matrix, DVec3::Z).distance(up) < 1e-6);
    }
    let at = |legend: &str| {
        let cap = desk.caps.iter().find(|cap| cap.legend == legend).unwrap();
        stand(&cap.matrix, DVec3::ZERO)
    };
    assert!((at("S") - at("A")).distance(DVec3::X * 19.05) < 1e-6);
    let a_row_back = back * 19.05 - DVec3::X * 0.25 * 19.05;
    assert!((at("Q") - at("A")).distance(a_row_back) < 1e-6);

    let model = gltf(&export, "layout_desk.glb");
    let caps = desk.caps.iter().map(|cap| (cap.name.as_str(), cap.matrix));
    let case = desk.case.as_ref().unwrap();
    let parts: Vec<_> = caps.chain([(case.node.as_str(), case.matrix)]).collect();
    let names: Vec<_> = parts.iter().map(|(name, _)| *name).collect();
    assert_eq!(node_names(&model), names);
    for (node, (name, own)) in model["nodes"].as_array().unwrap().iter().zip(parts) {
        // Column by column, in metres with y up.
        let matrix: Vec<f64> = serde_json::from_value(node["matrix"].clone()).unwrap();
        let place = DVec3::new(matrix[12], -matrix[14], matrix[13]) * 1000.0;
        assert!(place.distance(stand(&own, DVec3::ZERO)) < 1e-4, "{name}");
    }
}

/// All points of a keyboard, where they stand.
fn on_desk(export: &Export, desk: &PlacedLayout) -> Vec<DVec3> {
    let mut meshes = HashMap::new();
    let caps = desk.caps.iter().flat_map(|cap| {
        let mesh = meshes.entry(&cap.mesh).or_insert_with(|| {
            let spec: CapSpec = cap.mesh.parse().unwrap();
            mesh::build(&spec.resolve(), Detail::Normal).unwrap()
        });
        let points = mesh.positions.iter();
        points
            .map(|point| stand(&cap.matrix, *point))
            .collect::<Vec<_>>()
    });
    let case = desk.case.iter().flat_map(|case| {
        let points = points_of(export, &case.file, &case.node).into_iter();
        points.map(|point| stand(&case.matrix, point))
    });
    caps.chain(case).collect()
}

/// Where a point is in the camera's picture, from 0 at its left and bottom to 1.
fn in_picture(camera: &PlacedCamera, point: DVec3) -> DVec2 {
    let eye = stand(&camera.matrix, DVec3::ZERO);
    let axes = [DVec3::X, DVec3::Y, DVec3::Z].map(|axis| direction(&camera.matrix, axis));
    let [width, height] = camera.size_px.map(f64::from);
    let sensor = DVec2::new(1.0, height / width) * camera.sensor_width_mm;
    let [x, y, z] = axes.map(|axis| axis.dot(point - eye));
    assert!(z < 0.0, "it is in front of the camera");
    DVec2::new(x, y) / -z * camera.lens_mm / sensor + 0.5
}

#[test]
fn the_case_stands_on_the_desk_with_the_caps_in_it() {
    let placements = json!({"desk": on_example(&json!({})), "away": on_example(&json!({}))});
    let export = export(&keyset(&placements, &[]), Target::All);
    let [away, desk] = export.manifest.placements.as_slice() else {
        panic!("two placements")
    };
    let case = desk.case.as_ref().unwrap();
    assert_eq!(case.file, "case_desk.glb");
    assert_eq!(node_names(&gltf(&export, &case.file)), [case.node.as_str()]);
    // Another keyboard on the same layout has the same case, in a file of its own.
    let other = away.case.as_ref().unwrap();
    assert_eq!(other.file, "case_away.glb");
    assert_eq!(other.matrix, case.matrix);
    assert_eq!(bytes(&export, &other.file), bytes(&export, &case.file));

    let points = points_of(&export, &case.file, &case.node);
    let heights = points.iter().map(|point| stand(&case.matrix, *point).z);
    let lowest = heights.fold(f64::INFINITY, f64::min);
    assert!(lowest.abs() < 1e-4, "{lowest} mm over the desk");

    // In the frame of the case, whose origin is that of the layout, every cap is on its switch.
    let layout = Layout::load(&"example:hhkb-7u".parse().unwrap(), ProfileId::Cherry).unwrap();
    let origin = stand(&case.matrix, DVec3::ZERO);
    let axes = [DVec3::X, DVec3::Y, DVec3::Z].map(|axis| direction(&case.matrix, axis));
    for (cap, seat) in desk.caps.iter().zip(&layout.seats) {
        let from_origin = stand(&cap.matrix, DVec3::ZERO) - origin;
        let at = DVec3::from(axes.map(|axis| axis.dot(from_origin)));
        let middle = seat.rect.center();
        let switch = DVec3::new(middle.x * PITCH, -middle.y * PITCH, SEAT);
        assert!(at.distance(switch) < 1e-6, "{}: {at}", cap.name);
    }

    // All round, there is more of the case than of the caps.
    let caps = PlacedLayout {
        case: None,
        ..desk.clone()
    };
    let sides = |points: Vec<DVec3>| {
        let points = points.into_iter().map(Vec3Swizzles::xy);
        points.fold((DVec2::MAX, DVec2::MIN), |(low, high), at| {
            (low.min(at), high.max(at))
        })
    };
    let (caps, all) = (
        sides(on_desk(&export, &caps)),
        sides(on_desk(&export, desk)),
    );
    assert!(all.0.cmplt(caps.0).all() && all.1.cmpgt(caps.1).all());
}

#[test]
fn the_camera_has_the_whole_keyboard_with_air_round_it() {
    /// The least air on each side, as a share of the picture.
    const AIR: f64 = 0.08;
    /// The points are from a file, where they are rounded.
    const ROUNDING: f64 = 1e-6;
    let two = |more: &Value| {
        let mut board = two_keys();
        merge(&mut board, more);
        on_layouts(&[("two", board)])
    };
    let from = KeyboardCamera::ALL.iter().map(|camera| {
        let placement = on_example(&json!({"camera": camera}));
        (camera.to_string(), placement)
    });
    let from = keyset(&Value::Object(from.collect()), &[]);
    let boards = [
        (from, true),
        (two(&json!({})), true),
        (two(&json!({"case": false})), false),
    ];
    let boards = boards.map(|(keyset, has_case)| (export(&keyset, Target::Layout), has_case));
    let desks = boards.iter().flat_map(|(export, has_case)| {
        let desks = export.manifest.placements.iter();
        desks.map(move |desk| (export, desk, *has_case))
    });
    let mut seen_from = Vec::new();
    for (export, desk, has_case) in desks {
        seen_from.push(desk.name.as_str());
        assert_eq!(desk.case.is_some(), has_case);
        let case_file = format!("case_{}.glb", desk.name);
        assert_eq!(file_names(export).contains(&&*case_file), has_case);
        let camera = &desk.camera;
        assert_eq!(camera.size_px, [3840, 2160]);
        assert!((camera.lens_mm - 85.0).abs() < 1e-12);
        assert!((camera.sensor_width_mm - 36.0).abs() < 1e-12);

        let points = on_desk(export, desk);
        let seen = points.iter().map(|point| in_picture(camera, *point));
        let low = seen.clone().reduce(DVec2::min).unwrap();
        let high = seen.reduce(DVec2::max).unwrap();
        let least = low.min_element().min((1.0 - high).min_element());
        // The camera goes by the boxes round the caps, which are a little wider at the top.
        assert!(
            (AIR - ROUNDING..AIR + 0.02).contains(&least),
            "{}: {low} {high}",
            desk.name
        );

        // Level, over the typist's side and looking down.
        let [right, up, backwards] =
            [DVec3::X, DVec3::Y, DVec3::Z].map(|axis| direction(&camera.matrix, axis));
        assert!(right.z.abs() < 1e-9 && up.z > 0.0);
        assert!(right.cross(up).distance(backwards) < 1e-6);
        assert!(backwards.y < 0.0 && backwards.z > 0.5);

        let least = points.iter().copied().reduce(DVec3::min).unwrap();
        let most = points.iter().copied().reduce(DVec3::max).unwrap();
        let middle = (least + most) / 2.0;
        let eye = stand(&camera.matrix, DVec3::ZERO);
        let depth = (eye - middle).dot(backwards);
        let pixel_um = depth / camera.lens_mm * camera.sensor_width_mm / 3840.0 * 1000.0;
        let filter = Grain::default().filter(pixel_um);
        let mut layers = filter.bump_scale.iter().zip(camera.grain_filter.bump_scale);
        assert!(layers.all(|(want, got)| (want - got).abs() < 0.005));
    }
    assert_eq!(seen_from, ["front", "high", "left", "right", "two", "two"]);
}

#[test]
fn a_placement_says_where_its_camera_stands() {
    let placements = json!({
        "usual": on_example(&json!({})),
        "right": on_example(&json!({"camera": "right"})),
        "left": on_example(&json!({"camera": "left"})),
        "high": on_example(&json!({"camera": "high"})),
        "front": on_example(&json!({"camera": "front"})),
    });
    let export_of = |placements: &Value| export(&keyset(placements, &[]), Target::Layout);
    let export = export_of(&placements);
    let of = |name: &str| {
        let mut placements = export.manifest.placements.iter();
        placements.find(|placed| placed.name == name).unwrap()
    };
    // How far it stands to the right of the typist and how far it looks down, in degrees.
    let angles = |name: &str| {
        let backwards = direction(&of(name).camera.matrix, DVec3::Z);
        let aside = backwards.x.atan2(-backwards.y).to_degrees();
        [aside, backwards.z.asin().to_degrees()].map(f64::round)
    };
    assert_eq!(angles("right"), [15.0, 42.0]);
    assert_eq!(angles("left"), [-24.0, 44.0]);
    assert_eq!(angles("high"), [-16.0, 55.0]);
    assert_eq!(angles("front"), [0.0, 56.0]);
    assert_eq!(of("usual").camera, of("right").camera);
    // Only the camera is another one.
    let left = PlacedLayout {
        name: "right".to_owned(),
        camera: of("right").camera.clone(),
        case: of("right").case.clone(),
        ..of("left").clone()
    };
    assert_eq!(left, *of("right"));

    let several = json!({"desk": on_example(&json!({"camera": ["front", "left"]}))});
    let several = export_of(&several);
    let desk = &several.manifest.placements[0];
    assert_eq!(
        desk.camera,
        of("front").camera,
        "whoever takes one picture takes the first"
    );
    let cameras: Vec<_> = desk
        .cameras
        .iter()
        .map(|one| (&*one.name, &one.camera))
        .collect();
    assert_eq!(
        cameras,
        [("front", &of("front").camera), ("left", &of("left").camera)]
    );
    assert!(
        of("left").cameras.is_empty(),
        "a manifest with one camera is as it was"
    );
}

#[test]
fn every_layout_that_can_have_a_case_has_one_of_its_own() {
    let with = |more: Value| {
        let mut board = two_keys();
        merge(&mut board, &more);
        board
    };
    let mut turned = two_keys();
    merge(
        &mut turned["seats"][1],
        &json!({"rotation_deg": 12, "rx": 3, "ry": 10}),
    );
    let export = export(
        &on_layouts(&[
            ("plain", two_keys()),
            ("same", two_keys()),
            ("dark", with(json!({"case": {"colour": "#30343A"}}))),
            ("leaning", with(json!({"typing_angle_deg": 8}))),
            ("none", with(json!({"case": false}))),
            ("steep", with(json!({"typing_angle_deg": 30}))),
            ("turned", turned),
        ]),
        Target::Layout,
    );
    let cased = export.manifest.placements.iter();
    let cased: Vec<_> = cased.filter(|placed| placed.case.is_some()).collect();
    let names: Vec<_> = cased.iter().map(|placed| placed.name.as_str()).collect();
    assert_eq!(names, ["dark", "leaning", "plain", "same", "turned"]);
    let files = file_names(&export).into_iter();
    let files: Vec<_> = files.filter(|name| name.starts_with("case_")).collect();
    let of_cased: Vec<_> = names
        .iter()
        .map(|name| format!("case_{name}.glb"))
        .collect();
    assert_eq!(files, of_cased);

    let case = |name: &str| bytes(&export, &format!("case_{name}.glb"));
    assert_eq!(case("plain"), case("same"));
    let look = |name: &str| parts(case(name)).0["materials"][0].clone();
    assert_ne!(look("plain"), look("dark"));
    // Only the colour is another one.
    assert_eq!(parts(case("plain")).1, parts(case("dark")).1);
    assert_ne!(parts(case("plain")).1, parts(case("leaning")).1);

    for placed in cased {
        let points = on_desk(&export, placed);
        let lowest = points.iter().map(|point| point.z).fold(f64::MAX, f64::min);
        assert!(lowest.abs() < 1e-4, "{}: {lowest}", placed.name);
        let case = placed.case.as_ref().unwrap();
        if placed.name == "turned" {
            // Its second key is far from the first.
            continue;
        }
        let points = points_of(&export, &case.file, &case.node).into_iter();
        let points = points.map(|point| stand(&case.matrix, point).truncate());
        let (low, high) = points.fold((DVec2::MAX, DVec2::MIN), |(low, high), at| {
            (low.min(at), high.max(at))
        });
        // 8 mm of frame round a key and two, less what the walls lean in.
        let size = high - low;
        assert!((34.0..36.0).contains(&size.x), "{}: {size}", placed.name);
        assert!((53.0..55.5).contains(&size.y), "{}: {size}", placed.name);
    }
}

#[test]
fn the_cases_of_two_halves_are_one_part_of_the_file() {
    let mut halves = two_keys();
    merge(&mut halves["seats"][1], &json!({"x": 6, "y": 9}));
    halves["case"] = json!({"split": true});
    let export = export(&on_layouts(&[("halves", halves)]), Target::Layout);
    let desk = &export.manifest.placements[0];
    let case = desk.case.as_ref().unwrap();
    assert_eq!(node_names(&gltf(&export, &case.file)), ["case"]);
    let points = points_of(&export, &case.file, &case.node);
    // Nothing is between the two, and both stand on the desk.
    let middle = 5.0 * PITCH;
    assert!(points.iter().all(|at| (at.x - middle).abs() > 10.0));
    for side in [-1.0, 1.0] {
        let half = points.iter().filter(|at| (at.x - middle) * side > 0.0);
        let lowest = half.map(|at| stand(&case.matrix, *at).z);
        assert!(lowest.fold(f64::MAX, f64::min).abs() < 1e-4);
    }
}

#[test]
fn a_target_has_only_what_it_needs() {
    let keyset = with_made_up_caps();
    let [kits, layout, all] =
        [Target::Kits, Target::Layout, Target::All].map(|target| export(&keyset, target));
    assert_eq!(file_names(&kits), [ATLAS_FILE, CAPS_FILE, MANIFEST_FILE]);
    let with_desk = [
        ATLAS_FILE,
        CAPS_FILE,
        "case_desk.glb",
        "layout_desk.glb",
        MANIFEST_FILE,
    ];
    assert_eq!(file_names(&layout), with_desk);
    assert_eq!(file_names(&all), with_desk);
    assert!(kits.manifest.placements.is_empty() && kits.manifest.kit_sheet.is_some());
    assert!(layout.manifest.kit_sheet.is_none());
    assert_eq!(
        all.manifest.kit_sheet.as_ref().map(|s| s.caps.len()),
        Some(58)
    );

    let made_up = "cherry R4 7u convex";
    let has_it = [&kits, &layout, &all].map(|export| export.manifest.meshes.contains(made_up));
    assert_eq!(has_it, [false, true, true]);
    let places = [&layout, &all].map(|export| {
        let caps = export.manifest.placements[0].caps.iter();
        caps.map(|cap| (cap.name.clone(), cap.matrix))
            .collect::<Vec<_>>()
    });
    assert_eq!(places[0], places[1]);
    assert_eq!(all, export(&keyset, Target::All), "the same every time");

    let schema = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../schema/manifest.schema.json"
    );
    let schema: Value = serde_json::from_slice(&std::fs::read(schema).unwrap()).unwrap();
    let validator = jsonschema::draft202012::new(&schema).unwrap();
    for export in [layout, all] {
        let text = std::str::from_utf8(&export.files.last().unwrap().bytes).unwrap();
        let document: Value = serde_json::from_str(text).unwrap();
        let errors: Vec<_> = validator.iter_errors(&document).collect();
        assert!(errors.is_empty(), "{errors:#?}");
        let mut problems = ValidationError::new();
        let read: Option<Manifest> = schema::read(text, MANIFEST_FILE, &mut problems);
        assert_eq!(read, Some(export.manifest), "{problems}");
    }
}

#[test]
fn a_seat_without_a_cap_is_a_problem() {
    let placements = json!({"desk": on_example(&json!({})), "to.go": on_example(&json!({}))});
    let holes = keyset(&placements, &["Q", "Space"]);
    for target in [Target::Layout, Target::All] {
        assert_eq!(
            problems(&holes, target),
            [
                "keyset.json placements.desk missing-cap",
                "keyset.json placements.desk missing-cap",
                "keyset.json placements[\"to.go\"] missing-cap",
                "keyset.json placements[\"to.go\"] missing-cap",
            ]
        );
    }
    // The kits are none the worse for it.
    assert_eq!(export(&holes, Target::Kits).files.len(), 3);
    let none = keyset(&json!({}), &[]);
    assert_eq!(
        problems(&none, Target::Layout),
        ["keyset.json placements no-placements"]
    );
    assert_eq!(export(&none, Target::All), export(&none, Target::Kits));
}
