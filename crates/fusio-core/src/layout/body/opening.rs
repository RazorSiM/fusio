//! The openings of a body, from the keys of its layout: what is no key is body.
//!
//! Each key is open as far as the clearance round its cap goes. Where that leaves a strip of body
//! too thin to be made, or a small piece that keys surround on all sides, there is none. The same
//! goes for a piece with keys within, as the shell makes no island with an opening of its own.

use glam::DVec2;
use manifold3d::{CrossSection, FillRule, JoinType};

use super::design::Design;
use super::outline::{Corner, Opening, Ring, Rounding, order, rounded};
use crate::layout::stand::PITCH;

/// A strip of body that is narrower is open instead, in millimetres. The gap of a quarter unit
/// between two blocks of keys leaves 4.1.
const LEAST_STRIP: f64 = 3.0;

/// A piece of body that stands free among the keys needs a gap that is wider, in units. Half a unit
/// is enough, a quarter is not.
const LEAST_ISLAND: f64 = 0.45;

/// How far the tip of a sharp corner can be from where it was, in lengths of what a shape grows by.
const SHARPEST: f64 = 4.0;

/// How far angles can be apart that are the same, in degrees.
const SAME_ANGLE: f64 = 1e-6;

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
    /// Whether its sides are upright and level from above. A key that has been turned by a right
    /// angle is as straight as any other.
    pub fn is_straight(&self) -> bool {
        let quarters = self.rotation_deg / 90.0;
        (quarters - quarters.round()).abs() * 90.0 < SAME_ANGLE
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
    let cells = places.iter().flat_map(|place| &place.cells);
    let open: Vec<CrossSection> = cells.map(|cell| grown(&polygon(cell), around)).collect();
    let open = closed(&CrossSection::batch_union(&open), LEAST_STRIP);
    let open = without_crumbs(open, LEAST_ISLAND * PITCH - 2.0 * around);
    let pieces = open.simplify(FINEST).decompose();
    let mut openings: Vec<Opening> = pieces
        .iter()
        .filter_map(|piece| opening(piece, &rounding))
        .collect();
    openings.sort_by(|a, b| by_start(&a.edge, &b.edge));
    openings
}

/// One opening from its shape, whose rings have the opening on the left hand and not the body.
fn opening(piece: &CrossSection, rounding: &Rounding) -> Option<Opening> {
    let rings = piece.to_polygons();
    let rings = rings.iter().map(|ring| {
        let corners: Vec<DVec2> = ring.iter().rev().copied().map(DVec2::from).collect();
        rounded(&corners, rounding)
    });
    let mut rings: Vec<Ring> = rings.collect();
    rings.sort_by(by_start);
    // The islands are within its edge, so that is the one that starts first.
    let mut rings = rings.into_iter();
    Some(Opening {
        edge: rings.next()?,
        islands: rings.collect(),
    })
}

/// The openings without the pieces of body among them that are narrower than this or have an
/// opening of their own.
fn without_crumbs(open: CrossSection, least: f64) -> CrossSection {
    let bounds = open.bounds();
    let ([left, front], [width, depth]) = (bounds.min(), bounds.dimensions());
    let frame =
        CrossSection::square(width + 2.0, depth + 2.0, false).translate(left - 1.0, front - 1.0);
    // Within the frame there is one piece round everything, and those that keys surround.
    let body = frame.difference(&open).decompose();
    let pieces = body.len();
    let kept: Vec<CrossSection> = body
        .into_iter()
        .filter(|piece| {
            let round_everything = piece.bounds().min()[0] < left;
            let island = || piece.num_contour() == 1 && !grown(piece, -least / 2.0).is_empty();
            round_everything || island()
        })
        .collect();
    if kept.len() == pieces {
        open
    } else {
        frame.difference(&CrossSection::batch_union(&kept))
    }
}

/// A shape without gaps that are narrower than this.
fn closed(shape: &CrossSection, least: f64) -> CrossSection {
    grown(&grown(shape, least / 2.0), -least / 2.0)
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
    fn a_small_piece_among_the_keys_is_open_and_a_larger_one_an_island() {
        for (w, h) in [(0.25, 1.0), (1.0, 0.25), (0.4, 0.4), (0.4, 3.0)] {
            let openings = open(&round_a_gap(w, h));
            assert_eq!(openings.len(), 1);
            assert!(openings[0].islands.is_empty(), "{w} x {h}");
        }
        for (w, h) in [(0.5, 1.0), (1.0, 0.5), (0.5, 0.5), (1.0, 1.0)] {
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

    #[test]
    fn no_wall_comes_near_a_key_and_all_roundings_fit() {
        for seed in 0..300 {
            let keys = scattered(seed);
            let openings = open(&keys);
            let rings = openings
                .iter()
                .flat_map(|opening| std::iter::once(&opening.edge).chain(&opening.islands));
            for ring in rings {
                for (i, corner) in ring.iter().enumerate() {
                    let next = &ring[(i + 1) % ring.len()];
                    let side = next.at - corner.at;
                    assert!(side.x == 0.0 || side.y == 0.0, "{seed}: {side}");
                    // All corners are right angles, so each takes its radius of the side.
                    let room = side.length();
                    assert!(corner.radius + next.radius < room, "{seed}: {room}");
                    // The wall is as far from all cells as it has to be.
                    let (min, max) = (corner.at.min(next.at), corner.at.max(next.at));
                    let near = keys.iter().any(|key| {
                        let [back_left, _, front_right, _] = key.cells[0];
                        let reach = DVec2::splat(AROUND - 1e-6);
                        let low = DVec2::new(back_left.x, front_right.y) - reach;
                        let high = DVec2::new(front_right.x, back_left.y) + reach;
                        min.cmplt(high).all() && max.cmpgt(low).all()
                    });
                    assert!(!near, "{seed}: {} to {}", corner.at, next.at);
                }
            }
            let mut turned_round = keys;
            turned_round.reverse();
            for key in &mut turned_round {
                key.cells[0].reverse();
            }
            assert_eq!(open(&turned_round), openings, "{seed}");
        }
    }
}
