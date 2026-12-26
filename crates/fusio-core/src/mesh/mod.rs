//! Keycap meshes: analytic surface, structured quads, exact booleans and file export.
//!
//! [`of`] makes the mesh of any cap, solid or hollow.

pub mod boolean;
pub mod export;
pub mod quad;
pub mod shape;
pub mod stem;

use rayon::prelude::*;

pub use boolean::MeshError;
pub use quad::{CapMesh, Corner, Detail, Face, Flaw, Slot, Triangle};

use crate::profile::params::{Hollow, ResolvedCap, Solid};
use crate::profile::spec::CapSpec;

/// What a cap is like from below.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Underside {
    /// Flat and closed, for pictures that show caps from above.
    #[default]
    Closed,
    /// Hollow, with stems and ribs, for who turns caps over.
    Hollow,
}

/// The mesh of a cap.
pub fn of(cap: &CapSpec, underside: Underside, detail: Detail) -> Result<CapMesh, MeshError> {
    match underside {
        Underside::Closed => build(&cap.resolve(), detail),
        Underside::Hollow => build_hollow(&cap.resolve(), &cap.hollow(), detail),
    }
}

/// The mesh of a solid cap: structured quads for one that is a single solid, triangles for a compound.
pub fn build(cap: &ResolvedCap, detail: Detail) -> Result<CapMesh, MeshError> {
    let print = Some(cap.top_rect);
    if let ([only], []) = (&cap.body[..], &cap.clear[..]) {
        match &only.solid {
            Solid::Cap(params) => return Ok(quad::cap(params, detail, print)),
            Solid::Poly(params) => return Ok(quad::poly_cap(params, detail, print)),
            Solid::Capsule(_) | Solid::Prism(_) | Solid::Tree(_) => {}
        }
    }
    boolean::compound(cap, &[], detail)
}

/// The mesh of a hollow cap: the cap itself, and every stem and rib as a closed solid of its own
/// that reaches into it.
///
/// The outside is that of [`build`]. A cap that is a single solid there is one of quads here too: its
/// inside is built like its outside. The inside of a compound is cut out of it.
pub fn build_hollow(
    cap: &ResolvedCap,
    hollow: &Hollow,
    detail: Detail,
) -> Result<CapMesh, MeshError> {
    let whole = match (&cap.body[..], &cap.clear[..], &hollow.insides[..]) {
        ([only], [], [inside]) => quad::hollow(&only.solid, inside, detail, Some(cap.top_rect)),
        _ => None,
    };
    let mut mesh = match whole {
        Some(mesh) => mesh,
        None => boolean::compound(cap, &hollow.insides, detail)?,
    };
    for post in &hollow.posts {
        mesh.add(stem::post(post, detail));
    }
    for rib in &hollow.ribs {
        mesh.add(stem::rib(rib, detail));
    }
    Ok(mesh)
}

/// Many caps at once, on all processor cores: what [`build`] returns for each, in order.
#[must_use]
pub fn build_all(caps: &[ResolvedCap], detail: Detail) -> Vec<Result<CapMesh, MeshError>> {
    caps.par_iter().map(|cap| build(cap, detail)).collect()
}
