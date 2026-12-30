//! A keyboard's caps on their seats, as a `.glb`.

use std::collections::{BTreeSet, HashMap};

use glam::DAffine3;
use rayon::prelude::*;

use super::place::Placed;
use crate::mesh::export::gltf::{Document, Geometry, MeshId, cap_material, cap_triangles};
use crate::mesh::{self, Detail, MeshError, Slot, Underside};
use crate::profile::spec::CapSpec;

/// The caps as a `.glb` file. `stand` leads from the plate's frame to the file's, see
/// [`Layout::stand`](super::model::Layout::stand).
///
/// It has a node for each cap, under its name and in the order of the seats. Caps that are the same
/// in the same style share a mesh, and those in another style its triangles. The materials show
/// each style's plastic in a viewer; there are no legends, see [`crate::mesh::export::glb`].
pub fn glb(placed: &Placed, stand: DAffine3, detail: Detail) -> Result<Vec<u8>, MeshError> {
    let mut document = Document::default();
    add_caps(&mut document, placed, stand, Underside::Closed, detail)?;
    Ok(document.finish())
}

/// Add the caps to a file that may hold more, such as the case under them.
pub fn add_caps(
    document: &mut Document,
    placed: &Placed,
    stand: DAffine3,
    underside: Underside,
    detail: Detail,
) -> Result<(), MeshError> {
    let caps: BTreeSet<CapSpec> = placed.caps.iter().map(|worn| worn.cap).collect();
    let caps: Vec<CapSpec> = caps.into_iter().collect();
    let made = caps.par_iter().map(|cap| mesh::of(cap, underside, detail));
    let made: Vec<_> = made.collect();
    let mut geometries: HashMap<CapSpec, Vec<(Slot, Geometry)>> = HashMap::new();
    for (cap, mesh) in caps.into_iter().zip(made) {
        let slots = cap_triangles(&mesh?).into_iter();
        let slots = slots.map(|(slot, triangles)| (slot, document.geometry(&triangles)));
        geometries.insert(cap, slots.collect());
    }
    let mut meshes: HashMap<(CapSpec, &str), MeshId> = HashMap::new();
    for worn in &placed.caps {
        let style = worn.style.as_ref();
        let mesh = *meshes
            .entry((worn.cap, style.name.as_str()))
            .or_insert_with(|| {
                let slots = geometries[&worn.cap].iter().map(|(slot, geometry)| {
                    let profile = worn.cap.profile();
                    let material = cap_material(*slot, &style.name, profile, &style.cap);
                    (geometry, material)
                });
                let slots: Vec<_> = slots.collect();
                let slots: Vec<_> = slots.iter().map(|(g, m)| (*g, m)).collect();
                document.mesh(&format!("{} {}", worn.cap, style.name), &slots)
            });
        document.node(&worn.name, mesh, stand * worn.seat.on_plate());
    }
    Ok(())
}
