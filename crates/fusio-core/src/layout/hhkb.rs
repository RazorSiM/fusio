//! The original parametric unibody HHKB 60% (7u spacebar) example board: its seats and its case.
//!
//! The case is an original design: one body with a level frame round the caps, solid blocks in the
//! two front corners that have no keys, and a plate sunk so deep that the frame hides the feet of
//! the caps. [`Design`] has all its numbers, [`Case::new`] makes the solid from them, and
//! [`Plan::new`] what a drawing from above needs.

mod design;
mod shell;

use glam::{DAffine3, DVec3};

use super::ExampleBoard;
use crate::kit::templates::KitPreset;
use crate::mesh::CapMesh;
use crate::mesh::export::gltf::{Document, Material, cap_triangles};
use crate::schema::{LayoutFile, SchemaVersion, SeatEntry};

pub use design::{Design, Edge};
pub use shell::Plan;

/// Its seats: one for each key of the kit that is made for it, in the same places.
#[must_use]
pub fn layout() -> LayoutFile {
    let seats = KitPreset::Hhkb.kit().keys.into_iter().map(|key| {
        let mut seat = SeatEntry::new(key.x, key.y, key.row, key.legend);
        (seat.w, seat.h, seat.shape) = (key.w, key.h, key.shape);
        if seat.accepted_legends == ["Win"] {
            seat.accepted_legends.push("Super".to_owned());
        }
        seat
    });
    LayoutFile {
        schema: None,
        schema_version: SchemaVersion,
        name: "HHKB 7u".to_owned(),
        typing_angle_deg: Design::default().typing_angle_deg,
        case: Some(ExampleBoard::Hhkb7u),
        seats: seats.collect(),
    }
}

/// The case: a closed solid with its material, in the [plate's frame](super::stand).
///
/// [`Layout::stand`](super::model::Layout::stand) of its [`points`](Self::points) puts it flat on
/// the desk, and the caps on it.
#[derive(Debug, Clone)]
pub struct Case {
    mesh: CapMesh,
    material: Material,
}

impl Case {
    #[must_use]
    pub fn new(design: &Design) -> Self {
        let [red, green, blue] = design.colour.to_linear();
        Self {
            mesh: shell::build(design),
            material: Material {
                name: "case".to_owned(),
                base_colour: [red, green, blue, 1.0],
                metallic: 0.0,
                roughness: design.roughness,
            },
        }
    }

    /// Its surface, with exact normals.
    #[must_use]
    pub fn mesh(&self) -> &CapMesh {
        &self.mesh
    }

    /// The vertices of its mesh.
    pub fn points(&self) -> impl Iterator<Item = DVec3> {
        self.mesh.positions.iter().copied()
    }

    /// Add it to a file, as a node of this name. `matrix` leads from the plate's frame to the
    /// file's.
    pub fn add_to(&self, document: &mut Document, name: &str, matrix: DAffine3) {
        let slots = cap_triangles(&self.mesh).into_iter();
        let surfaces: Vec<_> = slots
            .map(|(_, triangles)| (document.geometry(&triangles), &self.material))
            .collect();
        let surfaces: Vec<_> = surfaces.iter().map(|(g, m)| (g, *m)).collect();
        let mesh = document.mesh(name, &surfaces);
        document.node(name, mesh, matrix);
    }
}
