//! Keycap meshes: analytic surface, structured quads, exact booleans and file export.
//!
//! [`build`] makes the mesh of any cap.

pub mod boolean;
pub mod export;
pub mod quad;
pub mod shape;

use rayon::prelude::*;

pub use boolean::MeshError;
pub use quad::{CapMesh, Corner, Detail, Face, Flaw, Slot, Triangle};

use crate::profile::params::{ResolvedCap, Solid};

/// The mesh of a cap: structured quads for one that is a single solid, triangles for a compound.
pub fn build(cap: &ResolvedCap, detail: Detail) -> Result<CapMesh, MeshError> {
    let print = Some(cap.top_rect);
    if let ([only], []) = (&cap.body[..], &cap.clear[..]) {
        match &only.solid {
            Solid::Cap(params) => return Ok(quad::cap(params, detail, print)),
            Solid::Poly(params) => return Ok(quad::poly_cap(params, detail, print)),
            Solid::Capsule(_) | Solid::Prism(_) | Solid::Tree(_) => {}
        }
    }
    boolean::compound(cap, detail)
}

/// Many caps at once, on all processor cores: what [`build`] returns for each, in order.
#[must_use]
pub fn build_all(caps: &[ResolvedCap], detail: Detail) -> Vec<Result<CapMesh, MeshError>> {
    caps.par_iter().map(|cap| build(cap, detail)).collect()
}
