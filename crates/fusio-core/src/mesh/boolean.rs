//! Compound caps: their parts joined by exact booleans, with the exact normals of the parts.
//!
//! The parts are meshed on their own, see [`super::quad`], and joined by Manifold, which returns
//! triangles. Each of those lies on one triangle of one part and knows which: the triangles that go
//! in have ids that come out again. So a corner's normal and UV are read off the very triangle that
//! it was cut from. No search for the nearest part is needed, which could end up on the wrong side
//! of a seam.

use glam::{DVec2, DVec3};
use kurbo::Rect;
use manifold3d::{CsgError, Manifold, MeshGL64, MeshGL64Options};

use super::quad::{self, CapMesh, Corner, Detail, Face, Flaw, Slot, Triangle};
use crate::FusioError;
use crate::profile::params::{Op, Part, ResolvedCap, Solid};

/// Why a cap has no mesh.
#[derive(Debug, thiserror::Error)]
pub enum MeshError {
    /// A part is not a closed solid, or the solver gave up.
    #[error("the parts of the cap cannot be joined: {0}")]
    Join(#[from] CsgError),
    /// The parts were joined into something that is not the surface of a solid, or into nothing.
    #[error("the parts of the cap do not join into a solid ({} flaws)", .0.len())]
    Unsound(Vec<Flaw>),
}

impl From<MeshError> for FusioError {
    fn from(error: MeshError) -> Self {
        Self::runtime(error.to_string())
    }
}

/// Joined parts are tidied up to this share of their size, 10 nm for a 1u cap: vertices that are
/// closer together are welded, and thinner triangles are merged into their neighbours. An exact
/// boolean leaves slivers of any size, some so thin that rounding to single precision would turn
/// them over.
const PRECISION: f64 = 1e-6;

/// The mesh of a cap that is made of several solids, in triangles.
pub(super) fn compound(cap: &ResolvedCap, detail: Detail) -> Result<CapMesh, MeshError> {
    let mut mesh = CapMesh::default();
    for (parts, slot) in [(&cap.body, Slot::Cap), (&cap.clear, Slot::Clear)] {
        if parts.is_empty() {
            continue;
        }
        let mut join = Join::new(detail, cap.top_rect);
        let legend = (slot == Slot::Cap).then_some(cap.legend);
        let joined = join.list(parts, legend)?;
        let tidy = joined.with_precision(PRECISION).remove_degenerates();
        tidy.status()?;
        let piece = join.read(&tidy.to_meshgl64(), slot);
        let flaws = piece.flaws();
        if !flaws.is_empty() {
            return Err(MeshError::Unsound(flaws));
        }
        append(&mut mesh, piece);
    }
    Ok(mesh)
}

/// Adds a separate piece to a mesh.
fn append(mesh: &mut CapMesh, piece: CapMesh) {
    let vertices = mesh.positions.len() as u32;
    let corners = mesh.corners.len() as u32;
    mesh.positions.extend(piece.positions);
    mesh.corners
        .extend(piece.corners.into_iter().map(|c| Corner {
            vertex: c.vertex + vertices,
            ..c
        }));
    mesh.faces.extend(piece.faces.into_iter().map(|f| Face {
        first: f.first + corners,
        ..f
    }));
}

/// A place on the surface of a part.
#[derive(Debug, Clone, Copy)]
struct Place {
    at: DVec3,
    normal: DVec3,
    uv: DVec2,
}

/// The parts of one piece on their way through the solver.
struct Join {
    detail: Detail,
    top_rect: Rect,
    /// How many parts have been meshed.
    parts: u32,
    /// The triangle of a part that each face id stands for.
    sources: Vec<[Place; 3]>,
}

impl Join {
    fn new(detail: Detail, top_rect: Rect) -> Self {
        Self {
            detail,
            top_rect,
            parts: 0,
            sources: Vec::new(),
        }
    }

    /// Parts joined in order. `legend` is the place in the list of the part with the legend.
    fn list(&mut self, parts: &[Part], legend: Option<usize>) -> Result<Manifold, MeshError> {
        let mut joined = Manifold::empty();
        for (i, part) in parts.iter().enumerate() {
            let solid = self.solid(&part.solid, legend == Some(i))?;
            joined = match part.op {
                Op::Union => joined.union(&solid),
                Op::Difference => joined.difference(&solid),
                Op::Intersect => joined.intersection(&solid),
            };
        }
        Ok(joined)
    }

    /// One solid, with the legend on it if it is `printed`.
    fn solid(&mut self, solid: &Solid, printed: bool) -> Result<Manifold, MeshError> {
        let print = printed.then_some(self.top_rect);
        let mesh = match solid {
            // The legend is on a tree's base.
            Solid::Tree(parts) => return self.list(parts, printed.then_some(0)),
            Solid::Cap(params) => quad::cap(params, self.detail, print),
            Solid::Poly(params) => quad::poly_cap(params, self.detail, print),
            // A homing bump: the legend of the cap it stands on runs over it.
            Solid::Capsule(params) => quad::capsule(params, self.detail, Some(self.top_rect)),
            Solid::Prism(params) => quad::prism(params, self.detail),
        };
        self.hand_over(&mesh)
    }

    /// Hands a closed mesh to the solver and keeps what its faces look like.
    fn hand_over(&mut self, mesh: &CapMesh) -> Result<Manifold, MeshError> {
        let triangles = mesh.triangles();
        let mut ids = Vec::with_capacity(triangles.len());
        let mut last = None;
        for Triangle { corners, face } in &triangles {
            // The triangles of a flat face share an id, so that the solver may split the face anew.
            // The first one stands for them all, as UVs change evenly over the whole face.
            let polygon = mesh.corners_of(&mesh.faces[*face as usize]);
            let flat = polygon.iter().all(|c| c.normal == polygon[0].normal);
            if !flat || last != Some(face) {
                self.sources.push(corners.map(|corner| {
                    let Corner { normal, uv, .. } = mesh.corners[corner as usize];
                    let at = mesh.position(corner);
                    Place { at, normal, uv }
                }));
            }
            last = Some(face);
            ids.push(self.sources.len() as u64 - 1);
        }

        let positions: Vec<f64> = mesh.positions.iter().flat_map(DVec3::to_array).collect();
        let vertices: Vec<u64> = triangles
            .iter()
            .flat_map(|t| t.corners.map(|c| mesh.corners[c as usize].vertex.into()))
            .collect();
        // Any number but 0, which would mean that the part is not to be told from others.
        self.parts += 1;
        let part = [self.parts];
        let options = MeshGL64Options::new().runs(&[0], &part).face_id(&ids);
        let mesh = MeshGL64::new_with_options(&positions, 3, &vertices, options)?;
        Ok(Manifold::from_meshgl64(&mesh)?)
    }

    /// The solver's result as a mesh, with the normals and UVs of the parts.
    fn read(&self, solved: &MeshGL64, slot: Slot) -> CapMesh {
        let coordinates = solved.vert_properties();
        let (positions, _) = coordinates.as_chunks();
        let positions: Vec<_> = positions.iter().copied().map(DVec3::from_array).collect();
        let (vertices, ids) = (solved.tri_verts(), solved.face_id());
        let mut corners = Vec::with_capacity(vertices.len());
        for (run, bounds) in solved.run_index().windows(2).enumerate() {
            // What is left of a cutter is seen from its inside.
            let side = if solved.backside(run) { -1.0 } else { 1.0 };
            for i in bounds[0] as usize..bounds[1] as usize {
                let vertex = vertices[i];
                let source = &self.sources[ids[i / 3] as usize];
                let (normal, uv) = look_up(source, positions[vertex as usize]);
                corners.push(Corner {
                    vertex: vertex as u32,
                    normal: normal * side,
                    uv,
                });
            }
        }
        let faces = (0..corners.len() as u32 / 3).map(|triangle| Face {
            first: 3 * triangle,
            sides: 3,
            slot,
        });
        CapMesh {
            faces: faces.collect(),
            positions,
            corners,
        }
    }
}

/// The normal and the UV at a point of a triangle.
fn look_up([a, b, c]: &[Place; 3], at: DVec3) -> (DVec3, DVec2) {
    let (ab, ac, ap) = (b.at - a.at, c.at - a.at, at - a.at);
    let across = ab.cross(ac);
    let share = |part: DVec3| part.dot(across) / across.length_squared();
    let (to_b, to_c) = (share(ap.cross(ac)), share(ab.cross(ap)));
    let normal = a.normal + (b.normal - a.normal) * to_b + (c.normal - a.normal) * to_c;
    let uv = a.uv + (b.uv - a.uv) * to_b + (c.uv - a.uv) * to_c;
    (normal.normalize(), uv)
}
