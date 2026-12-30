//! The cap meshes of an export.

use std::collections::BTreeSet;

use glam::{BVec3, DAffine3, DVec3};
use kurbo::Rect;
use rayon::prelude::*;

use super::CAPS_FILE;
use crate::FusioError;
use crate::colour::HexColour;
use crate::material::Finish;
use crate::mesh::export::gltf::{Document, Point, cap_material, cap_triangles};
use crate::mesh::{self, CapMesh, Detail, Slot, Underside};
use crate::profile::spec::CapSpec;
use crate::schema::{self, MaterialSlot, ResolvedColour};

/// The plastic of the caps in the file, for someone who opens it in a viewer: one mesh serves caps
/// of many colours. Renderers go by the manifest.
const NEUTRAL: HexColour = HexColour::new(0xCB, 0xCB, 0xCB);

/// A cap's mesh.
pub struct Cap {
    pub spec: CapSpec,
    /// The cap's name, which is that of its mesh and its node as well.
    pub id: String,
    /// The corners of the box round it.
    pub corners: [DVec3; 8],
    top: Rect,
    /// The triangles of each slot that it has.
    slots: Vec<(Slot, Vec<[Point; 3]>)>,
}

/// The mesh of each of these caps, in their order.
pub fn build(caps: BTreeSet<CapSpec>, underside: Underside) -> Result<Vec<Cap>, FusioError> {
    let caps = caps.into_par_iter().map(|spec| {
        let mesh = mesh::of(&spec, underside, Detail::Normal)?;
        Ok(Cap {
            spec,
            id: spec.to_string(),
            corners: corners(&mesh),
            top: spec.top_rect(),
            slots: cap_triangles(&mesh),
        })
    });
    caps.collect()
}

impl Cap {
    /// The mesh as the manifest has it.
    pub fn describe(&self) -> schema::CapMesh {
        let Rect { x0, y0, x1, y1 } = self.top;
        let slots = self.slots.iter();
        schema::CapMesh {
            file: CAPS_FILE.to_owned(),
            node: self.id.clone(),
            spec: self.id.clone(),
            top_rect_mm: [x0, y0, x1, y1].map(super::tidy),
            material_slots: slots.map(|(slot, _)| (*slot).into()).collect(),
        }
    }
}

fn corners(mesh: &CapMesh) -> [DVec3; 8] {
    let points = mesh.positions.iter().copied();
    let (low, high) = points.fold((DVec3::MAX, DVec3::MIN), |(low, high), at| {
        (low.min(at), high.max(at))
    });
    [0, 1, 2, 3, 4, 5, 6, 7].map(|corner| {
        let side = |axis: u32| corner & (1 << axis) != 0;
        DVec3::select(BVec3::new(side(0), side(1), side(2)), high, low)
    })
}

/// The bytes of a `.glb` file with these caps, each in a node of its name at the origin. The
/// materials are named after their slots.
pub fn glb(caps: &[Cap]) -> Vec<u8> {
    let plastic = ResolvedColour::new(None, NEUTRAL, Finish::Solid);
    let mut document = Document::default();
    for cap in caps {
        let slots = cap.slots.iter().map(|(slot, triangles)| {
            let name = MaterialSlot::from(*slot).as_str();
            let material = cap_material(*slot, name, cap.spec.profile(), &plastic);
            (document.geometry(triangles), material)
        });
        let slots: Vec<_> = slots.collect();
        let slots: Vec<_> = slots.iter().map(|(g, m)| (g, m)).collect();
        let mesh = document.mesh(&cap.id, &slots);
        document.node(&cap.id, mesh, DAffine3::IDENTITY);
    }
    document.finish()
}
