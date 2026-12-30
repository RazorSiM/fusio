//! Mesh files, read back by a small reader that shares no code with the writers.
//!
//! What a file holds must be the solids of the mesh it was made from: every triangle in its place
//! and the right way round, no seam open, and nothing in the file that is not used.

use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::path::Path;

use fusio_core::mesh::export::gltf::{self, Material, Point, Surface};
use fusio_core::mesh::export::{MeshFormat, glb, obj, stl};
use fusio_core::mesh::{CapMesh, Corner, Detail, Slot, build};
use fusio_core::profile::ProfileId;
use fusio_core::profile::spec::{CapSpec, catalogue};
use glam::{DVec2, DVec3};
use rayon::prelude::*;
use serde_json::{Value, json};

/// How far a point in a file may be from where it is in the mesh, in mm: half the distance between
/// two numbers of single precision, 10u from the middle, and what a reader's own maths adds.
const NEAR: f64 = 8e-6;

fn mesh(name: &str, detail: Detail) -> CapMesh {
    build(&name.parse::<CapSpec>().unwrap().resolve(), detail).unwrap()
}

/// Every cap of the catalogue, and compounds of sizes that nobody makes.
fn caps() -> Vec<String> {
    let odd = [
        "R5 10u bar window",
        "R0 9.37x3u nub window",
        "R2 1.33x1.7u bar window",
        "R1 3.21u stepped window",
        "R4 9.99u convex bar window",
        "R3 7.77x2.9u releg",
    ];
    let caps = ProfileId::ALL.iter().copied().flat_map(catalogue);
    let caps = caps.map(|cap| cap.to_string());
    caps.chain(odd.map(|name| format!("cherry {name}")))
        .collect()
}

/// A corner of a face as a file has it, in millimetres with z up and v to the back.
#[derive(Debug, Clone, Copy)]
struct Read {
    at: DVec3,
    normal: DVec3,
    uv: DVec2,
}

/// The faces of one material, or of a whole file that has none.
#[derive(Debug)]
struct Part {
    material: String,
    faces: Vec<Vec<Read>>,
}

fn int(value: &Value) -> usize {
    value.as_u64().and_then(|n| n.try_into().ok()).unwrap()
}

/// The two chunks of a `.glb` file.
struct Glb<'a> {
    json: Value,
    binary: &'a [u8],
}

impl<'a> Glb<'a> {
    fn open(file: &'a [u8]) -> Self {
        let word = |at: usize| u32::from_le_bytes(file[at..at + 4].try_into().unwrap()) as usize;
        assert_eq!(&file[..4], b"glTF");
        assert_eq!([word(4), word(8)], [2, file.len()]);
        let (text, rest) = file[20..].split_at(word(12));
        assert_eq!(&file[16..20], b"JSON");
        let binary = &rest[8..];
        assert_eq!(&rest[4..8], b"BIN\0");
        assert_eq!(word(20 + text.len()), binary.len());
        assert_eq!([text.len() % 4, binary.len() % 4], [0, 0]);
        let json = serde_json::from_slice(text).unwrap();
        Self { json, binary }
    }

    fn list(&self, name: &str) -> &[Value] {
        self.json[name].as_array().unwrap()
    }

    fn primitives(&self) -> impl Iterator<Item = &Value> {
        let meshes = self.list("meshes").iter();
        meshes.flat_map(|mesh| mesh["primitives"].as_array().unwrap())
    }

    /// The bytes that an accessor's view covers.
    fn bytes(&self, accessor: usize) -> &[u8] {
        let view = int(&self.list("accessors")[accessor]["bufferView"]);
        let view = &self.list("bufferViews")[view];
        &self.binary[int(&view["byteOffset"])..][..int(&view["byteLength"])]
    }

    /// The numbers of an accessor: `width` for each of its elements.
    fn numbers(&self, accessor: &Value, width: usize, target: u32) -> Vec<f64> {
        let place = int(accessor);
        let accessor = &self.list("accessors")[place];
        let view = &self.list("bufferViews")[int(&accessor["bufferView"])];
        assert_eq!(view["target"], target);
        assert_eq!(accessor["type"], ["SCALAR", "VEC2", "VEC3"][width - 1]);
        let bytes = self.bytes(place);
        let numbers: Vec<f64> = match int(&accessor["componentType"]) {
            5126 => floats(bytes),
            5123 => {
                let shorts = bytes.chunks(2).map(|b| u16::from_le_bytes([b[0], b[1]]));
                shorts.map(f64::from).collect()
            }
            5125 => {
                let longs = bytes
                    .chunks(4)
                    .map(|b| u32::from_le_bytes(b.try_into().unwrap()));
                longs.map(f64::from).collect()
            }
            other => panic!("unknown component type {other}"),
        };
        assert_eq!(numbers.len(), int(&accessor["count"]) * width);
        numbers
    }

    /// The triangles of a primitive, back in Fusio's frame.
    fn part(&self, primitive: &Value) -> Part {
        let attributes = &primitive["attributes"];
        let positions = self.numbers(&attributes["POSITION"], 3, 34962);
        let normals = self.numbers(&attributes["NORMAL"], 3, 34962);
        let uvs = self.numbers(&attributes["TEXCOORD_0"], 2, 34962);
        let count = positions.len() / 3;
        assert_eq!([normals.len() / 3, uvs.len() / 2], [count; 2]);

        let accessor = &self.list("accessors")[int(&attributes["POSITION"])];
        for axis in 0..3 {
            let along = || positions.iter().skip(axis).step_by(3).copied();
            let ends = [along().reduce(f64::min), along().reduce(f64::max)];
            let told = ["min", "max"].map(|end| accessor[end][axis].as_f64());
            assert_eq!(told, ends);
        }

        // What an importer does: y up becomes z up, metres become millimetres, v turns round.
        let upright = |numbers: &[f64], i: usize| {
            let [x, y, z] = [0, 1, 2].map(|axis| numbers[3 * i + axis]);
            DVec3::new(x, -z, y)
        };
        let vertices: Vec<_> = (0..count)
            .map(|i| Read {
                at: upright(&positions, i) * 1000.0,
                normal: upright(&normals, i),
                uv: DVec2::new(uvs[2 * i], 1.0 - uvs[2 * i + 1]),
            })
            .collect();
        let key =
            |v: &Read| [v.at, v.normal, v.uv.extend(0.0)].map(|v| v.to_array().map(f64::to_bits));
        let distinct: HashSet<_> = vertices.iter().map(key).collect();
        assert_eq!(distinct.len(), count, "a vertex is there twice");

        let indices = self.numbers(&primitive["indices"], 1, 34963);
        let indices: Vec<_> = indices.iter().map(|i| *i as usize).collect();
        let drawn: BTreeSet<_> = indices.iter().copied().collect();
        assert!(drawn.into_iter().eq(0..count), "every vertex is drawn");
        assert_eq!(indices.len() % 3, 0);
        assert!(primitive.get("mode").is_none(), "triangles are the default");
        let triangles = indices.chunks(3);
        let material = &self.list("materials")[int(&primitive["material"])];
        Part {
            material: material["name"].as_str().unwrap().to_owned(),
            faces: triangles
                .map(|t| t.iter().map(|i| vertices[*i]).collect())
                .collect(),
        }
    }
}

fn floats(bytes: &[u8]) -> Vec<f64> {
    let floats = bytes
        .chunks(4)
        .map(|b| f32::from_le_bytes(b.try_into().unwrap()));
    floats.map(f64::from).collect()
}

/// The primitives of a `.glb` file. Checks everything about the file that the glTF specification
/// asks for, and that it holds nothing that is not used.
fn read_glb(file: &[u8]) -> (Value, Vec<Part>) {
    let glb = Glb::open(file);
    let generator = format!("fusio {}", fusio_core::VERSION);
    assert_eq!(
        glb.json["asset"],
        json!({ "version": "2.0", "generator": generator })
    );
    assert_eq!(
        glb.json["buffers"],
        json!([{ "byteLength": glb.binary.len() }])
    );

    // The views follow each other, with nothing between them but padding.
    let mut end = 0;
    for view in glb.list("bufferViews") {
        let start = int(&view["byteOffset"]);
        assert_eq!(start, usize::next_multiple_of(end, 4));
        assert!(glb.binary[end..start].iter().all(|byte| *byte == 0));
        end = start + int(&view["byteLength"]);
    }
    assert_eq!(end.next_multiple_of(4), glb.binary.len());

    let accessors = glb.primitives().flat_map(|primitive| {
        let attributes = primitive["attributes"].as_object().unwrap().values();
        attributes.chain([&primitive["indices"]]).map(int)
    });
    let mut accessors: Vec<_> = accessors.collect();
    accessors.sort_unstable();
    assert!(accessors.into_iter().eq(0..glb.list("accessors").len()));
    let views = glb.list("accessors").iter().map(|a| int(&a["bufferView"]));
    assert!(views.eq(0..glb.list("bufferViews").len()));

    let parts = glb
        .primitives()
        .map(|primitive| glb.part(primitive))
        .collect();
    (glb.json, parts)
}

/// The groups of an `.obj` file.
fn read_obj(file: &str) -> Vec<Part> {
    let mut lists: BTreeMap<&str, Vec<DVec3>> = BTreeMap::new();
    let mut parts: Vec<Part> = Vec::new();
    let mut group = "";
    for line in file.lines() {
        let (word, rest) = line.split_once(' ').unwrap();
        match word {
            "#" | "o" => {}
            "v" | "vt" | "vn" => {
                assert!(!rest.split(' ').any(|n| n == "-0"), "{line}");
                let mut numbers = rest
                    .split(' ')
                    .map(|n| f64::from(n.parse::<f32>().unwrap()));
                let mut next = || numbers.next();
                let (x, y) = (next().unwrap(), next().unwrap());
                let z = if word == "vt" { 0.0 } else { next().unwrap() };
                assert_eq!(next(), None);
                lists.entry(word).or_default().push(DVec3::new(x, y, z));
            }
            "g" => group = rest,
            "usemtl" => {
                assert_eq!(rest, group);
                parts.push(Part {
                    material: rest.to_owned(),
                    faces: Vec::new(),
                });
            }
            "f" => {
                let corner = |text: &str| {
                    let places: Vec<usize> = text.split('/').map(|i| i.parse().unwrap()).collect();
                    let [v, vt, vn] = places[..] else {
                        panic!("a corner is a position, a UV and a normal")
                    };
                    let normal = lists["vn"][vn - 1];
                    assert!((normal.length() - 1.0).abs() < 1e-6, "{normal}");
                    Read {
                        at: lists["v"][v - 1],
                        normal,
                        uv: lists["vt"][vt - 1].truncate(),
                    }
                };
                let face = rest.split(' ').map(corner).collect();
                parts.last_mut().unwrap().faces.push(face);
            }
            _ => panic!("unknown statement {line}"),
        }
    }
    parts
}

/// The triangles of an `.stl` file. The normal of a triangle's corners is that of the triangle.
fn read_stl(file: &[u8]) -> Vec<Vec<Read>> {
    assert!(!file.starts_with(b"solid"), "it looks like a text file");
    let count = u32::from_le_bytes(file[80..84].try_into().unwrap());
    assert_eq!(file.len(), 84 + 50 * count as usize);
    let triangle = |record: &[u8]| {
        assert_eq!(record[48..], [0, 0]);
        let (numbers, _) = record.as_chunks();
        let numbers: Vec<f64> = numbers
            .iter()
            .map(|b| f32::from_le_bytes(*b).into())
            .collect();
        let [normal, a, b, c] = [0, 3, 6, 9].map(|i| DVec3::from_slice(&numbers[i..]));
        assert!(normal.abs_diff_eq((b - a).cross(c - a).normalize(), 1e-6));
        let uv = DVec2::ZERO;
        [a, b, c].map(|at| Read { at, normal, uv }).to_vec()
    };
    file[84..].chunks(50).map(triangle).collect()
}

/// Checks that faces close round solids once points in the same place are one.
fn assert_closed(what: &str, faces: &[Vec<Read>]) {
    let mut edges = HashSet::new();
    for face in faces {
        for (i, from) in face.iter().enumerate() {
            let to = face[(i + 1) % face.len()];
            let edge = [from.at, to.at].map(|at| at.to_array().map(f64::to_bits));
            assert_ne!(edge[0], edge[1], "{what}: an edge has collapsed");
            assert!(edges.insert(edge), "{what}: an edge is there twice");
        }
    }
    let open = edges.iter().filter(|[a, b]| !edges.contains(&[*b, *a]));
    assert_eq!(open.count(), 0, "{what}: open edges");
}

/// Checks that faces are those of a list of polygons of the mesh, given as places in its corners.
fn assert_same(what: &str, mesh: &CapMesh, faces: &[Vec<Read>], expected: &[Vec<u32>]) {
    assert_eq!(faces.len(), expected.len(), "{what}");
    for (face, corners) in faces.iter().zip(expected) {
        assert_eq!(face.len(), corners.len(), "{what}");
        for (read, corner) in face.iter().zip(corners) {
            let at = mesh.position(*corner);
            assert!(
                read.at.abs_diff_eq(at, NEAR),
                "{what}: {read:?} not at {at}"
            );
        }
    }
}

/// Checks that corners look as they do in the mesh, and that every triangle still faces the way
/// its normals say.
fn assert_looks(what: &str, mesh: &CapMesh, faces: &[Vec<Read>], expected: &[Vec<u32>]) {
    for (face, corners) in faces.iter().zip(expected) {
        for (read, corner) in face.iter().zip(corners) {
            let Corner { normal, uv, .. } = mesh.corners[*corner as usize];
            assert!(read.normal.abs_diff_eq(normal, 1e-7), "{what}: {read:?}");
            assert!(read.uv.abs_diff_eq(uv, 1e-6), "{what}: {read:?}");
        }
        if let [a, b, c] = face[..] {
            let across = (b.at - a.at).cross(c.at - a.at).normalize();
            let turned = face.iter().map(|corner| corner.normal.dot(across));
            assert!(turned.fold(1.0, f64::min) > 0.0, "{what}: {face:?}");
        }
    }
}

fn bounds(faces: &[Vec<Read>]) -> [DVec3; 2] {
    let points = || faces.iter().flatten().map(|corner| corner.at);
    [
        points().reduce(DVec3::min).unwrap(),
        points().reduce(DVec3::max).unwrap(),
    ]
}

/// The volume that triangles enclose.
fn volume(faces: &[Vec<Read>]) -> f64 {
    let six_times = |t: &Vec<Read>| t[0].at.dot(t[1].at.cross(t[2].at));
    faces.iter().map(six_times).sum::<f64>() / 6.0
}

#[test]
fn every_cap_comes_back_from_every_format() {
    let caps = caps();
    let all: Vec<_> = caps
        .iter()
        .flat_map(|name| [Detail::Normal, Detail::Fine].map(|detail| (name, detail)))
        .collect();
    all.par_iter().for_each(|(name, detail)| {
        let mesh = mesh(name, *detail);
        let triangles = mesh.triangles();
        let slots = [(Slot::Cap, "keycap"), (Slot::Clear, "clear")];
        let slots = slots.map(|(slot, material)| {
            let triangles = triangles.iter();
            let triangles = triangles.filter(|t| mesh.faces[t.face as usize].slot == slot);
            let triangles: Vec<_> = triangles.map(|t| t.corners.to_vec()).collect();
            let faces = mesh.faces.iter().filter(|f| f.slot == slot);
            let faces: Vec<_> = faces
                .map(|f| (f.first..f.first + f.sides).collect::<Vec<_>>())
                .collect();
            (material, triangles, faces)
        });
        let slots: Vec<_> = slots.iter().filter(|slot| !slot.1.is_empty()).collect();
        let cap: CapSpec = name.parse().unwrap();
        assert_eq!(slots.len() == 2, !cap.resolve().clear.is_empty());

        let (json, parts) = read_glb(&glb(name, cap.profile(), &mesh));
        assert_eq!(json["scenes"][0]["nodes"], json!([0]));
        assert_eq!(json["nodes"], json!([{ "name": name, "mesh": 0 }]));
        assert_eq!(parts.len(), slots.len());
        for (part, (material, triangles, _)) in parts.iter().zip(&slots) {
            let what = format!("{name} {detail:?} glb {material}");
            assert_eq!(part.material, *material);
            assert_same(&what, &mesh, &part.faces, triangles);
            assert_looks(&what, &mesh, &part.faces, triangles);
            assert_closed(&what, &part.faces);
        }
        let whole: Vec<_> = parts.into_iter().flat_map(|part| part.faces).collect();

        let parts = read_obj(&obj(name, &mesh));
        assert_eq!(parts.len(), slots.len());
        for (part, (material, _, faces)) in parts.iter().zip(&slots) {
            let what = format!("{name} {detail:?} obj {material}");
            assert_eq!(part.material, *material);
            assert_same(&what, &mesh, &part.faces, faces);
            assert_looks(&what, &mesh, &part.faces, faces);
            assert_closed(&what, &part.faces);
        }
        let polygons: Vec<_> = parts.into_iter().flat_map(|part| part.faces).collect();

        let solids = read_stl(&stl(name, &mesh));
        let triangles: Vec<_> = triangles.iter().map(|t| t.corners.to_vec()).collect();
        assert_same(name, &mesh, &solids, &triangles);
        assert_closed(name, &solids);
        for (face, corners) in solids.iter().zip(&triangles) {
            let faces_out = corners
                .iter()
                .all(|c| mesh.corners[*c as usize].normal.dot(face[0].normal) > 0.0);
            assert!(faces_out, "{name} {detail:?} stl: {face:?}");
        }

        for (format, faces) in [("glb", &whole), ("obj", &polygons), ("stl", &solids)] {
            let ([min, max], [low, high]) = (bounds(faces), mesh.bounds());
            assert!(
                min.abs_diff_eq(low, NEAR) && max.abs_diff_eq(high, NEAR),
                "{name} {detail:?} {format}: {min} to {max} is not {low} to {high}"
            );
        }
        for faces in [&whole, &solids] {
            assert!((volume(faces) / mesh.volume() - 1.0).abs() < 1e-6, "{name}");
        }
    });
}

const RED: [f64; 4] = [1.0, 0.0, 0.0, 1.0];

fn paint(name: &str, base_colour: [f64; 4]) -> Material {
    Material {
        name: name.to_owned(),
        base_colour,
        metallic: 1.0,
        roughness: 0.25,
    }
}

/// `count` triangles that share no point, side by side and facing up.
fn triangles(count: u32) -> Vec<[Point; 3]> {
    let point = |x: f64, y: f64| Point {
        at: DVec3::new(x, y, 3.0),
        normal: DVec3::Z,
        uv: DVec2::new(0.25, 0.75),
    };
    let triangle =
        |i| [(0.0, 2.0), (0.5, 2.0), (0.0, 2.5)].map(|(x, y)| point(x + f64::from(i), y));
    (0..count).map(triangle).collect()
}

#[test]
fn a_glb_is_in_metres_with_y_up_and_v_down() {
    let red = paint("red", RED);
    let file = gltf::glb(&[gltf::Mesh {
        name: "one",
        surfaces: vec![Surface {
            material: &red,
            triangles: triangles(1),
        }],
    }]);
    // The first vertex, which is at (0, 2, 3) mm.
    let glb = Glb::open(&file);
    let raw = |accessor: usize, count: usize| {
        let numbers = floats(glb.bytes(accessor));
        numbers[..count]
            .iter()
            .map(|n| *n as f32)
            .collect::<Vec<_>>()
    };
    assert_eq!(raw(0, 3), [0.0, 0.003, -0.002]);
    assert_eq!(raw(1, 3), [0.0, 1.0, 0.0]);
    assert_eq!(raw(2, 2), [0.25, 0.25]);
}

#[test]
fn the_front_left_of_a_printed_top_is_the_bottom_left_of_its_texture() {
    let cap: CapSpec = "cherry R3 1u".parse().unwrap();
    let rect = cap.top_rect();
    let (_, parts) = read_glb(&glb(
        "cap",
        ProfileId::Cherry,
        &mesh("cherry R3 1u", Detail::Normal),
    ));
    let mut printed = 0;
    for corner in parts[0]
        .faces
        .iter()
        .flatten()
        .filter(|c| c.uv.x > -0.005 && c.uv.y > -0.005)
    {
        let place = DVec2::new(
            rect.x0 + corner.uv.x * rect.width(),
            rect.y0 + corner.uv.y * rect.height(),
        );
        assert!(place.abs_diff_eq(corner.at.truncate(), 1e-5), "{corner:?}");
        printed += 1;
    }
    assert!(printed > 1000);
}

#[test]
fn meshes_share_materials_and_empty_surfaces_are_left_out() {
    let (red, glass) = (paint("red", RED), paint("glass", [1.0, 1.0, 1.0, 0.3]));
    let surface = |material, count| Surface {
        material,
        triangles: triangles(count),
    };
    let file = gltf::glb(&[
        gltf::Mesh {
            name: "case",
            surfaces: vec![surface(&red, 0), surface(&glass, 1), surface(&red, 2)],
        },
        gltf::Mesh {
            name: "plate",
            surfaces: vec![surface(&red, 3)],
        },
    ]);
    let (json, parts) = read_glb(&file);
    let parts: Vec<_> = parts
        .iter()
        .map(|p| (p.material.as_str(), p.faces.len()))
        .collect();
    assert_eq!(parts, [("glass", 1), ("red", 2), ("red", 3)]);
    assert_eq!(json["meshes"][0]["primitives"].as_array().unwrap().len(), 2);
    assert_eq!(json["scenes"][0]["nodes"], json!([0, 1]));
    assert_eq!(json["nodes"][1]["name"], "plate");
    assert_eq!(json["nodes"][1]["mesh"], 1);
    assert_eq!(
        json["materials"],
        json!([
            {
                "name": "glass",
                "pbrMetallicRoughness": {
                    "baseColorFactor": [1.0, 1.0, 1.0, 0.3],
                    "metallicFactor": 1.0,
                    "roughnessFactor": 0.25,
                },
                "alphaMode": "BLEND",
            },
            {
                "name": "red",
                "pbrMetallicRoughness": {
                    "baseColorFactor": [1.0, 0.0, 0.0, 1.0],
                    "metallicFactor": 1.0,
                    "roughnessFactor": 0.25,
                },
                "alphaMode": "OPAQUE",
            },
        ])
    );
}

#[test]
fn indices_are_short_while_they_fit() {
    let red = paint("red", RED);
    // The last of 65535 vertices is number 65534. One triangle more on two of them needs 65535,
    // which is not for use.
    let most = triangles(21845);
    let [a, _, c] = most[0];
    let left = Point {
        at: a.at - DVec3::X,
        ..a
    };
    let too_many = [&most[..], &[[left, a, c]]].concat();
    for (triangles, kind) in [(most, 5123), (too_many, 5125)] {
        let count = triangles.len();
        let file = gltf::glb(&[gltf::Mesh {
            name: "many",
            surfaces: vec![Surface {
                material: &red,
                triangles,
            }],
        }]);
        let (json, parts) = read_glb(&file);
        assert_eq!(json["accessors"][3]["componentType"], kind);
        assert_eq!(parts[0].faces.len(), count);
    }
}

#[test]
fn an_obj_keeps_the_quads() {
    let mesh = mesh("cherry R3 1u", Detail::Normal);
    let parts = read_obj(&obj("cap", &mesh));
    let quads = parts[0].faces.iter().filter(|face| face.len() == 4).count();
    assert_eq!(quads, mesh.faces.len() - 1, "all but the underside");
}

#[test]
fn a_viewer_shows_the_gloss_of_the_profile() {
    let roughness = |name: &str| {
        let profile = name.parse::<CapSpec>().unwrap().profile();
        let (json, _) = read_glb(&glb(name, profile, &mesh(name, Detail::Normal)));
        let look = &json["materials"][0]["pbrMetallicRoughness"];
        look["roughnessFactor"].as_f64().unwrap()
    };
    assert!(roughness("sa R3 1u") < roughness("cherry R3 1u") - 0.1);
}

#[test]
fn the_same_cap_is_the_same_file() {
    for name in ["cherry R3 1.75u stepped window", "cherry R1 1u releg"] {
        for format in MeshFormat::ALL {
            let profile = name.parse::<CapSpec>().unwrap().profile();
            let write = || format.encode(name, profile, &mesh(name, Detail::Normal));
            assert!(write() == write(), "{name} {format}");
        }
    }
}

#[test]
fn an_extension_names_the_format() {
    for (path, format) in [
        ("cap.glb", MeshFormat::Glb),
        ("a.stl/cap.OBJ", MeshFormat::Obj),
        ("/x/cap.v2.Stl", MeshFormat::Stl),
    ] {
        assert_eq!(MeshFormat::of(Path::new(path)), Ok(format));
    }
    for path in ["cap.ply", "cap", ".glb", "a.glb/cap"] {
        let problem = MeshFormat::of(Path::new(path)).unwrap_err();
        assert_eq!(problem.code, "unknown-mesh-format");
        assert_eq!(problem.file, path);
        assert!(problem.message.ends_with("(one of: glb, obj, stl)"));
    }
}
