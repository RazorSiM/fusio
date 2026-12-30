//! A small glTF 2.0 writer: meshes with named materials, and the nodes that show them, in one
//! binary file.
//!
//! It takes surfaces and matrices in Fusio's frame, in millimetres with z up, and hands them over
//! in glTF's, see [`super`]. Only core features are used, so every viewer shows the same.
//!
//! [`glb`] is all it takes for meshes that each stay where they are. A [`Document`] has nodes that
//! share meshes, and meshes that share triangles:
//!
//! ```
//! use fusio_core::mesh::export::gltf::{Document, Material, Point};
//! use glam::{DAffine3, DVec2, DVec3};
//!
//! let [a, b, c] = [DVec3::ZERO, DVec3::X, DVec3::Y]
//!     .map(|at| Point { at, normal: DVec3::Z, uv: DVec2::ZERO });
//! let paint = |name: &str, base_colour| Material {
//!     name: name.to_owned(),
//!     base_colour,
//!     metallic: 0.0,
//!     roughness: 0.5,
//! };
//! let mut document = Document::default();
//! let triangle = document.geometry(&[[a, b, c]]);
//! let red = document.mesh("red", &[(&triangle, &paint("red", [1.0, 0.0, 0.0, 1.0]))]);
//! let blue = document.mesh("blue", &[(&triangle, &paint("blue", [0.0, 0.0, 1.0, 1.0]))]);
//! document.node("left", red, DAffine3::IDENTITY);
//! document.node("middle", blue, DAffine3::from_translation(DVec3::X * 2.0));
//! document.node("right", red, DAffine3::from_translation(DVec3::X * 4.0));
//! assert_eq!(&document.finish()[..4], b"glTF");
//! ```

use glam::{DAffine3, DMat3, DVec2, DVec3, DVec4};
use serde_json::{Value, json};

use super::{Distinct, SLOTS};
use crate::material::{Finish, KeycapMaterials};
use crate::mesh::{CapMesh, Corner, Slot};
use crate::profile::ProfileId;
use crate::schema::ResolvedColour;

/// A corner of a triangle, in Fusio's frame.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Point {
    /// Where it is, in millimetres, z up.
    pub at: DVec3,
    /// The unit normal of the surface.
    pub normal: DVec3,
    /// Its place in a texture, v up.
    pub uv: DVec2,
}

/// A material of the metallic-roughness model.
#[derive(Debug, Clone, PartialEq)]
pub struct Material {
    pub name: String,
    /// Linear red, green and blue, and the alpha: below 1, what is behind shows through.
    pub base_colour: [f64; 4],
    pub metallic: f64,
    /// Perceptual, 0 to 1.
    pub roughness: f64,
}

/// The triangles of a mesh that share a material, each counter-clockwise from outside.
#[derive(Debug, Clone, PartialEq)]
pub struct Surface<'a> {
    pub material: &'a Material,
    pub triangles: Vec<[Point; 3]>,
}

/// A mesh, and the node that shows it at the origin.
#[derive(Debug, Clone, PartialEq)]
pub struct Mesh<'a> {
    pub name: &'a str,
    /// Its surfaces. One without triangles is left out.
    pub surfaces: Vec<Surface<'a>>,
}

/// The bytes of a `.glb` file with these meshes. Its materials are in the order the surfaces first
/// use them.
#[must_use]
pub fn glb(meshes: &[Mesh]) -> Vec<u8> {
    let mut document = Document::default();
    for mesh in meshes {
        let surfaces = mesh.surfaces.iter().filter(|s| !s.triangles.is_empty());
        let surfaces: Vec<(Geometry, &Material)> = surfaces
            .map(|surface| (document.geometry(&surface.triangles), surface.material))
            .collect();
        let surfaces: Vec<_> = surfaces.iter().map(|(g, m)| (g, *m)).collect();
        let shown = document.mesh(mesh.name, &surfaces);
        document.node(mesh.name, shown, DAffine3::IDENTITY);
    }
    document.finish()
}

/// The triangles of each slot that a cap has, for a [`Surface`] or a [`Document`].
#[must_use]
pub fn cap_triangles(mesh: &CapMesh) -> Vec<(Slot, Vec<[Point; 3]>)> {
    let point = |corner: u32| {
        let Corner { normal, uv, .. } = mesh.corners[corner as usize];
        let at = mesh.position(corner);
        Point { at, normal, uv }
    };
    let all = mesh.triangles();
    let slots = SLOTS.into_iter().map(|slot| {
        let own = all
            .iter()
            .filter(|t| mesh.faces[t.face as usize].slot == slot);
        (slot, own.map(|t| t.corners.map(point)).collect())
    });
    slots
        .filter(|(_, triangles): &(Slot, Vec<_>)| !triangles.is_empty())
        .collect()
}

/// What a slot of a cap looks like in a viewer if the cap is of this profile and plastic. The plastic
/// goes by `name`.
#[must_use]
pub fn cap_material(
    slot: Slot,
    name: &str,
    profile: ProfileId,
    plastic: &ResolvedColour,
) -> Material {
    let neutral = super::preview(slot, profile);
    if slot == Slot::Clear {
        return neutral;
    }
    let [red, green, blue] = plastic.linear_rgb;
    let (metallic, roughness) = match plastic.finish {
        Finish::Solid => (neutral.metallic, neutral.roughness),
        Finish::Metallic => {
            let flakes = KeycapMaterials::of(profile).metallic_abs.flakes;
            (flakes.reflectance, flakes.roughness)
        }
    };
    Material {
        name: name.to_owned(),
        base_colour: [red, green, blue, 1.0],
        metallic,
        roughness,
    }
}

/// A file in the making.
#[derive(Debug, Default)]
pub struct Document {
    buffer: Buffer,
    /// In the order that meshes first use them.
    materials: Vec<Material>,
    meshes: Vec<Value>,
    nodes: Vec<Value>,
}

/// Triangles in a [`Document`], for any number of its meshes.
#[derive(Debug, Clone)]
pub struct Geometry {
    /// The places of its accessors: positions, normals, UVs and indices.
    accessors: [usize; 4],
}

/// A mesh of a [`Document`], for any number of its nodes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MeshId(usize);

impl Document {
    /// Add triangles, of which there is at least one. Each is counter-clockwise from outside.
    pub fn geometry(&mut self, triangles: &[[Point; 3]]) -> Geometry {
        self.buffer.geometry(triangles)
    }

    /// Add a mesh: triangles, each lot with its material. Equal materials are one in the file.
    pub fn mesh(&mut self, name: &str, surfaces: &[(&Geometry, &Material)]) -> MeshId {
        let surfaces = surfaces.iter().map(|(geometry, material)| {
            let known = self.materials.iter().position(|m| m == *material);
            let material = known.unwrap_or_else(|| {
                self.materials.push((*material).clone());
                self.materials.len() - 1
            });
            let [position, normal, uv, indices] = geometry.accessors;
            json!({
                "attributes": { "POSITION": position, "NORMAL": normal, "TEXCOORD_0": uv },
                "indices": indices,
                "material": material,
            })
        });
        let primitives: Vec<_> = surfaces.collect();
        self.meshes
            .push(json!({ "name": name, "primitives": primitives }));
        MeshId(self.meshes.len() - 1)
    }

    /// Show a mesh. `matrix` takes it from its own frame to where it stands, both in Fusio's
    /// millimetres.
    pub fn node(&mut self, name: &str, mesh: MeshId, matrix: DAffine3) {
        let mut node = json!({ "name": name, "mesh": mesh.0 });
        if matrix != DAffine3::IDENTITY {
            node["matrix"] = json!(node_matrix(&matrix));
        }
        self.nodes.push(node);
    }

    /// The bytes of the `.glb` file.
    #[must_use]
    pub fn finish(self) -> Vec<u8> {
        let materials: Vec<_> = self.materials.iter().map(material).collect();
        let document = json!({
            "asset": { "version": "2.0", "generator": format!("fusio {}", crate::VERSION) },
            "scene": 0,
            "scenes": [{ "nodes": (0..self.nodes.len()).collect::<Vec<_>>() }],
            "nodes": self.nodes,
            "meshes": self.meshes,
            "materials": materials,
            "accessors": self.buffer.accessors,
            "bufferViews": self.buffer.views,
            "buffers": [{ "byteLength": self.buffer.bytes.len() }],
        });
        container(document.to_string().into_bytes(), self.buffer.bytes)
    }
}

/// A `.glb` file of two chunks. Both have to be a multiple of 4 bytes long, which `binary` is.
fn container(mut json: Vec<u8>, binary: Vec<u8>) -> Vec<u8> {
    json.resize(json.len().next_multiple_of(4), b' ');
    let length = 12 + 8 + json.len() + 8 + binary.len();
    let mut file = Vec::with_capacity(length);
    file.extend(b"glTF");
    file.extend(2_u32.to_le_bytes());
    file.extend((length as u32).to_le_bytes());
    for (kind, chunk) in [(b"JSON", json), (b"BIN\0", binary)] {
        file.extend((chunk.len() as u32).to_le_bytes());
        file.extend(kind);
        file.extend(chunk);
    }
    file
}

fn material(material: &Material) -> Value {
    let alpha = material.base_colour[3];
    json!({
        "name": material.name,
        "pbrMetallicRoughness": {
            "baseColorFactor": material.base_colour,
            "metallicFactor": material.metallic,
            "roughnessFactor": material.roughness,
        },
        "alphaMode": if alpha < 1.0 { "BLEND" } else { "OPAQUE" },
    })
}

/// A direction in glTF's frame, which has y up.
fn y_up(direction: DVec3) -> DVec3 {
    DVec3::new(direction.x, direction.z, -direction.y)
}

/// A position, a normal and a UV as glTF has them.
fn vertex(point: &Point) -> [f32; 8] {
    let Point { at, normal, uv } = point;
    let (at, normal) = (y_up(*at / 1000.0), y_up(*normal));
    [
        at.x,
        at.y,
        at.z,
        normal.x,
        normal.y,
        normal.z,
        uv.x,
        1.0 - uv.y,
    ]
    .map(super::single)
}

/// A matrix as glTF has it: column by column, between places in metres with y up.
fn node_matrix(matrix: &DAffine3) -> [f64; 16] {
    let DMat3 {
        x_axis: right,
        y_axis: back,
        z_axis: up,
    } = matrix.matrix3;
    // glTF's own axes are Fusio's right, up and front.
    let columns = [
        y_up(right).extend(0.0),
        y_up(up).extend(0.0),
        y_up(-back).extend(0.0),
        y_up(matrix.translation / 1000.0).extend(1.0),
    ];
    let mut numbers = [0.0; 16];
    for (to, from) in numbers
        .iter_mut()
        .zip(columns.iter().flat_map(DVec4::to_array))
    {
        // No negative zero.
        *to = from + 0.0;
    }
    numbers
}

/// The binary chunk in the making, and what is where in it.
#[derive(Debug, Default)]
struct Buffer {
    bytes: Vec<u8>,
    views: Vec<Value>,
    /// Each has a view of its own, at the same place in the list.
    accessors: Vec<Value>,
}

impl Buffer {
    /// Adds triangles. Corners that are equal in everything become one vertex.
    fn geometry(&mut self, triangles: &[[Point; 3]]) -> Geometry {
        const VERTICES: u32 = 34962;
        const INDICES: u32 = 34963;
        const FLOAT: u32 = 5126;
        const UNSIGNED_SHORT: u32 = 5123;
        const UNSIGNED_INT: u32 = 5125;

        let mut vertices = Distinct::new();
        let corners = triangles.iter().flatten();
        let indices: Vec<u32> = corners.map(|p| vertices.place(vertex(p))).collect();
        let vertices = vertices.values;

        let mut column = |first: usize, kind: &str, width: usize| {
            let numbers = vertices.iter().flat_map(|v| &v[first..first + width]);
            let bytes = numbers.flat_map(|n| n.to_le_bytes()).collect();
            self.add(bytes, VERTICES, FLOAT, kind, vertices.len())
        };
        let position = column(0, "VEC3", 3);
        let normal = column(3, "VEC3", 3);
        let uv = column(6, "VEC2", 2);
        let of_axis = |best: fn(f32, f32) -> f32| {
            let axis = |i| vertices.iter().map(|v: &[f32; 8]| v[i]).reduce(best);
            json!([axis(0), axis(1), axis(2)])
        };
        self.accessors[position]["min"] = of_axis(f32::min);
        self.accessors[position]["max"] = of_axis(f32::max);

        // The highest index of a type is not allowed: it may mean that a strip starts over.
        let (bytes, kind) = if u16::try_from(vertices.len()).is_ok() {
            let short = indices.iter().map(|i| *i as u16);
            (short.flat_map(u16::to_le_bytes).collect(), UNSIGNED_SHORT)
        } else {
            let long = indices.iter().flat_map(|i| i.to_le_bytes());
            (long.collect(), UNSIGNED_INT)
        };
        let indices = self.add(bytes, INDICES, kind, "SCALAR", indices.len());
        Geometry {
            accessors: [position, normal, uv, indices],
        }
    }

    /// Adds a list of `count` numbers or vectors, and returns the place of its accessor.
    fn add(
        &mut self,
        bytes: Vec<u8>,
        target: u32,
        component: u32,
        kind: &str,
        count: usize,
    ) -> usize {
        let place = self.accessors.len();
        self.views.push(json!({
            "buffer": 0,
            "byteOffset": self.bytes.len(),
            "byteLength": bytes.len(),
            "target": target,
        }));
        self.accessors.push(json!({
            "bufferView": place,
            "componentType": component,
            "type": kind,
            "count": count,
        }));
        self.bytes.extend(bytes);
        // The next list, too, starts at a multiple of 4 bytes.
        self.bytes.resize(self.bytes.len().next_multiple_of(4), 0);
        place
    }
}
