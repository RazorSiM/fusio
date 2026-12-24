//! The surface of a body: profiles swept round its outlines, with exact normals.
//!
//! Each outline makes one closed surface. Its outside starts at the level top, runs over the bevel
//! and down the wall, and round the lower edge to the underside, where a recessed plinth stands on
//! the desk. The wall of an opening starts at the level top as well and runs down to the plate, and
//! so does that of an island. All of them are a [`Stop`] after another, taken all the way round a
//! ring of rounded corners. Level faces close what is left: the top, the plate and the base.
//!
//! What has to be parallel to the desk leans in the plate's frame, and the outer walls may lean
//! too. Neither needs more than a shear of the straight sweep, so every normal has a formula.

use std::f64::consts::{FRAC_PI_2, PI};

use glam::{DVec2, DVec3, FloatExt, Vec3Swizzles};
use manifold3d::triangulate_polygons;

use super::design::{Design, Edge};
use super::outline::{Corner, LEAST_RADIUS, Opening, Outline, Ring};
use crate::layout::model::Layout;
use crate::mesh::quad::UNPRINTED;
use crate::mesh::shape::SurfacePoint;
use crate::mesh::{self, CapMesh, Face, Slot};

/// The segments of a right-angled corner of the outside, and of an opening's or an island's. Other
/// corners have as many as their angle needs for the same smoothness.
const OUTER_SEGMENTS: usize = 16;
const FIELD_SEGMENTS: usize = 8;
/// The segments of each of the two roundings of an edge.
const EDGE_SEGMENTS: usize = 6;

/// A plane that runs from left to right, which heights are measured from.
#[derive(Debug, Clone, Copy)]
struct Datum {
    /// Its height at y = 0.
    height: f64,
    /// How much it rises per millimetre to the back.
    slope: f64,
}

impl Datum {
    /// One that is parallel to the plate.
    fn level(height: f64) -> Self {
        Self { height, slope: 0.0 }
    }

    fn normal(self) -> DVec3 {
        DVec3::new(0.0, -self.slope, 1.0).normalize()
    }
}

/// A point of the profile that is swept round a ring.
#[derive(Debug, Clone, Copy)]
struct Stop {
    /// How far it is from the ring into the body.
    inset: f64,
    /// How far it is over a plane.
    height: f64,
    over: Datum,
    /// Which way the surface looks: 0 is up, a quarter turn out of the body, a half turn down.
    facing: f64,
}

/// A corner of a ring that a profile is swept round.
#[derive(Debug, Clone, Copy)]
struct Turn {
    /// Where it is before it is rounded.
    at: DVec2,
    radius: f64,
    /// The directions out of the body, before the corner and after it.
    out: [DVec2; 2],
    /// The angle from the one to the other, in radians. It is positive if the body is within the
    /// corner, and negative if it is round it.
    angle: f64,
    /// How far the walls next to it are out per millimetre of height.
    lean: DVec2,
    segments: usize,
}

impl Turn {
    /// The surface at a stop, `t` from 0 to 1 round the corner. `top` is where a leaning wall is
    /// on the ring.
    fn point(&self, t: f64, stop: &Stop, top: f64) -> SurfacePoint {
        let lean = self.lean;
        let [before, after] = self.out;
        let out = DVec2::from_angle(self.angle * t).rotate(before);
        let side = self.angle.signum();
        // A ring that is taken in keeps the centres of its corners as long as they have a radius.
        let radius = if self.angle > 0.0 {
            (self.radius - stop.inset).max(LEAST_RADIUS)
        } else {
            self.radius + stop.inset
        };
        // Both walls a millimetre further in take the corner this far.
        let inwards = -(before + after) / (1.0 + before.dot(after));
        let straight = self.at + inwards * (stop.inset + side * radius) + out * side * radius;

        // The wall is out by its lean times how high it is, which in turn depends on where it is.
        let Datum { height, slope } = stop.over;
        let share = 1.0 / (1.0 - slope * lean.y);
        let z = (height + stop.height + slope * (straight.y - lean.y * top)) * share;
        let at = (straight + lean * (z - top)).extend(z);

        let rising = lean.extend(1.0);
        let along = out.perp();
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
    let (slope, radius) = (edge.slope(), edge.radius());
    let rest = FRAC_PI_2 - slope;
    let (start, end) = (edge.reach(), edge.drop());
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

    /// Sweep a smooth profile round a ring, from the top down, and return its first and its last
    /// row of vertices. If the profile goes on where another ended, `onto` is the last row of that
    /// one, and there is an edge between the two.
    fn sweep(
        &mut self,
        track: &Track,
        profile: &[Stop],
        onto: Option<&[Vertex]>,
    ) -> [Vec<Vertex>; 2] {
        let mut first = Vec::new();
        let mut last: Vec<Vertex> = Vec::new();
        for stop in profile {
            let points = track.row(stop);
            let known = onto.filter(|_| last.is_empty());
            let row: Vec<_> = points
                .enumerate()
                .map(|(n, SurfacePoint { at, normal })| {
                    let index = known.map_or_else(|| self.position(at), |row| row[n].index);
                    Vertex { index, normal }
                })
                .collect();
            for i in 0..last.len() {
                let j = (i + 1) % last.len();
                self.face([row[i], row[j], last[j], last[i]]);
            }
            if first.is_empty() {
                first.clone_from(&row);
            }
            last = row;
        }
        [first, last]
    }

    /// The outside of a body with its base. Returns its edge at the level top.
    fn outside(&mut self, edge: &[Corner], underside: Datum, design: &Design) -> Vec<Vertex> {
        let top = design.rim;
        let track = Track::new(edge, OUTER_SEGMENTS, top, |out| lean(out, design));
        let mut profile = bevel(&design.top_edge, Datum::level(top));
        profile.extend(lower_bevel(&design.lower_edge, underside));
        let under = profile[profile.len() - 1];
        let plinth = Stop {
            inset: under.inset + design.plinth_inset,
            ..under
        };
        profile.push(plinth);
        let [rim, last] = self.sweep(&track, &profile, None);

        // How high the plinth is over the desk, at a right angle to the plate.
        let height = design.plinth_height / design.typing_angle_deg.to_radians().cos();
        let profile = [0.0, -height].map(|height| Stop {
            height,
            facing: FRAC_PI_2,
            ..plinth
        });
        let [_, base] = self.sweep(&track, &profile, Some(&last));
        self.flat(base.into_iter().rev(), -underside.normal());
        rim
    }

    /// The wall of an opening or of an island, square to the plate. Returns its edge at the level
    /// top and that on the plate.
    fn wall(&mut self, edge: &[Corner], design: &Design) -> [Vec<Vertex>; 2] {
        let top = Datum::level(design.rim);
        let mut profile = bevel(&design.field_edge, top);
        profile.push(Stop {
            inset: 0.0,
            height: -design.rim,
            over: top,
            facing: FRAC_PI_2,
        });
        let track = Track::new(edge, FIELD_SEGMENTS, design.rim, |_| 0.0);
        self.sweep(&track, &profile, None)
    }

    /// An opening down to the plate, with the plate and all of its islands. Returns its edge at the
    /// level top.
    fn opening(&mut self, opening: &Opening, design: &Design) -> Vec<Vertex> {
        let [mouth, foot] = self.wall(&opening.edge, design);
        let mut plate = vec![foot];
        for island in &opening.islands {
            let [top, foot] = self.wall(island, design);
            self.level(&[top]);
            plate.push(foot);
        }
        // The walls have the body on the left hand, and the plate is on the other side of them.
        for edge in &mut plate {
            edge.reverse();
        }
        self.level(&plate);
        mouth
    }

    /// A face that looks straight up: what is inside its first edge and outside the others. They
    /// are walked with the face on the left hand.
    fn level(&mut self, edges: &[Vec<Vertex>]) {
        /// What Manifold may take for a straight line, in millimetres. With no more than the noise
        /// of the numbers, 1e-9, it makes triangles without an area along walls that slant.
        const STRAIGHT: f64 = 1e-6;
        if let [edge] = edges {
            return self.flat(edge.iter().copied(), DVec3::Z);
        }
        let from_above = |vertex: &Vertex| self.mesh.positions[vertex.index as usize].xy();
        let rings = edges.iter().map(|edge| {
            let points = edge.iter().map(|vertex| from_above(vertex).to_array());
            points.collect()
        });
        let rings: Vec<Vec<[f64; 2]>> = rings.collect();
        let triangles = triangulate_polygons(&rings, STRAIGHT);
        let mut triangles = triangles.expect("an edge has three vertices or more");
        let vertices = edges.concat();
        let points: Vec<DVec2> = vertices.iter().map(from_above).collect();
        open_out(&mut triangles, &points);
        for triangle in triangles {
            self.flat(triangle.map(|i| vertices[i as usize]), DVec3::Z);
        }
    }

    fn position(&mut self, at: DVec3) -> u32 {
        self.mesh.positions.push(at);
        self.mesh.positions.len() as u32 - 1
    }
}

/// Get rid of triangles whose corners are in line, which Manifold makes at times where corners of
/// several edges are. The triangle beyond the long side of such a one is cut in two, at the corner
/// that is on that side, and the two take the places of both.
fn open_out(triangles: &mut [[u32; 3]], points: &[DVec2]) {
    /// The least height of a triangle, in millimetres.
    const THINNEST: f64 = 1e-5;
    let from_each_corner = |[a, b, c]: [u32; 3]| [[a, b, c], [b, c, a], [c, a, b]].into_iter();
    let side = |from: u32, to: u32| points[to as usize] - points[from as usize];
    // The ends of its long side and the corner between them, if a triangle is in line.
    let in_line = |triangle: [u32; 3]| {
        let length = |[from, to, _]: &[u32; 3]| side(*from, *to).length();
        let longest = |a: &_, b: &_| length(a).total_cmp(&length(b));
        let [start, end, middle] = from_each_corner(triangle).max_by(longest)?;
        let height = side(start, end).normalize().perp_dot(side(start, middle));
        (height < THINNEST).then_some([start, end, middle])
    };
    // Each time there is one less of them.
    for _ in 0..triangles.len() {
        let next = (0..triangles.len()).find_map(|flat| {
            let [start, end, middle] = in_line(triangles[flat])?;
            let (beyond, top) = triangles.iter().enumerate().find_map(|(n, triangle)| {
                let mut corners = from_each_corner(*triangle);
                let [.., top] = corners.find(|[from, to, _]| [*from, *to] == [end, start])?;
                in_line(*triangle).is_none().then_some((n, top))
            })?;
            let halves = [[middle, start, top], [end, middle, top]];
            Some(([flat, beyond], halves))
        });
        let Some((places, halves)) = next else { break };
        for (place, half) in places.into_iter().zip(halves) {
            triangles[place] = half;
        }
    }
}

/// A ring to sweep a profile round.
struct Track {
    turns: Vec<Turn>,
    /// The height at which leaning walls are on the ring.
    top: f64,
}

impl Track {
    /// `segments` are those of a right angle. `lean` says how far a wall is out per millimetre of
    /// height, by the direction that it looks in.
    fn new(ring: &[Corner], segments: usize, top: f64, lean: impl Fn(DVec2) -> f64) -> Self {
        let n = ring.len();
        // The direction out of the body on the side after a corner.
        let out = |i: usize| -(ring[(i + 1) % n].at - ring[i].at).normalize().perp();
        let turn = |i: usize| {
            let Corner { at, radius } = ring[i];
            let [before, after] = [out((i + n - 1) % n), out(i)];
            let (sin, cos) = (before.perp_dot(after), before.dot(after));
            let angle = sin.atan2(cos);
            // A right angle has just as many, whatever rounding makes of it.
            let needed = segments as f64 * angle.abs() / FRAC_PI_2 - 1e-6;
            Turn {
                at,
                radius,
                out: [before, after],
                angle,
                // As far out as either wall wants it, at a right angle to that wall.
                lean: (before.perp() * lean(after) - after.perp() * lean(before)) / sin,
                segments: needed.ceil().max(1.0) as usize,
            }
        };
        Self {
            turns: (0..n).map(turn).collect(),
            top,
        }
    }

    /// The points of a stop all the way round. The sides are straight, so their ends will do.
    fn row(&self, stop: &Stop) -> impl Iterator<Item = SurfacePoint> {
        self.turns.iter().flat_map(move |turn| {
            let share = move |i| i as f64 / turn.segments as f64;
            (0..=turn.segments).map(move |i| turn.point(share(i), stop, self.top))
        })
    }
}

/// How far a wall of the outside is out per millimetre of height, if it looks in the direction
/// `out`. It leans from the desk's vertical, and the plate leans itself.
///
/// A slanted wall is tucked in by something between what the design has for the sides and what it
/// has for the front or the back.
fn lean(out: DVec2, design: &Design) -> f64 {
    let ahead = if out.y < 0.0 {
        design.front_tuck_deg
    } else {
        design.back_tuck_deg
    };
    let tuck = design.side_tuck_deg.lerp(ahead, out.y * out.y);
    let upright = (out.y * design.typing_angle_deg.to_radians().tan()).atan();
    (upright + tuck.to_radians()).tan()
}

/// The upper edges of one body from straight above, in the plate's frame.
#[derive(Debug, Clone, PartialEq)]
pub struct Plan {
    /// Its outer edge.
    pub frame: Ring,
    pub wells: Vec<Well>,
}

/// An opening from straight above. Its rounded corners are as fine as the solid's.
#[derive(Debug, Clone, PartialEq)]
pub struct Well {
    pub edge: Vec<DVec2>,
    pub islands: Vec<Vec<DVec2>>,
}

impl Plan {
    /// Those of the body round a layout's keys, a plan for each of its pieces. Some layouts have
    /// none, see [`outlines`](super::outlines).
    #[must_use]
    pub fn new(layout: &Layout, design: &Design) -> Option<Vec<Self>> {
        let outlines = super::outlines(layout, design)?;
        Some(outlines.iter().map(Self::of).collect())
    }

    /// They are the edges that the solid is swept round.
    #[must_use]
    pub fn of(outline: &Outline) -> Self {
        let wells = outline.openings.iter().map(|opening| Well {
            edge: rounded(&opening.edge),
            islands: opening.islands.iter().map(|ring| rounded(ring)).collect(),
        });
        Self {
            frame: outline.edge.clone(),
            wells: wells.collect(),
        }
    }
}

/// A ring of upright walls from above.
fn rounded(ring: &[Corner]) -> Vec<DVec2> {
    let wall = Stop {
        inset: 0.0,
        height: 0.0,
        over: Datum::level(0.0),
        facing: FRAC_PI_2,
    };
    let track = Track::new(ring, FIELD_SEGMENTS, 0.0, |_| 0.0);
    track.row(&wall).map(|point| point.at.xy()).collect()
}

/// The underside of all the bodies of a keyboard, which is parallel to the desk. The desk is as far
/// below the frontmost edge of their level top as the design says.
fn underside(outlines: &[Outline], design: &Design) -> Datum {
    let corners = outlines.iter().flat_map(|outline| &outline.edge);
    let front = corners.map(|corner| corner.at.y).fold(f64::MAX, f64::min);
    let typing_angle = design.typing_angle_deg.to_radians();
    let (sin, cos) = typing_angle.sin_cos();
    Datum {
        height: (front * sin + design.rim * cos - design.front_height + design.plinth_height) / cos,
        slope: -typing_angle.tan(),
    }
}

/// The surface of bodies with these outlines: a closed one for each.
pub(super) fn build(outlines: &[Outline], design: &Design) -> CapMesh {
    let underside = underside(outlines, design);
    let mut builder = Builder::default();
    for outline in outlines {
        let rim = builder.outside(&outline.edge, underside, design);
        let mut edges = vec![rim];
        for opening in &outline.openings {
            edges.push(builder.opening(opening, design));
        }
        builder.level(&edges);
    }
    builder.mesh
}
