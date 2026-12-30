//! Mesh files: glTF 2.0 binary (`.glb`), Wavefront `.obj` and binary `.stl`.
//!
//! | File | Unit | Up | Front | UV origin | Holds |
//! | --- | --- | --- | --- | --- | --- |
//! | `.glb` | metre | +y | +z | top left | triangles, normals, UVs, preview materials |
//! | `.obj` | millimetre | +z | -y | bottom left | polygons, normals, UVs, material names |
//! | `.stl` | millimetre | +z | -y | none | triangles |
//!
//! The front is where the typist sits. The frame of `.obj` and `.stl` is Fusio's own. A `.glb` is
//! in the one that glTF prescribes, so `(x, y, z)` mm becomes `(x, z, -y) / 1000` and `(u, v)`
//! becomes `(u, 1 - v)`. Importers know that: in a program with z up a cap comes back upright, its
//! front towards -y, and its UVs run again from (0, 0) at the front left of the printed top to
//! (1, 1) at the back right.
//!
//! The clear piece of a cap, a window's insert or a relegendable cap's lid, is a closed solid of
//! its own that touches the cap nowhere. In a `.glb` and an `.obj` it has its own material. An
//! `.stl` cannot name its solids: it holds both, the cap first, and slicers can split them.
//!
//! Files hold single precision numbers, which are 8 nm apart at the far end of the widest cap. The
//! solver that joins a cap's parts leaves no triangle that thin, so none collapses or turns over.
//! The same mesh always gives the same bytes.

pub mod gltf;
mod obj;
mod stl;

use std::collections::HashMap;
use std::collections::hash_map::Entry;
use std::path::Path;

use glam::DAffine3;

use super::{CapMesh, Slot};
use crate::Diagnostic;
use crate::material::KeycapMaterials;
use crate::profile::ProfileId;
use crate::registry::{UnknownName, registry};
use crate::schema::MaterialSlot;

pub use obj::obj;
pub use stl::stl;

registry! {
    /// A kind of mesh file, named by its extension.
    pub enum MeshFormat ("mesh format") {
        /// glTF 2.0 binary: metres, y up, with normals, UVs and preview materials.
        Glb = "glb",
        /// Wavefront OBJ: millimetres, z up, with the mesh's quads, normals and UVs.
        Obj = "obj",
        /// Binary STL: millimetres, z up, triangles only.
        Stl = "stl",
    }
}

impl MeshFormat {
    /// The format that a file's extension names, in any case.
    pub fn of(path: &Path) -> Result<Self, Diagnostic> {
        let extension = path.extension().unwrap_or_default().to_string_lossy();
        extension.parse().map_err(|unknown: UnknownName| {
            let file = path.display().to_string();
            Diagnostic::new(file, "", "unknown-mesh-format", unknown.to_string())
        })
    }

    /// The bytes of a file with this mesh of a cap of `profile`, which goes by `name` in it.
    #[must_use]
    pub fn encode(self, name: &str, profile: ProfileId, mesh: &CapMesh) -> Vec<u8> {
        match self {
            Self::Glb => glb(name, profile, mesh),
            Self::Obj => obj(name, mesh).into_bytes(),
            Self::Stl => stl(name, mesh),
        }
    }
}

/// A cap as a `.glb` file with one mesh, whose node is called `name`. It has a material for each
/// [`MaterialSlot`] that the cap has, under the slot's name and in that order.
///
/// The materials are for viewers: neutral plastic of about the profile's gloss, as the colours are a
/// keyset's business and one mesh serves caps of many styles. There is no legend either. The
/// legend atlas is a mask of three inks, which glTF has no material for.
#[must_use]
pub fn glb(name: &str, profile: ProfileId, mesh: &CapMesh) -> Vec<u8> {
    let mut document = gltf::Document::default();
    let slots = gltf::cap_triangles(mesh).into_iter();
    let slots: Vec<_> = slots
        .map(|(slot, triangles)| (document.geometry(&triangles), preview(slot, profile)))
        .collect();
    let slots: Vec<_> = slots.iter().map(|(g, m)| (g, m)).collect();
    let shown = document.mesh(name, &slots);
    document.node(name, shown, DAffine3::IDENTITY);
    document.finish()
}

/// The slots of a cap, in the order files list them.
const SLOTS: [Slot; 2] = [Slot::Cap, Slot::Clear];

impl From<Slot> for MaterialSlot {
    fn from(slot: Slot) -> Self {
        match slot {
            Slot::Cap => Self::Keycap,
            Slot::Clear => Self::Clear,
        }
    }
}

/// What a slot of a profile's caps looks like in a viewer.
fn preview(slot: Slot, profile: ProfileId) -> gltf::Material {
    /// Light grey, on which the shape of the dish shows.
    const NEUTRAL: f64 = 0.6;
    /// How much of what is behind it clear plastic hides. Real transmission is an extension that
    /// not all viewers have, and in those that do not a clear lid would be opaque.
    const CLEAR_ALPHA: f64 = 0.25;

    let plastics = KeycapMaterials::of(profile);
    let (base_colour, roughness) = match slot {
        Slot::Cap => {
            // From where its texture is too fine to see.
            let abs = plastics.textured_abs;
            let roughness = abs.grain.filter(f64::INFINITY).fold_into(abs.top_roughness);
            ([NEUTRAL, NEUTRAL, NEUTRAL, 1.0], roughness)
        }
        Slot::Clear => {
            let [red, green, blue] = plastics.clear.tint.to_linear();
            ([red, green, blue, CLEAR_ALPHA], plastics.clear.roughness)
        }
    };
    gltf::Material {
        name: MaterialSlot::from(slot).to_string(),
        base_colour,
        metallic: 0.0,
        roughness,
    }
}

/// A number as files hold it. There is no negative zero, which would be equal to zero and yet print
/// differently.
fn single(number: f64) -> f32 {
    number as f32 + 0.0
}

/// Different lists of numbers, numbered from 0 as they come.
struct Distinct<const N: usize> {
    values: Vec<[f32; N]>,
    places: HashMap<[u32; N], u32>,
}

impl<const N: usize> Distinct<N> {
    fn new() -> Self {
        Self {
            values: Vec::new(),
            places: HashMap::new(),
        }
    }

    /// The place of this value in `values`, where it is put if it is new.
    fn place(&mut self, value: [f32; N]) -> u32 {
        match self.places.entry(value.map(f32::to_bits)) {
            Entry::Occupied(known) => *known.get(),
            Entry::Vacant(new) => {
                let place = self.values.len() as u32;
                self.values.push(value);
                *new.insert(place)
            }
        }
    }
}
