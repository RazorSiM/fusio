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

use glam::{DAffine3, DVec2, DVec3, Vec3Swizzles};

use super::halves::{self, Halves};
use super::model::{Layout, Seat};
use super::stand::{PITCH, on_plate};
use crate::mesh::CapMesh;
use crate::mesh::export::gltf::{Document, Material, cap_triangles};
use opening::Place;
use outline::Shape;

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

/// How far the bodies of two halves are apart at least, in millimetres.
const LEAST_APART: f64 = 2.0;

/// Why no body can be made round a layout's keys.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Obstacle {
    /// There are none.
    NoKeys,
    /// The layout leans by an angle that is not in [`ANGLES`].
    Angle,
    /// The layout wants a body for each half, and there is no room for two. The halves have to move
    /// apart by so many units. `None` if no gap parts the keys into two halves.
    HalvesTooClose(Option<f64>),
}

/// The first thing that keeps a layout from having a body, `None` if it can have one. Nothing is
/// made to find that out.
#[must_use]
pub fn obstacle(layout: &Layout) -> Option<Obstacle> {
    if layout.seats.is_empty() {
        Some(Obstacle::NoKeys)
    } else if !ANGLES.contains(&layout.typing_angle_deg) {
        Some(Obstacle::Angle)
    } else if is_split(layout) {
        match halves(&places(layout)) {
            Some(halves) => apart(layout, &halves).map(|by| Obstacle::HalvesTooClose(Some(by))),
            None => Some(Obstacle::HalvesTooClose(None)),
        }
    } else {
        None
    }
}

/// Whether a layout wants a body for each half.
fn is_split(layout: &Layout) -> bool {
    layout.case.is_some_and(|case| case.split)
}

/// The left half of these keys and the right one.
fn halves(places: &[Place]) -> Option<[Vec<Place>; 2]> {
    let corners: Vec<Vec<DVec2>> = places.iter().map(|place| place.cells.concat()).collect();
    let halves = Halves::find(&corners)?;
    let side = |keys: Vec<usize>| keys.into_iter().map(|key| places[key].clone()).collect();
    Some(halves.sides.map(side))
}

/// How far two halves have to move apart to have room for a body each, in units: `None` if they
/// have it. This goes by the design as it is.
fn apart(layout: &Layout, halves: &[Vec<Place>; 2]) -> Option<f64> {
    let design = Design::default();
    let around = design.clearance - play(layout);
    let [left, right] = halves.each_ref().map(|half| {
        let edge = outline::outer_edge(&opening::corners(half, around), Shape::Follows, &design);
        shell::rounded(&edge, shell::OUTER_SEGMENTS)
    });
    let missing = -halves::gap(&opening::grown_round(&left, LEAST_APART), &right)?;
    // A step that is easy to type, and not a hair too small.
    (missing > 0.0).then(|| (missing / PITCH * 100.0).ceil() / 100.0)
}

/// How far a cap's foot stays within its cell on each side, in millimetres.
fn play(layout: &Layout) -> f64 {
    let profile = layout.seats.first().map(|seat| seat.cap.profile());
    PITCH / 2.0 - profile.unwrap_or_default().profile().foot_half(1.0, 1.0).x
}

/// The outlines of the body round a layout's keys, in the [plate's frame](super::stand). There are
/// none if an [`obstacle`] is in the way.
#[must_use]
pub fn outlines(layout: &Layout, design: &Design) -> Option<Vec<Outline>> {
    if obstacle(layout).is_some() {
        return None;
    }
    let play = play(layout);
    let piece = |places: &[Place], shape| {
        let openings = opening::openings(places, play, design);
        let corners = openings.iter().flat_map(|opening| &opening.edge);
        let corners: Vec<DVec2> = corners.map(|corner| corner.at).collect();
        let edge = outline::outer_edge(&corners, shape, design);
        Outline { edge, openings }
    };
    let places = places(layout);
    if is_split(layout) {
        let halves = halves(&places)?;
        return Some(halves.map(|half| piece(&half, Shape::Follows)).into());
    }
    let is_straight = places.iter().all(Place::is_straight);
    let shape = if is_straight {
        Shape::Box
    } else {
        Shape::FollowsInFront
    };
    Some(vec![piece(&places, shape)])
}

fn places(layout: &Layout) -> Vec<Place> {
    layout.seats.iter().map(place).collect()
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
