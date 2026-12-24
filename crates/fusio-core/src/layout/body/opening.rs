//! The openings of a body, from the keys of its layout: what is no key is body.
//!
//! Each key is open as far as the clearance round its cap goes, and a gap from a quarter unit up is
//! body. If keys surround it on all sides, it is an island on the plate. Where a gap leaves a strip
//! too thin to be made, or no more than a crumb, there is no body. The same goes for a piece with
//! keys within, as the shell makes no island with an opening of its own.
//!
//! Between two blocks of keys that stand at different angles there is a wedge. Where it is narrow it
//! is open, and from about half a unit up it is body as any other gap. Between blocks that lean away
//! from each other it is body everywhere, as in the middle of an Alice.

use std::collections::BTreeMap;

use glam::DVec2;
use manifold3d::{CrossSection, FillRule, JoinType};

use super::design::Design;
use super::outline::{Corner, Opening, Ring, Rounding, order, rounded};
use crate::layout::stand::PITCH;

/// A strip of body that is narrower is open instead, in millimetres. The gap of a quarter unit
/// between two blocks of keys leaves 4.1.
const LEAST_STRIP: f64 = 3.0;

/// A piece of body that stands free among the keys needs a gap that is longer, in units. Half a unit
/// is enough. What is shorter is a crumb, such as where two gaps cross.
const LEAST_ISLAND: f64 = 0.45;

/// A neck of body between two corners of openings that is narrower is open instead, in millimetres.
/// It can be narrower than a strip, because the roundings of both corners make it wider.
const LEAST_NECK: f64 = 2.0;

/// Where a wedge between two blocks of keys is wider, it is body, in units. A gap between keys that
/// stand alike is body from a quarter unit up, but a wedge would have a long thin point there.
const WEDGE: f64 = 0.45;

/// How near shapes are that touch, in millimetres.
const TOUCH: f64 = 0.05;

/// How far the tip of a sharp corner can be from where it was, in lengths of what a shape grows by.
const SHARPEST: f64 = 4.0;

/// The parts of a degree that angles are told apart by.
const PARTS_OF_DEGREE: f64 = 1e6;

/// How far a corner can be from the line between its neighbours and still be none, in millimetres.
const FINEST: f64 = 1e-6;

/// What a key covers of the plate, in millimetres in the plate's frame.
#[derive(Debug, Clone, PartialEq)]
pub struct Place {
    /// The corners of its cells, which are rectangles: one, or the two of an L.
    pub cells: Vec<[DVec2; 4]>,
    /// How far they have been turned, in degrees clockwise from above.
    pub rotation_deg: f64,
}

impl Place {
    /// How far its sides are from upright and level: from over -45 to 45 degrees, clockwise, as a
    /// whole number of [`PARTS_OF_DEGREE`]. A key that is turned by a right angle is as straight as
    /// any other.
    fn slant(&self) -> i64 {
        let [right, half] = [90.0, 45.0].map(|degrees: f64| (degrees * PARTS_OF_DEGREE) as i64);
        let turned = ((self.rotation_deg * PARTS_OF_DEGREE).round() as i64).rem_euclid(right);
        if turned > half {
            turned - right
        } else {
            turned
        }
    }

    pub fn is_straight(&self) -> bool {
        self.slant() == 0
    }
}

/// The openings for keys in these places, from the left. `gap` is how far a cap's foot stays within
/// its cell on each side.
#[must_use]
pub fn openings(places: &[Place], gap: f64, design: &Design) -> Vec<Opening> {
    let around = design.clearance - gap;
    let rounding = Rounding {
        corner: design.block_radius,
        hollow: design.field_radius,
        depth: design.field_edge.reach(),
        spare: 0.0,
    };
    let blocks = blocks(places, around);
    let pairs = blocks.iter().enumerate();
    let pairs = pairs.flat_map(|(n, one)| blocks[n + 1..].iter().map(move |other| (one, other)));
    let wedges = pairs
        .filter(|((slant, _), (other, _))| slant.signum() * other.signum() >= 0)
        .flat_map(|((_, one), (_, other))| wedges(one, other, WEDGE * PITCH - 2.0 * around));
    let wedges: Vec<CrossSection> = wedges.collect();
    let blocks = blocks.into_iter().map(|(_, block)| block);
    let open = CrossSection::batch_union(&blocks.chain(wedges).collect::<Vec<_>>());
    let open = without_necks(closed(&open, LEAST_STRIP));
    let open = without_crumbs(open, LEAST_ISLAND * PITCH - 2.0 * around);
    let pieces = open.simplify(FINEST).decompose();
    let mut openings: Vec<Opening> = pieces
        .iter()
        .filter_map(|piece| opening(piece, &rounding))
        .collect();
    openings.sort_by(|a, b| by_start(&a.edge, &b.edge));
    openings
}

/// The corners of what is open for each of these keys by itself.
pub fn corners(places: &[Place], around: f64) -> Vec<DVec2> {
    let cells = places.iter().flat_map(|place| &place.cells);
    let open = cells.flat_map(|cell| grown(&polygon(cell), around).to_polygons().concat());
    open.map(DVec2::from).collect()
}

/// A ring that goes further by this on all sides, with round corners.
pub fn grown_round(ring: &[DVec2], by: f64) -> Vec<DVec2> {
    /// The corners of a whole circle.
    const SEGMENTS: i32 = 64;
    let grown = polygon(ring).offset(by, JoinType::Round, SHARPEST, SEGMENTS);
    let corners = grown.to_polygons().concat().into_iter();
    corners.map(DVec2::from).collect()
}

/// One opening from its shape.
fn opening(piece: &CrossSection, rounding: &Rounding) -> Option<Opening> {
    let rings = walls(piece);
    let mut rings: Vec<Ring> = rings.iter().map(|ring| rounded(ring, rounding)).collect();
    rings.sort_by(by_start);
    // The islands are within its edge, so that is the one that starts first.
    let mut rings = rings.into_iter();
    Some(Opening {
        edge: rings.next()?,
        islands: rings.collect(),
    })
}

/// What is open for the keys of each slant by themselves, so that a gap between keys that stand
/// alike is body, whatever is beside them.
fn blocks(places: &[Place], around: f64) -> Vec<(i64, CrossSection)> {
    let mut by_slant: BTreeMap<i64, Vec<CrossSection>> = BTreeMap::new();
    for place in places {
        let cells = place.cells.iter();
        let cells = cells.map(|cell| grown(&polygon(cell), around));
        by_slant.entry(place.slant()).or_default().extend(cells);
    }
    let blocks = by_slant.into_iter();
    blocks
        .map(|(slant, cells)| {
            let block = closed(&CrossSection::batch_union(&cells), LEAST_STRIP);
            (slant, block)
        })
        .collect()
}

/// The wedges between two blocks: what is between the two of them where that is narrower than this.
fn wedges(one: &CrossSection, other: &CrossSection, widest: f64) -> Vec<CrossSection> {
    let both = one.union(other);
    // A gap within one of them is not between the two.
    let alone = closed(one, widest).union(&closed(other, widest));
    let between = closed(&both, widest).difference(&alone);
    let touches = |piece: &CrossSection, block| !grown(piece, TOUCH).intersection(block).is_empty();
    let pieces = between.decompose().into_iter();
    pieces
        .filter(|piece| touches(piece, one) && touches(piece, other))
        .collect()
}

/// The openings with a way through each neck of body that is too narrow.
fn without_necks(mut open: CrossSection) -> CrossSection {
    /// More than it takes until a way brings about no new neck.
    const ROUNDS: usize = 8;
    for _ in 0..ROUNDS {
        let ways: Vec<CrossSection> = necks(&open).iter().map(way_through).collect();
        if ways.is_empty() {
            break;
        }
        let ways = CrossSection::batch_union(&ways);
        open = closed(&open.union(&ways), LEAST_STRIP);
    }
    open
}

/// Where a corner of an opening is so close to another wall that there is only a neck of body
/// between the two.
struct Neck {
    corner: DVec2,
    /// The nearest place on the wall.
    wall: DVec2,
    /// The way out of the opening at the corner.
    out: DVec2,
}

fn necks(open: &CrossSection) -> Vec<Neck> {
    /// What a neck has to connect to be one, in square millimetres. Less is only the tip of a
    /// corner of the body.
    const LEAST_AREA: f64 = 4.0;
    let rings = walls(open);
    let mut necks = Vec::new();
    for (r, ring) in rings.iter().enumerate() {
        let n = ring.len();
        for (i, &corner) in ring.iter().enumerate() {
            let arriving = corner - ring[(i + n - 1) % n];
            let leaving = ring[(i + 1) % n] - corner;
            if arriving.perp_dot(leaving) >= 0.0 {
                // The body is within this corner, and not round it.
                continue;
            }
            let sides = rings.iter().enumerate().flat_map(|(other, ring)| {
                let ends = (0..ring.len()).map(|k| [ring[k], ring[(k + 1) % ring.len()]]);
                ends.enumerate().map(move |(k, ends)| (other, k, ends))
            });
            let near = sides
                .map(|(other, k, ends)| (other, k, nearest(corner, ends)))
                .filter(|(_, _, wall)| corner.distance(*wall) < LEAST_NECK)
                .filter(|&(other, k, wall)| other != r || cut_off(ring, i, k, wall) > LEAST_AREA)
                .map(|(_, _, wall)| wall)
                .filter(|wall| {
                    let middle = corner.midpoint(*wall);
                    open.winding_number(middle.x, middle.y) == 0
                });
            let out = arriving.normalize() - leaving.normalize();
            necks.extend(near.map(|wall| Neck { corner, wall, out }));
        }
    }
    necks
}

/// The area of body that is cut off by a line from a corner of a ring to a place on one of its
/// sides: the smaller one of the two parts, if both are body.
fn cut_off(ring: &[DVec2], corner: usize, side: usize, place: DVec2) -> f64 {
    let n = ring.len();
    let part = |from: usize, to: usize| {
        let steps = (to + n - from) % n;
        let corners = (from..=from + steps).map(|i| ring[i % n]);
        area(&corners.chain([place]).collect::<Vec<_>>())
    };
    let parts = [part(corner, side), part((side + 1) % n, corner)];
    let body = parts.into_iter().filter(|part| *part >= 0.0);
    body.fold(f64::MAX, f64::min)
}

/// A way through a neck, as wide as the least strip.
fn way_through(neck: &Neck) -> CrossSection {
    let along = (neck.wall - neck.corner).try_normalize();
    let along = along.unwrap_or(neck.out.normalize()) * LEAST_STRIP / 2.0;
    let across = along.perp();
    polygon(&[
        neck.corner - along - across,
        neck.wall + along - across,
        neck.wall + along + across,
        neck.corner - along + across,
    ])
}

/// The place on a wall that is nearest to another one.
fn nearest(to: DVec2, [start, end]: [DVec2; 2]) -> DVec2 {
    let wall = end - start;
    let share = (to - start).dot(wall) / wall.length_squared();
    start + wall * share.clamp(0.0, 1.0)
}

/// The area within a ring, which is positive if that is on the left hand.
fn area(ring: &[DVec2]) -> f64 {
    let next = ring.iter().cycle().skip(1);
    ring.iter()
        .zip(next)
        .map(|(a, b)| a.perp_dot(*b))
        .sum::<f64>()
        / 2.0
}

/// The rings round a shape of openings, with the body on the left hand.
fn walls(open: &CrossSection) -> Vec<Vec<DVec2>> {
    let rings = open.to_polygons();
    let turned_round = |ring: &Vec<[f64; 2]>| ring.iter().rev().copied().map(DVec2::from).collect();
    rings.iter().map(turned_round).collect()
}

/// A box round the openings, with some room.
fn frame(open: &CrossSection) -> CrossSection {
    let bounds = open.bounds();
    let ([left, front], [width, depth]) = (bounds.min(), bounds.dimensions());
    CrossSection::square(width + 2.0, depth + 2.0, false).translate(left - 1.0, front - 1.0)
}

/// The openings without the pieces of body among them that are shorter than this or have an opening
/// of their own.
fn without_crumbs(open: CrossSection, least: f64) -> CrossSection {
    let left = open.bounds().min()[0];
    let frame = frame(&open);
    // Within the frame there is one piece round everything, and those that keys surround.
    let body = frame.difference(&open).decompose();
    let pieces = body.len();
    let kept: Vec<CrossSection> = body
        .into_iter()
        .filter(|piece| {
            let round_everything = piece.bounds().min()[0] < left;
            round_everything || (piece.num_contour() == 1 && length(piece) > least)
        })
        .collect();
    if kept.len() == pieces {
        open
    } else {
        frame.difference(&CrossSection::batch_union(&kept))
    }
}

/// How long a piece is: along its longest side or across that, whichever is more.
fn length(piece: &CrossSection) -> f64 {
    let rings = walls(piece);
    let corners = rings.concat();
    let sides = rings.into_iter().flat_map(|ring| {
        let n = ring.len();
        (0..n).map(move |i| ring[(i + 1) % n] - ring[i])
    });
    let longest = sides.max_by(|a, b| a.length().total_cmp(&b.length()));
    let along = longest.unwrap_or_default().normalize_or_zero();
    let extent = |way: DVec2| {
        let reach = corners.iter().map(|corner| corner.dot(way));
        let least = reach.clone().fold(f64::INFINITY, f64::min);
        reach.fold(f64::NEG_INFINITY, f64::max) - least
    };
    extent(along).max(extent(along.perp()))
}

/// A shape without gaps that are narrower than this.
fn closed(shape: &CrossSection, least: f64) -> CrossSection {
    // Between walls that slant, a gap that is wide enough can come back longer than it was.
    grown(&grown(shape, least / 2.0), -least / 2.0).union(shape)
}

/// A shape that goes further by this on all sides, with its corners as they are.
fn grown(shape: &CrossSection, by: f64) -> CrossSection {
    shape.offset(by, JoinType::Miter, SHARPEST, 0)
}

fn polygon(corners: &[DVec2]) -> CrossSection {
    let corners: Vec<[f64; 2]> = corners.iter().map(DVec2::to_array).collect();
    // Whichever way round they go.
    CrossSection::from_simple_polygon_with_fill_rule(&corners, FillRule::NonZero)
}

/// The order of two rings by where they start.
fn by_start(a: &Ring, b: &Ring) -> std::cmp::Ordering {
    let start = |ring: &Ring| {
        ring.first()
            .map_or(DVec2::INFINITY, |corner: &Corner| corner.at)
    };
    order(start(a), start(b))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::layout::body::outline::LEAST_BEND;

    /// How far a cap's foot stays within its cell.
    const GAP: f64 = 0.475;

    /// How far an opening goes round a cell.
    const AROUND: f64 = 0.325;

    /// A key by its place and size in units, y down.
    fn key(x: f64, y: f64, w: f64, h: f64) -> Place {
        Place {
            cells: vec![cell(x, y, w, h)],
            rotation_deg: 0.0,
        }
    }

    fn cell(x: f64, y: f64, w: f64, h: f64) -> [DVec2; 4] {
        let corners = [(x, y), (x + w, y), (x + w, y + h), (x, y + h)];
        corners.map(|(x, y)| DVec2::new(x * PITCH, -y * PITCH))
    }

    /// Keys side by side from a place on, by their widths. A negative one is a gap.
    fn row(x: f64, y: f64, widths: &[f64]) -> Vec<Place> {
        let mut x = x;
        let mut keys = Vec::new();
        for width in widths {
            if *width > 0.0 {
                keys.push(key(x, y, *width, 1.0));
            }
            x += width.abs();
        }
        keys
    }

    /// As many rows of single keys, one under the other.
    fn block(x: f64, y: f64, [across, down]: [usize; 2]) -> Vec<Place> {
        let rows = (0..down).flat_map(|n| row(x, y + n as f64, &vec![1.0; across]));
        rows.collect()
    }

    /// The 60 % block, whose last row is given.
    fn sixty(y: f64, last: &[f64]) -> Vec<Place> {
        let wide = |first: f64, singles: usize, last: f64| {
            let mut widths = vec![1.0; singles + 2];
            widths[0] = first;
            widths[singles + 1] = last;
            widths
        };
        [
            row(0.0, y, &wide(1.0, 12, 2.0)),
            row(0.0, y + 1.0, &wide(1.5, 12, 1.5)),
            row(0.0, y + 2.0, &wide(1.75, 11, 2.25)),
            row(0.0, y + 3.0, &wide(2.25, 10, 2.75)),
            row(0.0, y + 4.0, last),
        ]
        .concat()
    }

    const LAST: [f64; 8] = [1.25, 1.25, 1.25, 6.25, 1.25, 1.25, 1.25, 1.25];

    /// The F row, and the two blocks right of a 60 % one.
    fn with_f_row(mut main: Vec<Place>) -> Vec<Place> {
        main.extend(row(
            0.0,
            0.0,
            &[
                1.0, -1.0, 1.0, 1.0, 1.0, 1.0, -0.5, 1.0, 1.0, 1.0, 1.0, -0.5, 1.0, 1.0, 1.0, 1.0,
                -0.25, 1.0, 1.0, 1.0,
            ],
        ));
        main.extend(block(15.25, 1.25, [3, 2]));
        main.extend(row(16.25, 4.25, &[1.0]));
        main.extend(row(15.25, 5.25, &[1.0; 3]));
        main
    }

    fn open(places: &[Place]) -> Vec<Opening> {
        openings(places, GAP, &Design::default())
    }

    /// The corners of a ring in units, y down, as far as the cells go that it is round. That leaves
    /// out what it goes further than they do.
    fn in_units(ring: &Ring) -> Vec<(f64, f64)> {
        let n = ring.len();
        let corner = |i: usize| {
            let [before, at, after] = [i + n - 1, i, i + 1].map(|i| ring[i % n].at);
            let out = [at - before, after - at].map(|side| -side.normalize().perp());
            let cell = (at + (out[0] + out[1]) * AROUND) / PITCH;
            let tidy = |v: f64| (v * 1e6).round() / 1e6 + 0.0;
            (tidy(cell.x), tidy(-cell.y))
        };
        (0..n).map(corner).collect()
    }

    #[test]
    fn a_front_row_that_is_shorter_leaves_a_block_at_each_side() {
        let mut keys = sixty(0.0, &[-1.5, 1.0, 1.5, 7.0, 1.5, 1.0, -1.5]);
        // In whatever order the keys come.
        let whole = open(&keys);
        keys.reverse();
        assert_eq!(open(&keys), whole);

        let [opening] = &whole[..] else {
            panic!("{} openings", whole.len());
        };
        assert_eq!(opening.islands.len(), 0);
        let (left, right, back) = (-0.325, 286.075, 0.325);
        let corners = [
            (left, back),
            (right, back),
            (right, -76.525),
            (257.5, -76.525),
            (257.5, -95.575),
            (28.25, -95.575),
            (28.25, -76.525),
            (left, -76.525),
        ];
        let corners = corners.map(|at| Corner {
            at: at.into(),
            radius: 1.2,
        });
        assert_eq!(opening.edge, corners);
    }

    #[test]
    fn what_is_no_key_is_body() {
        let main = |last: &[f64]| sixty(1.25, last);
        let mut full = with_f_row(main(&LAST));
        full.extend(block(18.5, 1.25, [3, 4]));
        full.extend(row(18.5, 5.25, &[2.0, 1.0]));
        full.push(key(21.5, 1.25, 1.0, 1.0));
        full.push(key(21.5, 2.25, 1.0, 2.0));
        full.push(key(21.5, 4.25, 1.0, 2.0));
        let mut gapped = sixty(0.0, &LAST);
        gapped.extend(block(15.25, 0.0, [1, 5]));
        // By its name, the corners of each opening from the left.
        let boards: [(&str, Vec<Place>, &[usize]); 7] = [
            ("60", sixty(0.0, &LAST), &[4]),
            (
                "winkeyless 60",
                sixty(0.0, &[1.5, -1.0, 1.5, 7.0, 1.5, -1.0, 1.5]),
                &[12],
            ),
            ("65 with a gap", gapped, &[4, 4]),
            (
                "tenkeyless",
                with_f_row(main(&LAST)),
                &[4, 4, 4, 4, 4, 4, 4, 8],
            ),
            ("full size", full, &[4, 4, 4, 4, 4, 4, 4, 8, 4]),
            ("ortho", block(0.0, 0.0, [12, 4]), &[4]),
            ("one key", block(0.0, 0.0, [1, 1]), &[4]),
        ];
        for (name, keys, corners) in boards {
            let openings = open(&keys);
            let edges = openings.iter().map(|opening| opening.edge.len());
            assert_eq!(edges.collect::<Vec<_>>(), corners, "{name}");
            assert!(openings.iter().all(|o| o.islands.is_empty()), "{name}");
            let corners = openings.iter().flat_map(|opening| &opening.edge);
            for corner in corners {
                assert_eq!(corner.radius, 1.2, "{name}");
            }
        }
    }

    #[test]
    fn a_gap_is_body_from_a_quarter_unit_up() {
        for (gap, pieces) in [(0.1, 1), (0.15, 1), (0.25, 2), (0.5, 2)] {
            let keys = row(0.0, 0.0, &[1.0, -gap, 1.0]);
            assert_eq!(open(&keys).len(), pieces, "{gap}");
        }
    }

    #[test]
    fn an_iso_enter_is_an_l() {
        let mut keys = [row(0.0, 0.0, &[1.0]), row(0.0, 1.0, &[1.25])].concat();
        keys.push(Place {
            cells: vec![cell(1.0, 0.0, 1.5, 1.0), cell(1.25, 1.0, 1.25, 1.0)],
            rotation_deg: 0.0,
        });
        // It fits its neighbours, so all is one box.
        let around = [(0.0, 0.0), (2.5, 0.0), (2.5, 2.0), (0.0, 2.0)];
        assert_eq!(in_units(&open(&keys)[0].edge), around);
        // On its own, it is seen.
        let alone = [
            (1.0, 0.0),
            (2.5, 0.0),
            (2.5, 2.0),
            (1.25, 2.0),
            (1.25, 1.0),
            (1.0, 1.0),
        ];
        assert_eq!(in_units(&open(&keys[2..])[0].edge), alone);
    }

    /// Keys all round a gap of this size.
    fn round_a_gap(w: f64, h: f64) -> Vec<Place> {
        let mut keys = row(0.0, 0.0, &[1.0, w, 1.0]);
        keys.push(key(0.0, 1.0, 1.0, h));
        keys.push(key(1.0 + w, 1.0, 1.0, h));
        keys.extend(row(0.0, 1.0 + h, &[1.0, w, 1.0]));
        keys
    }

    #[test]
    fn a_crumb_among_the_keys_is_open_and_any_other_piece_an_island() {
        // Too short, and too thin.
        for (w, h) in [(0.25, 0.25), (0.4, 0.4), (0.15, 3.0)] {
            let openings = open(&round_a_gap(w, h));
            assert_eq!(openings.len(), 1);
            assert!(openings[0].islands.is_empty(), "{w} x {h}");
        }
        let islands = [
            (0.25, 1.0),
            (1.0, 0.25),
            (0.25, 0.5),
            (0.4, 3.0),
            (0.5, 0.5),
            (1.0, 1.0),
        ];
        for (w, h) in islands {
            let openings = open(&round_a_gap(w, h));
            assert_eq!(openings.len(), 1);
            let [island] = &openings[0].islands[..] else {
                panic!("{w} x {h}");
            };
            // With the body on the left hand, from the front left. The edge goes the other way.
            let (right, front) = (1.0 + w, 1.0 + h);
            let corners = [(1.0, front), (right, front), (right, 1.0), (1.0, 1.0)];
            assert_eq!(in_units(island), corners);
            let (right, front) = (2.0 + w, 2.0 + h);
            let corners = [(0.0, 0.0), (right, 0.0), (right, front), (0.0, front)];
            assert_eq!(in_units(&openings[0].edge), corners);
        }
    }

    #[test]
    fn a_gap_between_rows_in_steps_is_an_island_for_each_row() {
        // A column a quarter unit beside rows that each begin a little further left, as on an Alice.
        let rows = (0..4).flat_map(|n| {
            let (x, y) = (1.0 - 0.208 * f64::from(n), f64::from(n));
            [key(x, y, 1.0, 1.0), key(x + 1.25, y, 3.0, 1.0)]
        });
        let openings = open(&rows.collect::<Vec<_>>());
        assert_eq!(openings.len(), 1);
        // The first is part of the body behind it, and the last of that in front.
        let islands: Vec<_> = openings[0].islands.iter().map(in_units).collect();
        assert_eq!(islands.len(), 2);
        for island in islands {
            let [front_left, _, back_right, _] = island[..] else {
                panic!("{island:?}")
            };
            let size = (back_right.0 - front_left.0, front_left.1 - back_right.1);
            assert!((size.0 - 0.25).abs() < 1e-6 && (size.1 - 1.0).abs() < 1e-6);
        }
    }

    #[test]
    fn a_piece_of_body_with_a_key_within_is_open() {
        // A quarter, half and a whole unit of body between a key and those round it.
        for wide in [0.25, 0.5, 1.0] {
            let gap = 1.0 + 2.0 * wide;
            let mut keys = round_a_gap(gap, gap);
            keys.push(key(1.0 + wide, 1.0 + wide, 1.0, 1.0));
            let openings = open(&keys);
            let islands = openings.iter().map(|opening| opening.islands.len());
            assert_eq!(islands.collect::<Vec<_>>(), [0], "{wide}");
        }
    }

    #[test]
    fn a_step_in_a_row_leaves_room_for_roundings() {
        // The most common one of 0.05 units stays. One of 0.02 is levelled, to the keys' good.
        let keys = |step: f64| [block(0.0, step, [2, 2]), block(2.0, 0.0, [2, 2])].concat();
        assert_eq!(open(&keys(0.05))[0].edge.len(), 8);
        let level = [(0.0, 0.0), (4.0, 0.0), (4.0, 2.02), (0.0, 2.02)];
        assert_eq!(in_units(&open(&keys(0.02))[0].edge), level);
    }

    /// Rows of keys with gaps and steps of all sizes: the same ones for the same number.
    fn scattered(seed: u64) -> Vec<Place> {
        let mut state = seed;
        let mut below = |n: u64| {
            state = state
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1_442_695_040_888_963_407);
            (state >> 33) % n
        };
        let mut keys = Vec::new();
        for y in 0..5 {
            let mut x = below(150) as f64 / 100.0;
            for _ in 0..8 {
                let width = 1.0 + below(5) as f64 / 4.0;
                // Up to a tenth of a unit further down, in some rows.
                let lower = if y == 4 {
                    below(11) as f64 / 100.0
                } else {
                    0.0
                };
                keys.push(key(x, f64::from(y) + lower, width, 1.0));
                x += width;
                if below(4) == 0 {
                    x += below(80) as f64 / 100.0;
                }
            }
        }
        keys
    }

    /// Turn keys about a place, by degrees clockwise.
    fn turned(keys: Vec<Place>, about: (f64, f64), degrees: f64) -> Vec<Place> {
        let about = DVec2::new(about.0, -about.1) * PITCH;
        let turn = DVec2::from_angle(-degrees.to_radians());
        let place = |key: Place| Place {
            cells: key
                .cells
                .into_iter()
                .map(|cell| cell.map(|at| about + turn.rotate(at - about)))
                .collect(),
            rotation_deg: key.rotation_deg + degrees,
        };
        keys.into_iter().map(place).collect()
    }

    /// Whether a place in units, y down, is open.
    fn is_open(openings: &[Opening], x: f64, y: f64) -> bool {
        let at = DVec2::new(x, -y) * PITCH;
        let within = |ring: &Ring| {
            let corners: Vec<DVec2> = ring.iter().map(|corner| corner.at).collect();
            polygon(&corners).winding_number(at.x, at.y) != 0
        };
        let mut openings = openings.iter();
        openings.any(|o| within(&o.edge) && !o.islands.iter().any(within))
    }

    #[test]
    fn a_right_angle_is_no_slant() {
        let slant = |rotation_deg: f64| Place {
            cells: Vec::new(),
            rotation_deg,
        };
        let slant = |degrees: f64| slant(degrees).slant() as f64 / PARTS_OF_DEGREE;
        for (degrees, expected) in [
            (0.0, 0.0),
            (90.0, 0.0),
            (-270.0, 0.0),
            (12.0, 12.0),
            (-12.0, -12.0),
            (102.0, 12.0),
            (348.0, -12.0),
            (45.0, 45.0),
            (-45.0, 45.0),
        ] {
            assert_eq!(slant(degrees), expected, "{degrees}");
        }
    }

    #[test]
    fn a_wedge_is_open_where_it_is_narrow_and_body_where_it_is_wide() {
        // A straight block, and two that lean away from each other. Within the first of those there
        // is half a unit between two columns.
        let foot = (3.15, 3.0);
        let columns = [block(3.15, 0.0, [1, 3]), block(4.65, 0.0, [2, 3])].concat();
        let right = turned(columns, foot, 12.0);
        let left = turned(block(8.5, 0.0, [3, 3]), (11.5, 3.0), -12.0);
        let open = open(&[block(0.0, 0.0, [3, 3]), right, left].concat());
        // The columns are one opening with the straight block, but for the second one.
        assert_eq!(open.len(), 3);
        for y in [0.2, 0.9, 1.4, 2.0, 2.5] {
            let wedge = 0.15 + (3.0 - y) * 12.0_f64.to_radians().tan();
            // The body in it has a blunt end, which is 0.4 units wide.
            let narrow = wedge < 0.4;
            assert_eq!(is_open(&open, 3.0 + wedge / 2.0, y), narrow, "{y}: {wedge}");
            let gap = turned(vec![key(4.4, y, 0.0, 0.0)], foot, 12.0);
            let gap = gap[0].cells[0][0] / PITCH;
            assert!(!is_open(&open, gap.x, -gap.y), "{y}");
        }
        // The middle is narrowest at the front.
        assert!(!is_open(&open, 7.4, 2.9));
    }

    #[test]
    fn a_neck_between_two_corners_is_open_if_it_is_too_narrow() {
        // Two keys that stand cornerwise, further and further apart. First they overlap.
        for (apart, pieces) in [
            (0.0, 1),
            (0.03, 1),
            (0.04, 1),
            (0.07, 1),
            (0.1, 1),
            (0.115, 2),
            (0.25, 2),
        ] {
            let keys = [
                key(0.0, 0.0, 1.0, 1.0),
                key(1.0 + apart, 1.0 + apart, 1.0, 1.0),
            ];
            let openings = open(&keys);
            assert_eq!(openings.len(), pieces, "{apart}");
            let narrowest = (openings[0].edge.iter())
                .flat_map(|one| openings[0].edge.iter().map(move |other| (one, other)))
                .filter(|(one, other)| one.at != other.at)
                .map(|(one, other)| one.at.distance(other.at))
                .fold(f64::MAX, f64::min);
            // The way through is as wide as a strip of body has to be.
            if (0.04..0.115).contains(&apart) {
                assert!(
                    (narrowest - LEAST_STRIP).abs() < 1e-6,
                    "{apart}: {narrowest}"
                );
            }
        }
    }

    /// Whether a wall gets nearer to a cell than this.
    fn is_near([from, to]: [DVec2; 2], cell: [DVec2; 4], least: f64) -> bool {
        let middle = cell[0].midpoint(cell[2]);
        // The part of the wall that is on the inner side of all four, as shares of its length.
        let mut inside = [0.0_f64, 1.0_f64];
        for i in 0..4 {
            let start = cell[i];
            let mut out = (cell[(i + 1) % 4] - start).normalize().perp();
            if out.dot(middle - start) > 0.0 {
                out = -out;
            }
            let [at_start, at_end] = [from, to].map(|at| (at - start).dot(out) - least);
            if at_start >= 0.0 && at_end >= 0.0 {
                return false;
            }
            let crossing = at_start / (at_start - at_end);
            if at_start >= 0.0 {
                inside[0] = inside[0].max(crossing);
            } else if at_end >= 0.0 {
                inside[1] = inside[1].min(crossing);
            }
        }
        inside[0] < inside[1]
    }

    /// Check that no wall is nearer to a key than `least`, and that all roundings fit. Returns
    /// whether any wall is slanted.
    fn has_room(name: &str, keys: &[Place], openings: &[Opening], least: f64) -> bool {
        let rings = openings
            .iter()
            .flat_map(|opening| std::iter::once(&opening.edge).chain(&opening.islands));
        let mut slanted = false;
        for ring in rings {
            let n = ring.len();
            let takes = |i: usize| {
                let [before, at, after] = [i + n - 1, i, i + 1].map(|i| ring[i % n].at);
                let turn = (at - before).angle_to(after - at).abs();
                ring[i % n].radius * (turn / 2.0).tan()
            };
            for i in 0..n {
                let wall = [ring[i].at, ring[(i + 1) % n].at];
                let side = wall[1] - wall[0];
                slanted |= side.x != 0.0 && side.y != 0.0;
                let both = takes(i) + takes(i + 1);
                assert!(both < side.length(), "{name}: {both} of {}", side.length());
                let mut cells = keys.iter().flat_map(|key| &key.cells);
                let near = cells.any(|cell| is_near(wall, *cell, least));
                assert!(!near, "{name}: from {} to {}", wall[0], wall[1]);
            }
        }
        slanted
    }

    #[test]
    fn no_wall_comes_near_a_key_and_all_roundings_fit() {
        let mut slanted = 0;
        for seed in 0..300 {
            let keys = scattered(seed);
            let openings = open(&keys);
            let name = seed.to_string();
            slanted += usize::from(has_room(&name, &keys, &openings, AROUND - 1e-6));
            let mut turned_round = keys;
            turned_round.reverse();
            for key in &mut turned_round {
                key.cells[0].reverse();
            }
            assert_eq!(open(&turned_round), openings, "{seed}");
        }
        // Only ways through necks slant, and they are rare.
        assert!((1..15).contains(&slanted), "{slanted}");
    }

    #[test]
    fn turned_keys_have_as_much_room() {
        for seed in 0_u8..100 {
            // Up to 20 degrees, beside a straight block.
            let angle = f64::from(seed) / 5.0;
            let slanted = turned(scattered(1000 + u64::from(seed)), (0.0, 0.0), angle);
            let keys = [block(-4.0, 0.0, [2, 5]), slanted].concat();
            // Corners that hardly turn are none, which can cost a little.
            has_room(&angle.to_string(), &keys, &open(&keys), AROUND - LEAST_BEND);
        }
    }
}
