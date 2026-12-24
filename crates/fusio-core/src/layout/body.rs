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

/// All that keeps a layout from having a body of this design, or one for each half if it `is_split`.
/// Nothing if it can have that. No body is made to find it out.
#[must_use]
pub fn obstacles(layout: &Layout, is_split: bool, design: &Design) -> Vec<Obstacle> {
    pieces(layout, is_split, design).err().unwrap_or_default()
}

/// What the bodies of a layout go round.
enum Pieces {
    /// All of its keys.
    Whole(Vec<Place>),
    /// Each half of them. Only their outlines say whether there is room for two.
    Halves([Outline; 2]),
}

/// What the bodies go round that a layout can have, or all that keeps it from having any.
fn pieces(layout: &Layout, is_split: bool, design: &Design) -> Result<Pieces, Vec<Obstacle>> {
    let mut obstacles = Vec::new();
    if !ANGLES.contains(&layout.typing_angle_deg) {
        obstacles.push(Obstacle::Angle);
    }
    let places: Vec<Place> = layout.seats.iter().map(place).collect();
    let pieces = if places.is_empty() {
        Err(Obstacle::NoKeys)
    } else if is_split {
        let halves = halves(&places).ok_or(Obstacle::HalvesTooClose(None));
        let outlines = halves.map(|halves| {
            let play = play(layout);
            halves.map(|half| outline(&half, Shape::Follows, play, design))
        });
        outlines.and_then(|outlines| match apart(layout, &outlines, design) {
            Some(by) => Err(Obstacle::HalvesTooClose(Some(by))),
            None => Ok(Pieces::Halves(outlines)),
        })
    } else {
        Ok(Pieces::Whole(places))
    };
    match pieces {
        Ok(pieces) if obstacles.is_empty() => Ok(pieces),
        Ok(_) => Err(obstacles),
        Err(obstacle) => {
            obstacles.push(obstacle);
            Err(obstacles)
        }
    }
}

/// The outline of the body round these keys, whose caps stay within their cells by `play`.
fn outline(places: &[Place], shape: Shape, play: f64, design: &Design) -> Outline {
    let openings = opening::openings(places, play, design);
    let corners = openings.iter().flat_map(|opening| &opening.edge);
    let corners: Vec<DVec2> = corners.map(|corner| corner.at).collect();
    let edge = outline::outer_edge(&corners, shape, design);
    Outline { edge, openings }
}

/// The left half of these keys and the right one.
fn halves(places: &[Place]) -> Option<[Vec<Place>; 2]> {
    let corners: Vec<Vec<DVec2>> = places.iter().map(|place| place.cells.concat()).collect();
    let halves = Halves::find(&corners)?;
    let side = |keys: Vec<usize>| keys.into_iter().map(|key| places[key].clone()).collect();
    Some(halves.sides.map(side))
}

/// How far two bodies have to move apart to have room beside each other, in units: `None` if they
/// have it.
///
/// Walls are straight from one end to the other, so there is room between them if there is at their
/// ends. That the keyboard leans takes both halves the same way and none nearer to the
/// other, but a design can have walls that lean out.
fn apart(layout: &Layout, halves: &[Outline; 2], design: &Design) -> Option<f64> {
    let edges = halves.each_ref().map(|half| &half.edge);
    let front = outline::front(edges);
    let design = on_the_desk(layout, front, design);
    let [left, right] = edges.map(|edge| shell::ends(edge, front, &design));
    let missing = left.iter().zip(&right).filter_map(|(left, right)| {
        let gap = halves::gap(&opening::grown_round(left, LEAST_APART), right)?;
        Some(-gap)
    });
    let missing = missing.reduce(f64::max)?;
    // A step that is easy to type, and not a hair too small.
    (missing > 0.0).then(|| (missing / PITCH * 100.0).ceil() / 100.0)
}

/// How far a cap's foot stays within its cell on each side, in millimetres.
fn play(layout: &Layout) -> f64 {
    let profile = layout.seats.first().map(|seat| seat.cap.profile());
    PITCH / 2.0 - profile.unwrap_or_default().profile().foot_half(1.0, 1.0).x
}

/// The outlines of the body round a layout's keys, in the [plate's frame](super::stand). There are
/// none if there are [`obstacles`].
#[must_use]
pub fn outlines(layout: &Layout, design: &Design) -> Option<Vec<Outline>> {
    let is_split = layout.case.is_some_and(|case| case.split);
    Some(match pieces(layout, is_split, design).ok()? {
        Pieces::Halves(halves) => halves.into(),
        Pieces::Whole(places) => {
            let shape = if places.iter().all(Place::is_straight) {
                Shape::Box
            } else {
                Shape::FollowsInFront
            };
            vec![outline(&places, shape, play(layout), design)]
        }
    })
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

/// A design for bodies round this layout that go to the front as far as `front`: they lean as the
/// layout does, and are higher if the switches need that. A body leans by no more than [`ANGLES`].
fn on_the_desk(layout: &Layout, front: f64, design: &Design) -> Design {
    let (least, most) = (*ANGLES.start(), *ANGLES.end());
    let mut design = *design;
    design.typing_angle_deg = layout.typing_angle_deg.clamp(least, most);
    let least = least_front_height(layout, front, &design);
    design.front_height = design.front_height.max(least);
    design
}

/// How high the upper front edge has to be over the desk, so that the switches' pins end in the
/// body.
fn least_front_height(layout: &Layout, front: f64, design: &Design) -> f64 {
    let lean = DAffine3::from_rotation_x(design.typing_angle_deg.to_radians());
    let height = |at: DVec3| lean.transform_point3(at).z;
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
        let front = outline::front(outlines.iter().map(|outline| &outline.edge));
        Some(Self::of(&outlines, &on_the_desk(layout, front, design)))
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
