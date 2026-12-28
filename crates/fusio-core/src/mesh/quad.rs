//! Structured cap meshes with exact normals and canonical UVs.
//!
//! Every vertex lies on the analytic surface and every face corner carries that surface's exact
//! normal, so shading does not depend on the mesh's density.
//!
//! A cap is built outwards from its dish. The dish of a rectangular cap is a grid whose rows bend
//! round the corners in rings: the outermost ring is the rim, where the rounded edge begins, and
//! each ring further in has two segments less per corner, down to a plain rectangle. An L-shaped
//! dish is a plain grid that stops short of the edge, stitched to the rim. Rings of the rim's
//! size follow, over the rounded edge and down the wall, and one flat face closes the underside.
//!
//! A hollow cap has the inside of its walls and roof instead of that face, see [`hollow`]. It is
//! built like the outside and turned to face the other way, and a flat rim joins the two.
//!
//! This module also builds the other solids that a compound cap is cut from, see [`capsule`] and
//! [`prism`], and checks that a mesh bounds a solid, see [`CapMesh::flaws`].

use std::collections::HashMap;
use std::f64::consts::{FRAC_PI_2, TAU};
use std::iter::successors;

use glam::{DVec2, DVec3};
use kurbo::Rect;

use super::shape::{CapSurface, Rib, SurfacePoint};
use crate::profile::params::{AnyLoft, Axis, CapParams, Capsule, Inside, PolyParams, Prism, Solid};

/// The UV of every corner that is not on the printed top. No legend reaches out here.
pub const UNPRINTED: DVec2 = DVec2::splat(-0.01);

/// Where the UVs of a hollow cap's inside are, all of them beyond those of its printed top.
///
/// The roof is a square, seen from above like the printed top: the box round the inside's upper edge
/// is `[2, 3] x [0, 1]`. The walls are beside it. There u is the height over where the lining
/// begins, `3.5` at that height and `1` more for every [`WALL_UNIT`], and v is that of the roof
/// beside them. So whatever has a u of less than 3.5 and more than 3 is not lined. The low roof of a
/// stepped cap's ledge counts as a wall.
pub const ROOF_U: f64 = 2.0;
/// See [`ROOF_U`].
pub const WALLS_U: f64 = 3.5;
/// The height that is as much of a wall's u as the whole roof is of its own, in mm.
pub const WALL_UNIT: f64 = 10.0;

/// How finely caps are meshed. It never changes the normals.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Detail {
    /// About a thousand vertices for a 1u cap.
    #[default]
    Normal,
    /// Every segment halved, for close-ups.
    Fine,
}

impl Detail {
    /// A number of segments, given for normal detail.
    pub(super) fn times(self, segments: usize) -> usize {
        match self {
            Self::Normal => segments,
            Self::Fine => 2 * segments,
        }
    }

    /// The spacing of a dish's grid lines that keeps its cells within 4 microns of a surface with
    /// this second derivative.
    fn spacing(self, curvature: f64) -> f64 {
        const SAG: f64 = 0.004;
        (8.0 * SAG / curvature).sqrt().clamp(1.0, 2.5) / self.times(1) as f64
    }
}

/// The material a face is made of.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Slot {
    /// The cap itself.
    #[default]
    Cap = 0,
    /// A window's insert or a relegendable cap's lid.
    Clear = 1,
}

/// A corner of a face.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Corner {
    /// Its place in [`CapMesh::positions`].
    pub vertex: u32,
    /// The unit normal of the surface here, on this face's side of a sharp edge.
    pub normal: DVec3,
    /// Its place in the printed top, which is `[0, 1]^2` with v to the back, or [`UNPRINTED`]. The
    /// rounded edge round the printed top continues outside that square, and the inside of a hollow
    /// cap is beyond it, from [`ROOF_U`] on.
    pub uv: DVec2,
}

/// A flat or nearly flat polygon.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Face {
    /// Its first corner in [`CapMesh::corners`]. The others follow, counter-clockwise from outside.
    pub first: u32,
    pub sides: u32,
    pub slot: Slot,
}

/// A triangle of a face, as places in [`CapMesh::corners`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Triangle {
    pub corners: [u32; 3],
    /// Its place in [`CapMesh::faces`].
    pub face: u32,
}

/// A closed mesh of a cap or of a solid that it is made from, in millimetres: x to the right, y to
/// the back, z up.
///
/// Nearly all faces are quads. The stitches of an L-shaped dish are triangles, and flat ends such
/// as the underside are one polygon each.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct CapMesh {
    pub positions: Vec<DVec3>,
    pub corners: Vec<Corner>,
    pub faces: Vec<Face>,
}

/// Something that stops a mesh from being the surface of a solid.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Flaw {
    /// Not exactly two faces meet here, going opposite ways along the edge.
    Edge([u32; 2]),
    /// The faces round this vertex are not one fan, or there are none.
    Vertex(u32),
    /// The face has a triangle with next to no area.
    Degenerate { face: u32 },
    /// The corner's normal is not a unit vector on the outside of its face.
    Normal { corner: u32 },
    /// The faces enclose nothing, or look inwards.
    InsideOut,
}

impl CapMesh {
    /// Add a separate piece.
    pub(super) fn add(&mut self, piece: Self) {
        let vertices = self.positions.len() as u32;
        let corners = self.corners.len() as u32;
        self.positions.extend(piece.positions);
        self.corners
            .extend(piece.corners.into_iter().map(|c| Corner {
                vertex: c.vertex + vertices,
                ..c
            }));
        self.faces.extend(piece.faces.into_iter().map(|f| Face {
            first: f.first + corners,
            ..f
        }));
    }

    #[must_use]
    pub fn corners_of(&self, face: &Face) -> &[Corner] {
        &self.corners[face.first as usize..][..face.sides as usize]
    }

    /// Where a corner of a face is, by its place in [`Self::corners`].
    #[must_use]
    pub fn position(&self, corner: u32) -> DVec3 {
        self.positions[self.corners[corner as usize].vertex as usize]
    }

    /// The corner after this one on a face.
    fn after(face: &Face, corner: u32) -> u32 {
        face.first + (corner - face.first + 1) % face.sides
    }

    /// Every face split into triangles: quads along their shorter diagonal, larger faces into
    /// triangles of the best shape.
    #[must_use]
    pub fn triangles(&self) -> Vec<Triangle> {
        let mut triangles = Vec::with_capacity(2 * self.faces.len());
        for (face, polygon) in (0..).zip(&self.faces) {
            let mut add = |corners: [u32; 3]| {
                let corners = corners.map(|c| polygon.first + c);
                triangles.push(Triangle { corners, face });
            };
            let at = |corner| self.position(polygon.first + corner);
            match polygon.sides {
                3 => add([0, 1, 2]),
                // Both diagonals of a cell of the grid are equally long but for rounding.
                4 if at(0).distance(at(2)) <= at(1).distance(at(3)) + 1e-9 => {
                    add([0, 1, 2]);
                    add([0, 2, 3]);
                }
                4 => {
                    add([1, 2, 3]);
                    add([1, 3, 0]);
                }
                sides => {
                    let points: Vec<_> = (0..sides).map(at).collect();
                    clip_ears(&points).into_iter().for_each(add);
                }
            }
        }
        triangles
    }

    /// The corners of its bounding box.
    #[must_use]
    pub fn bounds(&self) -> [DVec3; 2] {
        let empty = [DVec3::INFINITY, DVec3::NEG_INFINITY];
        self.positions
            .iter()
            .fold(empty, |[min, max], p| [min.min(*p), max.max(*p)])
    }

    /// The enclosed volume in mm³.
    #[must_use]
    pub fn volume(&self) -> f64 {
        let six_times = |t: &Triangle| {
            let [a, b, c] = t.corners.map(|corner| self.position(corner));
            a.dot(b.cross(c))
        };
        self.triangles().iter().map(six_times).sum::<f64>() / 6.0
    }

    /// The edges where the surface folds: its normals on the two sides differ by over a degree.
    /// Each is a pair of vertices, the lower one first.
    #[must_use]
    pub fn sharp_edges(&self) -> Vec<[u32; 2]> {
        const FOLD: f64 = 0.999_847_7; // cos 1°
        let mut normals = HashMap::with_capacity(self.corners.len());
        let mut sharp = Vec::new();
        for face in &self.faces {
            for corner in face.first..face.first + face.sides {
                let [a, b] = [corner, Self::after(face, corner)].map(|c| self.corners[c as usize]);
                normals.insert([a.vertex, b.vertex], [a.normal, b.normal]);
                if let Some([other_b, other_a]) = normals.get(&[b.vertex, a.vertex])
                    && (a.normal.dot(*other_a) < FOLD || b.normal.dot(*other_b) < FOLD)
                {
                    sharp.push([a.vertex.min(b.vertex), a.vertex.max(b.vertex)]);
                }
            }
        }
        sharp
    }

    /// Everything that stops it from being the surface of a solid. Empty for a good mesh.
    #[must_use]
    pub fn flaws(&self) -> Vec<Flaw> {
        let mut flaws = self.open_seams();
        flaws.extend(self.bad_faces());
        if self.volume() <= 0.0 {
            flaws.push(Flaw::InsideOut);
        }
        flaws
    }

    /// The edges that do not join two faces, and the vertices that do not have one fan of them.
    fn open_seams(&self) -> Vec<Flaw> {
        let mut flaws = Vec::new();
        // The corner that each edge starts from, by the vertices that it runs between.
        let mut starts = HashMap::with_capacity(self.corners.len());
        // The edge that arrives at each corner on its face.
        let mut arriving = vec![None; self.corners.len()];
        for face in &self.faces {
            for corner in face.first..face.first + face.sides {
                let after = Self::after(face, corner);
                let edge = [corner, after].map(|c| self.corners[c as usize].vertex);
                arriving[after as usize] = Some(edge);
                if starts.insert(edge, corner).is_some() {
                    flaws.push(Flaw::Edge(edge));
                }
            }
        }
        let edges = arriving.iter().flatten();
        let open = edges.filter(|[from, to]| !starts.contains_key(&[*to, *from]));
        flaws.extend(open.map(|edge| Flaw::Edge(*edge)));
        if !flaws.is_empty() {
            return flaws;
        }

        // How many faces each vertex has, and its corner on one of them.
        let mut faces_at = vec![(0, 0); self.positions.len()];
        for (corner, edge) in (0..).zip(&arriving) {
            if let Some([_, vertex]) = edge {
                let (faces, any) = &mut faces_at[*vertex as usize];
                *faces += 1;
                *any = corner;
            }
        }
        for (vertex, (faces, first)) in (0..).zip(faces_at) {
            // From face to face round the vertex, over the edge that arrives at it.
            let next = |corner: &u32| {
                let [from, to] = arriving[*corner as usize]?;
                Some(starts[&[to, from]]).filter(|corner| *corner != first)
            };
            if faces == 0 || successors(Some(first), next).count() != faces {
                flaws.push(Flaw::Vertex(vertex));
            }
        }
        flaws
    }

    /// The faces with no area, and the corners whose normals do not fit their face.
    fn bad_faces(&self) -> Vec<Flaw> {
        /// The least height of a triangle, in mm.
        const THINNEST: f64 = 1e-6;
        let mut flaws = Vec::new();
        for Triangle { corners, face } in self.triangles() {
            let [a, b, c] = corners.map(|corner| self.position(corner));
            let across = (b - a).cross(c - a);
            let longest = a.distance(b).max(b.distance(c)).max(c.distance(a));
            if across.length() <= THINNEST * longest {
                flaws.push(Flaw::Degenerate { face });
                continue;
            }
            flaws.extend(corners.into_iter().filter_map(|corner| {
                let normal = self.corners[corner as usize].normal;
                let good = (normal.length() - 1.0).abs() < 1e-9 && normal.dot(across) > 0.0;
                (!good).then_some(Flaw::Normal { corner })
            }));
        }
        flaws
    }
}

/// Splits a flat polygon into triangles by cutting off corners, the best-shaped triangle first.
fn clip_ears(points: &[DVec3]) -> Vec<[u32; 3]> {
    let n = points.len();
    let normal: DVec3 = (0..n)
        .map(|i| points[i].cross(points[(i + 1) % n]))
        .sum::<DVec3>()
        .normalize();
    let twice_area =
        |[a, b, c]: [usize; 3]| normal.dot((points[b] - points[a]).cross(points[c] - points[a]));
    // How good it is to cut off the corner at `k`: 0 if that would not leave a sound polygon. One
    // that crosses itself may have no good corner left, and is cut up anyhow.
    let score = |ring: &[usize], k: usize| {
        let len = ring.len();
        let ear = [ring[(k + len - 1) % len], ring[k], ring[(k + 1) % len]];
        let [a, b, c] = ear.map(|i| points[i]);
        let squares = a.distance_squared(b) + b.distance_squared(c) + c.distance_squared(a);
        let shape = twice_area(ear) / squares;
        let covers = |p: usize| {
            let [a, b, c] = ear;
            [[a, b, p], [b, c, p], [c, a, p]]
                .into_iter()
                .all(|t| twice_area(t) >= -1e-9)
        };
        // Points on the cut count too: cutting there would leave a triangle with no area.
        if shape < 1e-9 || ring.iter().any(|p| !ear.contains(p) && covers(*p)) {
            0.0
        } else {
            shape
        }
    };
    let mut ring: Vec<usize> = (0..n).collect();
    let mut scores: Vec<f64> = (0..n).map(|k| score(&ring, k)).collect();
    let mut triangles = Vec::with_capacity(n - 2);
    while ring.len() > 3 {
        let len = ring.len();
        let best = (0..len).fold(0, |best, k| if scores[k] > scores[best] { k } else { best });
        triangles.push([
            ring[(best + len - 1) % len],
            ring[best],
            ring[(best + 1) % len],
        ]);
        ring.remove(best);
        scores.remove(best);
        let len = len - 1;
        for k in [(best + len - 1) % len, best % len] {
            scores[k] = score(&ring, k);
        }
    }
    triangles.push([ring[0], ring[1], ring[2]]);
    let mut triangles: Vec<_> = triangles.into_iter().map(|t| t.map(|i| i as u32)).collect();
    open_out(&mut triangles, points);
    triangles
}

/// Get rid of triangles whose corners are in line, which are left at times where many corners of a
/// flat face are. The triangle beyond the long side of such a one is cut in two, at the corner that
/// is on that side, and the two take the places of both.
pub(crate) fn open_out(triangles: &mut [[u32; 3]], points: &[DVec3]) {
    /// The least height of a triangle, in millimetres.
    const THINNEST: f64 = 1e-5;
    let from_each_corner = |[a, b, c]: [u32; 3]| [[a, b, c], [b, c, a], [c, a, b]].into_iter();
    let side = |from: u32, to: u32| points[to as usize] - points[from as usize];
    // The ends of its long side and the corner between them, if a triangle is in line.
    let in_line = |triangle: [u32; 3]| {
        let length = |[from, to, _]: &[u32; 3]| side(*from, *to).length();
        let longest = |a: &_, b: &_| length(a).total_cmp(&length(b));
        let [start, end, middle] = from_each_corner(triangle).max_by(longest)?;
        let height = side(start, end).normalize().cross(side(start, middle));
        (height.length() < THINNEST).then_some([start, end, middle])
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

/// A vertex of the mesh with the normal that smooth faces have there.
#[derive(Debug, Clone, Copy)]
pub(super) struct Vertex {
    index: u32,
    normal: DVec3,
}

/// The side of the plastic that faces are on, and what their UVs are for.
#[derive(Debug, Clone, Copy)]
enum Side {
    /// The outside, with the printed top in plan if a legend shows on it.
    Outer(Option<Rect>),
    /// The inside: the box in plan round its upper edge, the height that its lining begins at, and
    /// whether its roof is under a legend. Only such a roof has UVs of its own, for the stripes. Any
    /// other has those of a wall, which is all lining.
    Inner {
        roof: Rect,
        lining: f64,
        is_under_legend: bool,
    },
}

impl Side {
    fn uv(&self, at: DVec3, on_top: bool) -> DVec2 {
        let share = |rect: Rect| {
            DVec2::new(
                (at.x - rect.x0) / rect.width(),
                (at.y - rect.y0) / rect.height(),
            )
        };
        match *self {
            Self::Outer(Some(print)) if on_top => share(print),
            Self::Outer(_) => UNPRINTED,
            Self::Inner {
                roof,
                is_under_legend: true,
                ..
            } if on_top => share(roof) + DVec2::X * ROOF_U,
            Self::Inner { roof, lining, .. } => DVec2::new(
                WALLS_U + (at.z - lining) / WALL_UNIT,
                share(roof).y.clamp(0.0, 1.0),
            ),
        }
    }
}

/// How finely a loft is meshed below its dish.
#[derive(Debug, Clone, Copy)]
struct Levels {
    /// Rows of faces over the rounded edge.
    bevel: usize,
    /// ... and down the wall.
    wall: usize,
    /// How far the wall goes on below the foot, in mm.
    below: f64,
}

impl Levels {
    /// The same for walls that bulge, which need more rows to look round.
    const fn for_bulge(self) -> Self {
        Self {
            wall: 2 * self.wall,
            ..self
        }
    }

    const OUTER: Self = Self {
        bevel: 6,
        wall: 3,
        below: 0.0,
    };
    /// Nobody looks at an inside as closely.
    const INNER: Self = Self {
        bevel: 2,
        wall: 1,
        below: 0.0,
    };
}

/// A mesh in the making.
pub(super) struct Builder {
    mesh: CapMesh,
    detail: Detail,
    side: Side,
    levels: Levels,
    /// Whether faces are turned over: the surfaces of lofts are given as seen from outside.
    turned: bool,
}

impl Builder {
    fn new(detail: Detail, print: Option<Rect>) -> Self {
        Self {
            mesh: CapMesh::default(),
            detail,
            side: Side::Outer(print),
            levels: Levels::OUTER,
            turned: false,
        }
    }

    /// One for a solid that nothing is printed on.
    pub(super) fn plain(detail: Detail) -> Self {
        Self::new(detail, None)
    }

    fn vertex(&mut self, point: SurfacePoint) -> Vertex {
        let index = self.mesh.positions.len() as u32;
        self.mesh.positions.push(point.at);
        Vertex {
            index,
            normal: point.normal,
        }
    }

    fn vertices(&mut self, points: impl IntoIterator<Item = SurfacePoint>) -> Vec<Vertex> {
        points.into_iter().map(|p| self.vertex(p)).collect()
    }

    /// The vertices at these places, for faces that bring their own normals.
    pub(super) fn places(&mut self, places: impl IntoIterator<Item = DVec3>) -> Vec<Vertex> {
        let normal = DVec3::Z;
        self.vertices(places.into_iter().map(|at| SurfacePoint { at, normal }))
    }

    /// A face, counter-clockwise from outside. `on_top`: whether it is of a dish or of the rounded
    /// edge round it.
    fn face(&mut self, vertices: impl IntoIterator<Item = Vertex>, on_top: bool) {
        let first = self.mesh.corners.len() as u32;
        for Vertex { index, normal } in vertices {
            self.mesh.corners.push(Corner {
                vertex: index,
                normal: if self.turned { -normal } else { normal },
                uv: self.side.uv(self.mesh.positions[index as usize], on_top),
            });
        }
        if self.turned {
            self.mesh.corners[first as usize..].reverse();
        }
        self.mesh.faces.push(Face {
            first,
            sides: self.mesh.corners.len() as u32 - first,
            slot: Slot::Cap,
        });
    }

    /// A face with one normal, whatever its vertices have.
    pub(super) fn flat(&mut self, vertices: impl IntoIterator<Item = Vertex>, normal: DVec3) {
        let vertices = vertices.into_iter().map(|v| Vertex { normal, ..v });
        self.face(vertices, false);
    }

    /// A face whose corners have a normal each.
    pub(super) fn smooth(&mut self, corners: impl IntoIterator<Item = (Vertex, DVec3)>) {
        let vertices = corners.into_iter();
        self.face(vertices.map(|(v, normal)| Vertex { normal, ..v }), false);
    }

    /// The quads between two closed rings of equally many vertices, the upper one on the left of
    /// someone who walks the lower one.
    fn band(&mut self, lower: &[Vertex], upper: &[Vertex], on_top: bool) {
        let n = lower.len();
        for i in 0..n {
            let j = (i + 1) % n;
            self.face([lower[i], lower[j], upper[j], upper[i]], on_top);
        }
    }

    /// The triangles between a closed ring of vertices and one in its middle.
    fn fan(&mut self, middle: Vertex, ring: &[Vertex]) {
        for (i, from) in ring.iter().enumerate() {
            self.face([middle, *from, ring[(i + 1) % ring.len()]], true);
        }
    }

    /// The bevel and the wall below a dish, down to the foot, whose ring it returns. `rim` is the
    /// ring of the dish's outermost vertices, one per rib.
    fn skirt(&mut self, surface: &CapSurface, ribs: &[Rib], rim: Vec<Vertex>) -> Vec<Vertex> {
        let levels = if surface.bulges() {
            self.levels.for_bulge()
        } else {
            self.levels
        };
        let Levels { bevel, wall, below } = levels;
        let [bevels, rows] = [bevel, wall].map(|n| self.detail.times(n));
        let share = |row: usize| row as f64 / rows as f64;
        let height = |rib: &Rib, row: usize| match row {
            0 if below > 0.0 => -below / rib.wall(1.0).at.z,
            row => share(row),
        };
        // Each rib's points, from the rim down.
        let columns: Vec<Vec<_>> = ribs
            .iter()
            .map(|rib| {
                let steps = rib.bevel_steps(bevels);
                let bevel = steps[..bevels].iter().rev().map(|t| rib.bevel(*t));
                let wall = (0..rows).rev().map(|row| rib.wall(height(rib, row)));
                let foot = (1..=rows).filter_map(|row| rib.foot_bevel(share(row)));
                bevel.chain(wall).chain(foot).collect()
            })
            .collect();
        let mut upper = rim;
        for level in 0..columns[0].len() {
            let lower = self.vertices(columns.iter().map(|column| column[level]));
            self.band(&lower, &upper, level < bevels);
            upper = lower;
        }
        upper
    }

    /// A flat underside, from the ring of the foot.
    fn close(&mut self, foot: Vec<Vertex>) {
        self.flat(foot.into_iter().rev(), DVec3::NEG_Z);
    }

    /// The flat rim between the feet of an outside and an inside. The two go round alike: at the
    /// places in `marks`, one in each ring, they are side by side. From one of those to the next
    /// there are quads if both have equally many vertices there, else triangles.
    fn rim(&mut self, outer: &[Vertex], inner: &[Vertex], marks: &[[usize; 2]]) {
        for (i, from) in marks.iter().enumerate() {
            let to = marks[(i + 1) % marks.len()];
            let (outer, inner) = (run(outer, from[0], to[0]), run(inner, from[1], to[1]));
            if outer.len() == inner.len() {
                for (o, i) in outer.windows(2).zip(inner.windows(2)) {
                    self.flat([o[0], i[0], i[1], o[1]], DVec3::NEG_Z);
                }
            } else {
                for triangle in zip_up(outer.len(), inner.len()) {
                    let vertex = |(on_outer, at): (bool, usize)| {
                        if on_outer { outer[at] } else { inner[at] }
                    };
                    self.flat(triangle.map(vertex).into_iter().rev(), DVec3::NEG_Z);
                }
            }
        }
    }

    /// The faces between an outer and an inner row of vertices that begin and end side by side.
    fn stitch(&mut self, outer: &[Vertex], inner: &[Vertex]) {
        if let ([a, b], [d, c]) = (outer, inner) {
            self.face([*a, *b, *c, *d], true);
            return;
        }
        for triangle in zip_up(outer.len(), inner.len()) {
            let vertex =
                |(on_outer, at): (bool, usize)| if on_outer { outer[at] } else { inner[at] };
            self.face(triangle.map(vertex), true);
        }
    }

    pub(super) fn finish(mut self, lift: f64) -> CapMesh {
        for position in &mut self.mesh.positions {
            position.z += lift;
        }
        self.mesh
    }
}

/// The triangles between an outer and an inner row of so many vertices that begin and end side by
/// side, counter-clockwise if the inner row is on the left of the outer one. Each corner is a place
/// in the outer row (`true`) or in the inner one.
///
/// They go along both rows at an even pace: the next triangle steps on in the row that is behind.
fn zip_up(outer: usize, inner: usize) -> Vec<[(bool, usize); 3]> {
    let (outer_steps, inner_steps) = (outer - 1, inner - 1);
    let (mut i, mut j) = (0, 0);
    let mut triangles = Vec::with_capacity(outer_steps + inner_steps);
    while i < outer_steps || j < inner_steps {
        let outer_next = (i + 1) * inner_steps <= (j + 1) * outer_steps;
        if j == inner_steps || (i < outer_steps && outer_next) {
            triangles.push([(true, i), (true, i + 1), (false, j)]);
            i += 1;
        } else {
            triangles.push([(true, i), (false, j + 1), (false, j)]);
            j += 1;
        }
    }
    triangles
}

/// The mesh of a rectangular cap, or of a rectangular part of one. `print` is the printed top in
/// plan, if the legend shows on this part.
#[must_use]
pub fn cap(params: &CapParams, detail: Detail, print: Option<Rect>) -> CapMesh {
    let mut builder = Builder::new(detail, print);
    let surface = CapSurface::from(params);
    let cells = cells(params, &surface, detail);
    let foot = builder.cap(&surface, cells);
    builder.close(foot);
    builder.finish(params.lift)
}

/// The mesh of an L-shaped cap. `print` is the printed top in plan, if it has a legend.
#[must_use]
pub fn poly_cap(params: &PolyParams, detail: Detail, print: Option<Rect>) -> CapMesh {
    let mut builder = Builder::new(detail, print);
    let (foot, _) = builder.poly_cap(params);
    builder.close(foot);
    builder.finish(params.lift)
}

/// The mesh of a hollow cap that is one loft: its outside like that of a solid one, face by face,
/// and an inside of the same shape. `None` if the outside is no loft, or one of another kind.
#[must_use]
pub fn hollow(
    outside: &Solid,
    inside: &Inside,
    detail: Detail,
    print: Option<Rect>,
) -> Option<CapMesh> {
    let mut builder = Builder::new(detail, print);
    let (outer, inner, marks) = match (outside, &inside.loft) {
        (Solid::Cap(outside), AnyLoft::Cap(within)) => {
            let surface = CapSurface::from(&**outside);
            let cells = cells(outside, &surface, detail);
            let outer = builder.cap(&surface, cells);
            builder.go_inside(inside);
            // The same number of cells, so that a quad fits between each two.
            let inner = builder.cap(&CapSurface::from(&**within), cells);
            (outer, inner, vec![[0, 0]])
        }
        (Solid::Poly(outside), AnyLoft::Poly(within)) => {
            let (outer, outer_corners) = builder.poly_cap(outside);
            builder.go_inside(inside);
            let (inner, inner_corners) = builder.poly_cap(within);
            let corners = outer_corners.into_iter().zip(inner_corners);
            // Both ends of each corner's arc.
            let arc = detail.times(CORNER);
            let marks = corners.flat_map(|(o, i)| [[o, i], [o + arc, i + arc]]);
            (outer, inner, marks.collect())
        }
        _ => return None,
    };
    builder.come_out();
    builder.rim(&outer, &inner, &marks);
    Some(builder.finish(0.0))
}

/// The mesh of what is cut out of a cap to make it hollow. It goes on a little below the foot, so
/// that no faces coincide, but not far: the corners get tighter on the way down.
#[must_use]
pub fn cavity(inside: &Inside, detail: Detail) -> CapMesh {
    let mut builder = Builder::new(detail, None);
    builder.go_inside(inside);
    builder.turned = false;
    builder.levels.below = 0.1;
    let foot = match &inside.loft {
        AnyLoft::Cap(within) => {
            let surface = CapSurface::from(&**within);
            builder.cap(&surface, cells(within, &surface, detail))
        }
        AnyLoft::Poly(within) => builder.poly_cap(within).0,
    };
    builder.close(foot);
    builder.finish(0.0)
}

/// Segments of a corner of an L.
const CORNER: usize = 8;

/// The corners of the inner rectangle of a dish's grid, each level with both ends of its corner's
/// arc.
fn centres(surface: &CapSurface) -> [DVec2; 4] {
    let rim = |u: u32| surface.rib(f64::from(u)).rim();
    [(1, 0), (2, 3), (5, 4), (6, 7)].map(|(x, y)| DVec2::new(rim(x).x, rim(y).y))
}

/// How many cells that rectangle has along x and along y.
fn cells(params: &CapParams, surface: &CapSurface, detail: Detail) -> [usize; 2] {
    let curvature = surface.dish_curvature(params.top_rect());
    let centres = centres(surface);
    let cells =
        |length: f64, curvature: f64| ((length / detail.spacing(curvature)).ceil() as usize).max(2);
    [
        cells(centres[1].x - centres[0].x, curvature.x),
        cells(centres[2].y - centres[1].y, curvature.y),
    ]
}

impl Builder {
    /// From now on, faces are on the inside of a cap.
    fn go_inside(&mut self, inside: &Inside) {
        let roof = match &inside.loft {
            AnyLoft::Cap(within) => within.top_box(),
            AnyLoft::Poly(within) => within.top_box(),
        };
        self.side = Side::Inner {
            roof,
            lining: inside.lining,
            is_under_legend: inside.is_under_legend,
        };
        self.levels = Levels::INNER;
        self.turned = true;
    }

    /// From now on, faces are on the outside again, where nothing is printed.
    fn come_out(&mut self) {
        self.side = Side::Outer(None);
        self.turned = false;
    }

    /// The dish and the walls of a rectangular loft. The rectangle in the middle of the dish has so
    /// many cells along x and along y. Returns the ring of the foot.
    fn cap(&mut self, surface: &CapSurface, inner: [usize; 2]) -> Vec<Vertex> {
        let detail = self.detail;
        let centres = centres(surface);
        let rings = detail.times(4);
        let [columns, rows] = inner.map(|n| n + 2 * rings);

        let at = |[i, j]: [usize; 2]| j * (columns + 1) + i;
        let mut plan = vec![DVec2::ZERO; (columns + 1) * (rows + 1)];
        let [front, back] =
            [[0, 1], [3, 2]].map(|[left, right]| move |t| centres[left].lerp(centres[right], t));
        for j in 0..=inner[1] {
            for i in 0..=inner[0] {
                let [x, y] = [i as f64 / inner[0] as f64, j as f64 / inner[1] as f64];
                plan[at([i + rings, j + rings])] = front(x).lerp(back(x), y);
            }
        }
        let mut ribs = Vec::new();
        for ring in 0..rings {
            let inwards = ring as f64 / rings as f64;
            for (u, node) in ring_stations(rings - ring, inner).zip(ring_nodes(ring, columns, rows))
            {
                let rib = surface.rib(u);
                let corner = u as usize / 2;
                let along = (u - (2 * corner + 1) as f64).max(0.0);
                let target = centres[corner].lerp(centres[(corner + 1) % 4], along);
                plan[at(node)] = rib.rim().lerp(target, inwards);
                if ring == 0 {
                    ribs.push(rib);
                }
            }
        }

        let grid = self.vertices(plan.into_iter().map(|p| surface.dish(p)));
        for j in 0..rows {
            for i in 0..columns {
                let cell = [[i, j], [i + 1, j], [i + 1, j + 1], [i, j + 1]];
                self.face(cell.map(|node| grid[at(node)]), true);
            }
        }
        let rim = ring_nodes(0, columns, rows)
            .map(|node| grid[at(node)])
            .collect();
        self.skirt(surface, &ribs, rim)
    }

    /// The dish and the walls of an L-shaped loft. Returns the ring of the foot, and where in it each
    /// corner's arc begins.
    fn poly_cap(&mut self, params: &PolyParams) -> (Vec<Vertex>, [usize; 6]) {
        let surface = CapSurface::from(params);
        let detail = self.detail;
        let curvature = surface.dish_curvature(params.top_rect());
        let grid = LineGrid::new(params, curvature, detail);

        let nodes: Vec<_> = grid
            .nodes()
            .map(|node| {
                grid.has_node(node)
                    .then(|| self.vertex(surface.dish(grid.at(node))))
            })
            .collect();
        let vertex = |node| nodes[grid.index(node)].expect("the node is on a cell of the grid");
        for [i, j] in grid.nodes().filter(|node| grid.has_cell(*node)) {
            let cell = [[i, j], [i + 1, j], [i + 1, j + 1], [i, j + 1]];
            self.face(cell.map(vertex), true);
        }

        // The rim has the corners' arcs, both ends included, and on the sides a rib straight out from
        // every node of the grid's edge that is not behind an arc: the two are anchored to each other.
        let mut edge = Vec::new();
        let mut ribs = Vec::new();
        let mut anchors = Vec::new();
        let mut corners = [0; 6];
        let arc = detail.times(CORNER);
        for (side, corner) in corners.iter_mut().enumerate() {
            let start = (2 * side) as f64;
            *corner = ribs.len();
            ribs.extend((0..=arc).map(|i| surface.rib(start + i as f64 / arc as f64)));
            // The sides run along x and along y in turn.
            let across = side.is_multiple_of(2);
            let level = |at: DVec2| if across { at.x } else { at.y };
            let [from, to] = [1.0, 2.0].map(|u| level(surface.rib(start + u).rim()));
            for node in grid.side(side) {
                let along = (level(grid.at(node)) - from) / (to - from);
                if along > 0.0 && along < 1.0 {
                    anchors.push([ribs.len(), edge.len()]);
                    ribs.push(surface.rib(start + 1.0 + along));
                }
                edge.push(vertex(node));
            }
        }
        let rim = self.vertices(ribs.iter().map(|rib| surface.dish(rib.rim())));
        for (i, from) in anchors.iter().enumerate() {
            let to = anchors[(i + 1) % anchors.len()];
            self.stitch(&run(&rim, from[0], to[0]), &run(&edge, from[1], to[1]));
        }
        (self.skirt(&surface, &ribs, rim), corners)
    }
}

/// The places round a rectangular outline of a ring of the dish's grid, from the middle of the
/// front left corner. `half` is the number of segments of half a corner, `sides` that of the front
/// and of the right side.
fn ring_stations(half: usize, sides: [usize; 2]) -> impl Iterator<Item = f64> {
    let piece = |piece: usize, segments: usize| {
        (0..segments).map(move |i| piece as f64 + i as f64 / segments as f64)
    };
    let round = (0..4).flat_map(move |corner| {
        piece(2 * corner, 2 * half).chain(piece(2 * corner + 1, sides[corner % 2]))
    });
    round.clone().skip(half).chain(round.take(half))
}

/// The nodes of a grid that are `ring` steps from its edge, counter-clockwise from the front left.
fn ring_nodes(ring: usize, columns: usize, rows: usize) -> impl Iterator<Item = [usize; 2]> {
    let (right, back) = (columns - ring, rows - ring);
    let front_side = (ring..right).map(move |i| [i, ring]);
    let right_side = (ring..back).map(move |j| [right, j]);
    let back_side = (ring + 1..=right).rev().map(move |i| [i, back]);
    let left_side = (ring + 1..=back).rev().map(move |j| [ring, j]);
    front_side
        .chain(right_side)
        .chain(back_side)
        .chain(left_side)
}

/// A closed ring's vertices from one place to another.
fn run(ring: &[Vertex], from: usize, to: usize) -> Vec<Vertex> {
    let to = if to > from { to } else { to + ring.len() };
    (from..=to).map(|i| ring[i % ring.len()]).collect()
}

/// The grid of an L-shaped dish: lines along x and y, some of them through the sides of an L that
/// is a little smaller than the top outline, the others evenly between.
struct LineGrid {
    outline: [DVec2; 6],
    x: Vec<f64>,
    y: Vec<f64>,
}

impl LineGrid {
    fn new(params: &PolyParams, curvature: DVec2, detail: Detail) -> Self {
        /// How far inside the top's edge it stops.
        const MARGIN: f64 = 1.2;
        let top = &params.top;
        // The edge comes in at the corners where the sides sway.
        let margin = MARGIN + 2.0 * params.narrowing();
        let along = |i: usize| (top[(i + 1) % 6].at - top[i % 6].at).normalize();
        let outline =
            std::array::from_fn(|i| top[i].at + (along(i + 5).perp() + along(i).perp()) * margin);
        Self {
            outline,
            x: grid_lines(outline.map(|p| p.x), detail.spacing(curvature.x)),
            y: grid_lines(outline.map(|p| p.y), detail.spacing(curvature.y)),
        }
    }

    /// Every crossing of two lines, row by row. Some are outside the L.
    fn nodes(&self) -> impl Iterator<Item = [usize; 2]> {
        let columns = self.x.len();
        (0..self.y.len()).flat_map(move |j| (0..columns).map(move |i| [i, j]))
    }

    /// The place of a node in [`Self::nodes`].
    fn index(&self, [i, j]: [usize; 2]) -> usize {
        j * self.x.len() + i
    }

    fn at(&self, [i, j]: [usize; 2]) -> DVec2 {
        DVec2::new(self.x[i], self.y[j])
    }

    /// Whether the cell to the back right of a node is in the L.
    fn has_cell(&self, [i, j]: [usize; 2]) -> bool {
        if i >= self.x.len() - 1 || j >= self.y.len() - 1 {
            return false;
        }
        let middle = self.at([i, j]).midpoint(self.at([i + 1, j + 1]));
        // As many sides to its left as not: outside.
        (0..6)
            .filter(|&k| {
                let (from, to) = (self.outline[k], self.outline[(k + 1) % 6]);
                (from.y > middle.y) != (to.y > middle.y) && from.x < middle.x
            })
            .count()
            % 2
            == 1
    }

    /// Whether a node is a corner of a cell in the L.
    fn has_node(&self, [i, j]: [usize; 2]) -> bool {
        // Wraps to a place that is off the grid too.
        let before = |line: usize| line.wrapping_sub(1);
        [
            [i, j],
            [before(i), j],
            [i, before(j)],
            [before(i), before(j)],
        ]
        .into_iter()
        .any(|cell| self.has_cell(cell))
    }

    /// The nodes along a side of the L, without the last.
    fn side(&self, side: usize) -> Vec<[usize; 2]> {
        let node = |corner: DVec2| {
            let line = |lines: &[f64], at: f64| lines.partition_point(|l| *l < at - SAME_LINE);
            [line(&self.x, corner.x), line(&self.y, corner.y)]
        };
        let [from, to] = [side, side + 1].map(|corner| node(self.outline[corner % 6]));
        let steps = |from: usize, to: usize| -> Vec<usize> {
            if from < to {
                (from..to).collect()
            } else {
                (to + 1..=from).rev().collect()
            }
        };
        if side.is_multiple_of(2) {
            steps(from[0], to[0])
                .into_iter()
                .map(|i| [i, from[1]])
                .collect()
        } else {
            steps(from[1], to[1])
                .into_iter()
                .map(|j| [from[0], j])
                .collect()
        }
    }
}

/// Stops closer together than this, in mm, are one line of a grid.
const SAME_LINE: f64 = 1e-6;

/// Lines through every stop, and evenly between them no further apart than `spacing`.
fn grid_lines(mut stops: [f64; 6], spacing: f64) -> Vec<f64> {
    stops.sort_by(f64::total_cmp);
    let mut lines = vec![stops[0]];
    for stop in stops {
        let from = lines[lines.len() - 1];
        let gap = stop - from;
        if gap > SAME_LINE {
            let cells = (gap / spacing - 1e-9).ceil();
            lines.extend((1..=cells as u32).map(|i| from + gap * f64::from(i) / cells));
        }
    }
    lines
}

/// The mesh of a homing bar or nub: rings round the x axis between two poles. `print` is the
/// printed top in plan of the cap that it stands on, whose legend runs over it.
#[must_use]
pub fn capsule(params: &Capsule, detail: Detail, print: Option<Rect>) -> CapMesh {
    let mut builder = Builder::new(detail, print);
    let &Capsule {
        centre,
        half,
        radius,
    } = params;
    let on_surface = |end: f64, normal: DVec3| SurfacePoint {
        at: centre + DVec3::X * end + normal * radius,
        normal,
    };
    // Each ring's end of the axis and its angle from the equator. A sphere has one equator.
    let rings = detail.times(6);
    let angle = |ring: usize| FRAC_PI_2 * ring as f64 / rings as f64;
    let right = (0..rings).rev().map(|ring| (half, angle(ring)));
    let left = (usize::from(half <= 0.0)..rings).map(|ring| (-half, -angle(ring)));

    let sides = detail.times(24);
    let pole = builder.vertex(on_surface(half, DVec3::X));
    let mut last = Vec::new();
    for (end, angle) in right.chain(left) {
        let (sin, cos) = angle.sin_cos();
        let ring = builder.vertices((0..sides).map(|i| {
            let round = DVec2::from_angle(TAU * i as f64 / sides as f64) * cos;
            on_surface(end, DVec3::new(sin, round.x, round.y))
        }));
        if last.is_empty() {
            builder.fan(pole, &ring);
        } else {
            builder.band(&ring, &last, true);
        }
        last = ring;
    }
    let pole = builder.vertex(on_surface(-half, DVec3::NEG_X));
    last.reverse();
    builder.fan(pole, &last);
    builder.finish(0.0)
}

/// The mesh of a prism that caps are cut with. Nothing is printed on it.
#[must_use]
pub fn prism(params: &Prism, detail: Detail) -> CapMesh {
    let mut builder = Builder::new(detail, None);
    // The outline is seen from where the prism ends: from above, or from the front.
    let Prism { x, y, z, .. } = *params;
    let (up, viewer, height, depths) = match params.axis {
        Axis::Z => (DVec3::Y, DVec3::Z, y, z),
        Axis::Y => (DVec3::Z, DVec3::NEG_Y, z, [-y[1], -y[0]]),
    };
    let in_space = |at: DVec2| DVec3::X * at.x + up * at.y;

    // The outline's points, each with the normals at both ends of the segment that starts there.
    let mut outline = Vec::new();
    let ([left, right], [bottom, top], radii) = (x, height, &params.corners);
    for (corner, radius, out, next) in [
        ([right, top], radii.back_right, DVec2::X, DVec2::Y),
        ([left, top], radii.back_left, DVec2::Y, DVec2::NEG_X),
        ([left, bottom], radii.front_left, DVec2::NEG_X, DVec2::NEG_Y),
        ([right, bottom], radii.front_right, DVec2::NEG_Y, DVec2::X),
    ] {
        let centre = DVec2::from(corner) - (out + next) * radius;
        let segments = if radius > 0.0 { detail.times(8) } else { 0 };
        let normal = |i: usize| {
            let (sin, cos) = (FRAC_PI_2 * i as f64 / segments as f64).sin_cos();
            out * cos + next * sin
        };
        outline.extend(
            (0..segments).map(|i| (centre + normal(i) * radius, [normal(i), normal(i + 1)])),
        );
        outline.push((centre + next * radius, [next; 2]));
    }

    let [lower, upper] = depths.map(|depth| {
        builder.vertices(outline.iter().map(|(at, _)| SurfacePoint {
            at: in_space(*at) + viewer * depth,
            normal: viewer,
        }))
    });
    for (i, (_, normals)) in outline.iter().enumerate() {
        let j = (i + 1) % outline.len();
        let [from, to] = normals.map(in_space);
        builder.face(
            [
                (lower[i], from),
                (lower[j], to),
                (upper[j], to),
                (upper[i], from),
            ]
            .map(|(vertex, normal)| Vertex { normal, ..vertex }),
            false,
        );
    }
    builder.flat(lower.into_iter().rev(), -viewer);
    builder.flat(upper, viewer);
    builder.finish(0.0)
}
