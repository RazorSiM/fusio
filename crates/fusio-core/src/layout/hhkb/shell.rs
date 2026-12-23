//! The surface of the case: profiles swept round two outlines, with exact normals.
//!
//! The case is one closed surface. Its outside starts at the top of the frame, runs over the bevel
//! and down the wall, and round the lower edge to the underside, where a recessed plinth stands on
//! the desk. Its inside starts at the top of the frame as well and runs down into the key field to
//! the plate. Both are a [`Stop`] after another, taken all the way round an outline of rounded
//! corners. Flat polygons close what is left: the top of the frame, the plate and the base.
//!
//! What has to be parallel to the desk leans in the plate's frame, and the outer walls may lean
//! too. Neither needs more than a shear of the straight sweep, so every normal has a formula.

use std::f64::consts::{FRAC_PI_2, PI};

use glam::{DVec2, DVec3};
use kurbo::{Rect, RoundedRect};

use super::design::{Design, Edge};
use crate::layout::stand::PITCH;
use crate::mesh::quad::UNPRINTED;
use crate::mesh::shape::SurfacePoint;
use crate::mesh::{self, CapMesh, Face, Slot};
use crate::profile::ProfileId;

/// The segments of a rounded corner of the frame's outside, and of the key field's.
const OUTER_SEGMENTS: usize = 16;
const FIELD_SEGMENTS: usize = 8;
/// The segments of each of the two roundings of an edge.
const EDGE_SEGMENTS: usize = 6;

/// Where the key field's upright sides are, in units: those of the rows with 15u of keys, and in
/// between those of the front row, which is 12u wide.
const FIELD: [f64; 4] = [0.0, 1.5, 13.5, 15.0];

/// The least radius that a corner keeps however far in an outline is taken, in millimetres.
const LEAST_RADIUS: f64 = 0.2;

/// A plane that runs from left to right, which heights are measured from.
#[derive(Debug, Clone, Copy)]
struct Datum {
    /// Its height at y = 0.
    height: f64,
    /// How much it rises per millimetre to the back.
    slope: f64,
}

impl Datum {
    fn normal(self) -> DVec3 {
        DVec3::new(0.0, -self.slope, 1.0).normalize()
    }
}

/// A point of the profile that is swept round an outline.
#[derive(Debug, Clone, Copy)]
struct Stop {
    /// How far it is from the outline into the case.
    inset: f64,
    /// How far it is over a plane.
    height: f64,
    over: Datum,
    /// Which way the surface looks: 0 is up, a quarter turn out of the case, a half turn down.
    facing: f64,
}

/// A corner of an outline.
#[derive(Debug, Clone, Copy)]
struct Corner {
    /// Where it is before it is rounded.
    at: DVec2,
    radius: f64,
    /// How far the walls next to it are out per millimetre of height.
    lean: DVec2,
}

/// A corner of an outline that is walked with the case on the left hand: counter-clockwise round
/// the case, clockwise round the key field.
#[derive(Debug, Clone, Copy)]
struct Turn {
    corner: Corner,
    /// The directions out of the case, before the corner and after it.
    out: [DVec2; 2],
    /// Whether the case is within the corner, and not round it.
    convex: bool,
}

impl Turn {
    /// The surface at a stop, `t` from 0 to 1 round the corner. `top` is where a leaning wall is
    /// on the outline.
    fn point(&self, t: f64, stop: &Stop, top: f64) -> SurfacePoint {
        let Corner { at, radius, lean } = self.corner;
        let [before, after] = self.out;
        let (sin, cos) = (FRAC_PI_2 * t).sin_cos();
        let out = before * cos + after * sin;
        let side = if self.convex { 1.0 } else { -1.0 };
        // An outline that is taken in keeps the centres of its corners as long as they have a
        // radius.
        let radius = if self.convex {
            (radius - stop.inset).max(LEAST_RADIUS)
        } else {
            radius + stop.inset
        };
        let straight = at - (before + after) * (stop.inset + side * radius) + out * side * radius;

        // The wall is out by its lean times how high it is, which in turn depends on where it is.
        let Datum { height, slope } = stop.over;
        let share = 1.0 / (1.0 - slope * lean.y);
        let z = (height + stop.height + slope * (straight.y - lean.y * top)) * share;
        let at = (straight + lean * (z - top)).extend(z);

        let rising = lean.extend(1.0);
        let along = (after * cos - before * sin) * side;
        let along = along.extend(0.0) + rising * (slope * along.y * share);
        let (down, outward) = stop.facing.sin_cos();
        let down =
            (out * outward).extend(0.0) + rising * ((slope * outward * out.y - down) * share);
        SurfacePoint {
            at,
            normal: down.cross(along).normalize(),
        }
    }
}

/// The bevel from a flat to a wall, with a rounding at both ends that is tangent to its
/// neighbours. Heights are over the flat, so they are negative.
fn bevel(edge: &Edge, over: Datum) -> Vec<Stop> {
    let slope = edge.height.atan2(edge.width);
    let rest = FRAC_PI_2 - slope;
    // How far a rounding of radius 1 reaches from the bevel's ends, both ways.
    let [upper, lower] = [slope, rest].map(|turn| (turn / 2.0).tan());
    // There is always some of the rounding, and some straight bevel between the two.
    let most = edge.width.hypot(edge.height) / (upper + lower);
    let radius = edge.softness.clamp(0.02 * most, 0.98 * most);
    let (start, end) = (edge.width + radius * upper, edge.height + radius * lower);
    let share = |i: usize| i as f64 / EDGE_SEGMENTS as f64;
    let onto_bevel = (0..=EDGE_SEGMENTS).map(|i| {
        let facing = slope * share(i);
        let (inset, height) = (start - radius * facing.sin(), radius * (facing.cos() - 1.0));
        (inset, height, facing)
    });
    let onto_wall = (0..=EDGE_SEGMENTS).map(|i| {
        let facing = slope + rest * share(i);
        let (inset, height) = (radius * (1.0 - facing.sin()), radius * facing.cos() - end);
        (inset, height, facing)
    });
    let stops = onto_bevel.chain(onto_wall);
    stops
        .map(|(inset, height, facing)| Stop {
            inset,
            height,
            over,
            facing,
        })
        .collect()
}

/// A bevel upside down: from a wall round to the underside.
fn lower_bevel(edge: &Edge, underside: Datum) -> Vec<Stop> {
    let upright = bevel(edge, underside).into_iter().rev();
    let turned = upright.map(|stop| Stop {
        height: -stop.height,
        facing: PI - stop.facing,
        ..stop
    });
    turned.collect()
}

/// A vertex of the mesh with a normal.
#[derive(Debug, Clone, Copy)]
struct Vertex {
    index: u32,
    normal: DVec3,
}

#[derive(Default)]
struct Builder {
    mesh: CapMesh,
}

impl Builder {
    fn face(&mut self, vertices: impl IntoIterator<Item = Vertex>) {
        let first = self.mesh.corners.len() as u32;
        let corners = vertices.into_iter().map(|vertex| mesh::Corner {
            vertex: vertex.index,
            normal: vertex.normal,
            uv: UNPRINTED,
        });
        self.mesh.corners.extend(corners);
        self.mesh.faces.push(Face {
            first,
            sides: self.mesh.corners.len() as u32 - first,
            slot: Slot::Cap,
        });
    }

    fn flat(&mut self, ring: impl IntoIterator<Item = Vertex>, normal: DVec3) {
        self.face(ring.into_iter().map(|vertex| Vertex { normal, ..vertex }));
    }

    /// Sweep a smooth profile round an outline, from the top down, and return the first and the
    /// last ring of vertices. If the profile goes on where another ended, `onto` is the last ring
    /// of that one, and there is an edge between the two.
    fn sweep(
        &mut self,
        outline: &Outline,
        profile: &[Stop],
        onto: Option<&[Vertex]>,
    ) -> [Vec<Vertex>; 2] {
        let mut first = Vec::new();
        let mut last: Vec<Vertex> = Vec::new();
        for stop in profile {
            let points = outline.ring(stop);
            let known = onto.filter(|_| last.is_empty());
            let ring: Vec<_> = points
                .enumerate()
                .map(|(n, SurfacePoint { at, normal })| {
                    let index = known.map_or_else(|| self.position(at), |ring| ring[n].index);
                    Vertex { index, normal }
                })
                .collect();
            for i in 0..last.len() {
                let j = (i + 1) % last.len();
                self.face([ring[i], ring[j], last[j], last[i]]);
            }
            if first.is_empty() {
                first.clone_from(&ring);
            }
            last = ring;
        }
        [first, last]
    }

    fn position(&mut self, at: DVec3) -> u32 {
        self.mesh.positions.push(at);
        self.mesh.positions.len() as u32 - 1
    }
}

/// An outline to sweep a profile round.
struct Outline {
    turns: Vec<Turn>,
    /// The segments of each corner.
    segments: usize,
    /// The height at which leaning walls are on the outline.
    top: f64,
}

impl Outline {
    fn new(corners: &[Corner], segments: usize, top: f64) -> Self {
        let n = corners.len();
        let turn = |i: usize| {
            let corner = corners[i];
            let arriving = (corner.at - corners[(i + n - 1) % n].at).normalize();
            let leaving = (corners[(i + 1) % n].at - corner.at).normalize();
            Turn {
                corner,
                out: [-arriving.perp(), -leaving.perp()],
                convex: arriving.perp_dot(leaving) > 0.0,
            }
        };
        Self {
            turns: (0..n).map(turn).collect(),
            segments,
            top,
        }
    }

    /// The points of a stop all the way round. The sides are straight, so their ends will do.
    fn ring(&self, stop: &Stop) -> impl Iterator<Item = SurfacePoint> {
        let points = |turn: &Turn| {
            let point = |i| turn.point(i as f64 / self.segments as f64, stop, self.top);
            (0..=self.segments).map(point).collect::<Vec<_>>()
        };
        self.turns.iter().flat_map(points)
    }
}

/// The upper edges of a case from straight above, in the plate's frame.
#[derive(Debug, Clone, PartialEq)]
pub struct Plan {
    /// The outer edge of the frame.
    pub frame: RoundedRect,
    /// The wall of the key field, whose rounded corners are as fine as the solid's.
    pub field: Vec<DVec2>,
}

impl Plan {
    /// They are the outlines that the solid is swept round.
    #[must_use]
    pub fn new(design: &Design) -> Self {
        let wall = Stop {
            inset: 0.0,
            height: 0.0,
            over: Datum {
                height: 0.0,
                slope: 0.0,
            },
            facing: FRAC_PI_2,
        };
        let field = Outline::new(&key_field(design), FIELD_SEGMENTS, 0.0);
        Self {
            frame: outer_edge(design).to_rounded_rect(design.corner_radius),
            field: field.ring(&wall).map(|point| point.at.truncate()).collect(),
        }
    }
}

/// The corners of the key field, clockwise from the back left: the seats' cells, wider by what the
/// caps' feet leave of the clearance.
fn key_field(design: &Design) -> [Corner; 8] {
    let foot = ProfileId::Cherry.profile().foot_half(1.0, 1.0).x;
    let around = design.clearance - (PITCH / 2.0 - foot);
    let [left, blocks_left, blocks_right, right] = [
        FIELD[0] * PITCH - around,
        FIELD[1] * PITCH - around,
        FIELD[2] * PITCH + around,
        FIELD[3] * PITCH + around,
    ];
    let [back, blocks_back, front] = [around, -4.0 * PITCH - around, -5.0 * PITCH - around];
    let (field, block) = (design.field_radius, design.block_radius);
    let corners = [
        (left, back, field),
        (right, back, field),
        (right, blocks_back, field),
        (blocks_right, blocks_back, block),
        (blocks_right, front, field),
        (blocks_left, front, field),
        (blocks_left, blocks_back, block),
        (left, blocks_back, field),
    ];
    corners.map(|(x, y, radius)| Corner {
        at: DVec2::new(x, y),
        radius,
        lean: DVec2::ZERO,
    })
}

/// The outer edge of the frame before its corners are rounded. Its front has the least y.
fn outer_edge(design: &Design) -> Rect {
    let [back_left, back_right, _, _, front, ..] = key_field(design).map(|corner| corner.at);
    Rect::new(
        back_left.x - design.side,
        front.y - design.front,
        back_right.x + design.side,
        back_left.y + design.back,
    )
}

/// The surface of a case.
pub(super) fn build(design: &Design) -> CapMesh {
    let top = design.rim;
    let frame_top = Datum {
        height: top,
        slope: 0.0,
    };
    let field = Outline::new(&key_field(design), FIELD_SEGMENTS, top);

    // The outside. Its walls lean from the desk's vertical, on which the plate leans itself.
    let Rect {
        x0: left,
        y0: front,
        x1: right,
        y1: back,
    } = outer_edge(design);
    let typing_angle = design.typing_angle_deg.to_radians();
    let to_side = design.side_tuck_deg.to_radians().tan();
    let in_front = (typing_angle - design.front_tuck_deg.to_radians()).tan();
    let behind = (typing_angle + design.back_tuck_deg.to_radians()).tan();
    let corners = [
        ([left, front], [-to_side, in_front]),
        ([right, front], [to_side, in_front]),
        ([right, back], [to_side, behind]),
        ([left, back], [-to_side, behind]),
    ];
    let corners = corners.map(|(at, lean)| Corner {
        at: at.into(),
        radius: design.corner_radius,
        lean: lean.into(),
    });
    let outside = Outline::new(&corners, OUTER_SEGMENTS, top);

    // The desk is as far below the upper front edge as the case is high there.
    let (sin, cos) = typing_angle.sin_cos();
    let underside = Datum {
        height: (front * sin + top * cos - design.front_height + design.plinth_height) / cos,
        slope: -typing_angle.tan(),
    };

    let mut builder = Builder::default();
    let mut profile = bevel(&design.top_edge, frame_top);
    profile.extend(lower_bevel(&design.lower_edge, underside));
    let edge = profile[profile.len() - 1];
    let plinth = Stop {
        inset: edge.inset + design.plinth_inset,
        ..edge
    };
    profile.push(plinth);
    let [rim, last] = builder.sweep(&outside, &profile, None);
    let profile = [0.0, -design.plinth_height / cos].map(|height| Stop {
        height,
        facing: FRAC_PI_2,
        ..plinth
    });
    let [_, base] = builder.sweep(&outside, &profile, Some(&last));

    let mut profile = bevel(&design.field_edge, frame_top);
    profile.push(Stop {
        inset: 0.0,
        height: -top,
        over: frame_top,
        facing: FRAC_PI_2,
    });
    let [mouth, plate] = builder.sweep(&field, &profile, None);

    builder.flat(plate.into_iter().rev(), DVec3::Z);
    builder.flat(base.into_iter().rev(), -underside.normal());
    frame(&mut builder, &rim, &mouth);
    builder.mesh
}

/// The top of the frame, between the outline of the case and that of the key field: a polygon for
/// each side, cut from corner to corner.
fn frame(builder: &mut Builder, rim: &[Vertex], mouth: &[Vertex]) {
    // The corners of the key field that are nearest to those of the case, which go
    // counter-clockwise from the front left. Its own go clockwise from the back left.
    const NEAREST: [usize; 4] = [7, 2, 1, 0];
    let outer = |corner: usize| corner * (OUTER_SEGMENTS + 1) + OUTER_SEGMENTS / 2;
    let inner = |corner: usize| NEAREST[corner] * (FIELD_SEGMENTS + 1) + FIELD_SEGMENTS / 2;
    for corner in 0..4 {
        let next = (corner + 1) % 4;
        let there = walk(rim, outer(corner), outer(next));
        let back = walk(mouth, inner(next), inner(corner));
        builder.flat(there.chain(back), DVec3::Z);
    }
}

/// The vertices of a ring from one place to another, both included.
fn walk(ring: &[Vertex], from: usize, to: usize) -> impl Iterator<Item = Vertex> {
    let steps = (to + ring.len() - from) % ring.len();
    (from..=from + steps).map(|i| ring[i % ring.len()])
}
