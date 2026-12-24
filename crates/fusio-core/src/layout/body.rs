//! Bodies: the solid round a keyboard's keys, which holds their switches and stands on the desk.
//!
//! A body is an original design: one piece with a level top round the caps, and a plate sunk so deep
//! that the top hides their feet. [`Design`] has all its numbers, and an [`Outline`] says how far it
//! reaches and where it is open. [`outlines`] works them out from a layout: what is no key is body.
//! [`Body::new`] makes the solid from them, and [`Plan::new`] what a drawing from above needs.

mod design;
mod opening;
mod outline;
mod shell;

use std::ops::RangeInclusive;

use glam::{DAffine3, DVec3, Vec3Swizzles};

use super::model::{Layout, Seat};
use super::stand::{PITCH, on_plate};
use crate::mesh::CapMesh;
use crate::mesh::export::gltf::{Document, Material, cap_triangles};
use opening::Place;

pub use design::{Design, Edge};
pub use outline::{Corner, Opening, Outline, Ring};
pub use shell::{Plan, Well};

/// The typing angles that a body can have, in degrees.
///
/// Within them, every check of a body holds. Below, the front would have to rise with the depth of the
/// keyboard, to keep the switches at the back in the body. Above, nothing breaks at once, but the
/// slant makes the roundings coarser than they are meant.
pub const ANGLES: RangeInclusive<f64> = 0.0..=15.0;

/// The least that is left of a body under the switches' pins, in millimetres.
const LEAST_FLOOR: f64 = 1.0;

/// Why no body can be made round a layout's keys.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Obstacle {
    /// There are none.
    NoKeys,
    /// The layout leans by an angle that is not in [`ANGLES`].
    Angle,
    /// Some are turned by anything but right angles: those on these seats, by their
    /// [`index`](Seat::index).
    TurnedKeys(Vec<usize>),
}

/// The first thing that keeps a layout from having a body, `None` if it can have one. Nothing is
/// made to find that out.
#[must_use]
pub fn obstacle(layout: &Layout) -> Option<Obstacle> {
    if layout.seats.is_empty() {
        return Some(Obstacle::NoKeys);
    }
    if !ANGLES.contains(&layout.typing_angle_deg) {
        return Some(Obstacle::Angle);
    }
    let turned = layout
        .seats
        .iter()
        .filter(|seat| !place(seat).is_straight());
    let turned: Vec<usize> = turned.map(|seat| seat.index).collect();
    (!turned.is_empty()).then_some(Obstacle::TurnedKeys(turned))
}

/// The outlines of the body round a layout's keys, in the [plate's frame](super::stand). There are
/// none if an [`obstacle`] is in the way.
#[must_use]
pub fn outlines(layout: &Layout, design: &Design) -> Option<Vec<Outline>> {
    if obstacle(layout).is_some() {
        return None;
    }
    let profile = layout.seats.first()?.cap.profile().profile();
    let places: Vec<Place> = layout.seats.iter().map(place).collect();
    let gap = PITCH / 2.0 - profile.foot_half(1.0, 1.0).x;
    let openings = opening::openings(&places, gap, design);
    let edge = outline::outer_edge(&openings, design);
    Some(vec![Outline { edge, openings }])
}

/// What a seat covers of the plate.
fn place(seat: &Seat) -> Place {
    let footprint = seat.footprint();
    let cells = footprint
        .cells()
        .map(|cell| cell.map(|at| on_plate(at, 0.0).xy()));
    Place {
        cells: cells.collect(),
        rotation_deg: seat.rotation_deg,
    }
}

/// How high the upper front edge has to be over the desk, so that the switches' pins end in the
/// body.
fn least_front_height(layout: &Layout, outlines: &[Outline], design: &Design) -> f64 {
    let lean = DAffine3::from_rotation_x(design.typing_angle_deg.to_radians());
    let height = |at: DVec3| lean.transform_point3(at).z;
    let corners = outlines.iter().flat_map(|outline| &outline.edge);
    let front = corners.map(|corner| corner.at.y).fold(f64::MAX, f64::min);
    let lowest = layout
        .pins()
        .map(height)
        .into_iter()
        .fold(f64::MAX, f64::min);
    let floor = design.plinth_height + LEAST_FLOOR;
    height(DVec3::new(0.0, front, design.rim)) - lowest + floor
}

/// A keyboard's body: a closed solid for each of its outlines, and their material, in the [plate's
/// frame](super::stand).
///
/// [`Layout::stand`](super::model::Layout::stand) of its [`points`](Self::points) puts it flat on
/// the desk, and the caps on it.
#[derive(Debug, Clone)]
pub struct Body {
    mesh: CapMesh,
    material: Material,
}

impl Body {
    /// The body round a layout's keys. It leans as the layout does, whatever the design says, and
    /// stands higher than the design wants if the switches need that. Some layouts have none, see
    /// [`outlines`].
    #[must_use]
    pub fn new(layout: &Layout, design: &Design) -> Option<Self> {
        let outlines = outlines(layout, design)?;
        let mut design = *design;
        design.typing_angle_deg = layout.typing_angle_deg;
        let least = least_front_height(layout, &outlines, &design);
        design.front_height = design.front_height.max(least);
        Some(Self::of(&outlines, &design))
    }

    /// The body with these outlines. If there are several, they share the plate and stand on the
    /// same desk.
    #[must_use]
    pub fn of(outlines: &[Outline], design: &Design) -> Self {
        let [red, green, blue] = design.colour.to_linear();
        Self {
            mesh: shell::build(outlines, design),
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
