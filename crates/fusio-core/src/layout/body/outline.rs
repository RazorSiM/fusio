//! Where bodies are and what is open in them, from above.
//!
//! Everything is in the [plate's frame](crate::layout::stand), in millimetres: x to the right, y to
//! the back. [`super::opening`] makes the openings from a layout's keys, [`outer_edge`] goes round
//! them, and the shell sweeps its profiles round both. For that, a ring has to be clean: [`rounded`]
//! takes away the sides that are too short for the roundings at their ends, and makes the roundings
//! smaller where a side has too little room for both.

use std::f64::consts::FRAC_PI_2;
use std::ops::Add;

use glam::{DVec2, FloatExt};

use super::design::Design;
use crate::layout::halves::hull;

/// The least radius that a corner of the body keeps however far a profile goes in, in millimetres.
pub(super) const LEAST_RADIUS: f64 = 0.2;

/// The least radius of a corner that the body goes round, in millimetres. A profile makes it wider
/// on its way into the body, so it can be small.
const LEAST_HOLLOW: f64 = 0.05;

/// How much rounder the corners of an outer edge count than they are, in millimetres. Its walls lean
/// in, so its sides get shorter on their way down.
const LEANING: f64 = 3.5;

/// How near to a side of the keyboard the keys are that say how far its body goes to the front
/// there, in millimetres. That is two units.
const AT_THE_SIDE: f64 = 40.0;

/// How much of a side the roundings at its ends can take. Some of it always stays straight.
const MOST_ROUNDED: f64 = 0.98;

/// The least length of a side, in millimetres, however little its corners turn.
const LEAST_SIDE: f64 = 0.3;

/// A corner of the body that turns by less is none, in degrees.
const LEAST_TURN: f64 = 0.5;

/// A corner that is nearer to the line between its neighbours is none, in millimetres. For one that
/// the body goes round this is all that counts: without it, the wall is nearer to the keys.
pub(super) const LEAST_BEND: f64 = 0.02;

/// How far a corner can move to take a short side away, in lengths of that side.
const FURTHEST: f64 = 4.0;

/// The decimals of a place, in parts of a millimetre. Beyond them is only what computing leaves.
const DECIMALS: f64 = 1e9;

/// A corner of an outline.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Corner {
    /// Where it is before it is rounded.
    pub at: DVec2,
    /// The radius that it is rounded with, which is more than 0.
    pub radius: f64,
}

/// A closed outline of straight sides, walked with the body on the left hand: counter-clockwise
/// round a body and round an island, clockwise round an opening.
///
/// It turns at each corner, to either hand, but not right back. Each side is longer than what the roundings at its two ends take of it, and those of an outer edge
/// have some room to spare, because walls that lean in get shorter on their way down.
pub type Ring = Vec<Corner>;

/// A place in a body that is open for keys, down to the plate.
#[derive(Debug, Clone, PartialEq)]
pub struct Opening {
    pub edge: Ring,
    /// The pieces of body in it that stand on the plate, with keys all round and none within.
    pub islands: Vec<Ring>,
}

/// One body: its outer edge, and what is open in it.
#[derive(Debug, Clone, PartialEq)]
pub struct Outline {
    pub edge: Ring,
    pub openings: Vec<Opening>,
}

/// How far bodies with these outer edges go to the front.
pub(super) fn front<'a>(edges: impl IntoIterator<Item = &'a Ring>) -> f64 {
    let corners = edges.into_iter().flatten();
    corners.map(|corner| corner.at.y).fold(f64::MAX, f64::min)
}

/// What there is of something with the least radius at a corner, and with the one that is meant.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Limits {
    least: f64,
    meant: f64,
}

impl Limits {
    fn map(self, change: impl Fn(f64) -> f64) -> Self {
        Self {
            least: change(self.least),
            meant: change(self.meant),
        }
    }
}

impl Add for Limits {
    type Output = Self;

    fn add(self, other: Self) -> Self {
        Self {
            least: self.least + other.least,
            meant: self.meant + other.meant,
        }
    }
}

/// How the corners of a ring are meant to be rounded.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Rounding {
    /// The radius of a corner of the body.
    pub corner: f64,
    /// The radius of a corner that the body goes round.
    pub hollow: f64,
    /// How far the profile that is swept round the ring goes into the body. A right-angled corner
    /// of the body takes more than that of the sides next to it, whatever its radius.
    pub depth: f64,
    /// How much rounder the corners count than they are.
    pub spare: f64,
}

impl Rounding {
    /// None to speak of: it only needs corners that turn and sides that are more than specks.
    const NONE: Self = Self {
        corner: 0.0,
        hollow: 0.0,
        depth: 0.0,
        spare: 0.0,
    };

    /// The radius that is meant at a turn.
    ///
    /// A rounding that goes round a cap comes nearer to it than the walls do. In a corner that is
    /// sharper than a right angle it would come nearer still, so its radius is smaller there.
    fn meant(&self, turn: f64) -> f64 {
        /// Of right angles that are not quite right for the noise of the numbers.
        const NOISE: f64 = 1e-6;
        let cut_off = |turn: f64| 1.0 / (turn / 2.0).cos() - 1.0;
        if turn > 0.0 {
            self.corner
        } else if -turn < FRAC_PI_2 + NOISE {
            self.hollow
        } else {
            self.hollow * cut_off(FRAC_PI_2) / cut_off(turn)
        }
    }

    /// The least radius at a turn and the one that is meant, as the sides next to it feel them.
    fn radii(&self, turn: f64) -> Limits {
        let least = if turn > 0.0 {
            self.depth + LEAST_RADIUS
        } else {
            LEAST_HOLLOW
        };
        Limits {
            least,
            meant: self.meant(turn).max(least),
        }
    }

    /// What the least rounding of a turn takes of the sides next to it, and what the one that is
    /// meant takes.
    fn takes(&self, turn: f64) -> Limits {
        let reach = (turn.abs() / 2.0).tan();
        self.radii(turn).map(|radius| (radius + self.spare) * reach)
    }

    /// The radius at a turn that has this share of what is between the least and the one meant.
    fn radius(&self, turn: f64, share: f64) -> f64 {
        let meant = self.meant(turn);
        let radii = self.radii(turn);
        if share < 1.0 {
            meant.min(radii.least + (radii.meant - radii.least) * share)
        } else {
            meant
        }
    }
}

/// How the outer edge of a body goes round what is open in it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Shape {
    /// As a box.
    Box,
    /// As a box whose front follows the keys.
    FollowsInFront,
    /// It follows the keys all round.
    Follows,
}

/// The outer edge of a body, from the corners of all its openings: what the shape makes of them,
/// wider by what the design has in front, behind and at the sides. It starts at the front left.
#[must_use]
pub fn outer_edge(corners: &[DVec2], shape: Shape, design: &Design) -> Ring {
    let min = corners.iter().copied().fold(DVec2::INFINITY, DVec2::min);
    let max = corners
        .iter()
        .copied()
        .fold(DVec2::NEG_INFINITY, DVec2::max);
    let mut around = vec![min, DVec2::new(max.x, min.y), max, DVec2::new(min.x, max.y)];
    if shape == Shape::Follows {
        around = hull(corners);
    } else if shape == Shape::FollowsInFront {
        // How far the box goes to the front at either side, which is as far as the keys there do.
        let front = |beside: f64| {
            let near = corners
                .iter()
                .filter(|at| (at.x - beside).abs() <= AT_THE_SIDE);
            near.map(|at| at.y).fold(max.y, f64::min)
        };
        around[0].y = front(min.x);
        around[1].y = front(max.x);
        around.extend(corners);
        around = hull(&around);
    }
    let rounding = Rounding {
        corner: design.corner_radius,
        hollow: design.corner_radius,
        depth: (design.lower_edge.reach() + design.plinth_inset).max(design.top_edge.reach()),
        spare: LEANING,
    };
    let around = clean(&around, &Rounding::NONE);
    rounded(&widened(&around, design), &rounding)
}

/// A ring round a body with its walls further out by what the design has for the way that each
/// looks. A slanted one has something between what is meant for the sides and what for the front or
/// the back.
fn widened(ring: &[DVec2], design: &Design) -> Vec<DVec2> {
    let n = ring.len();
    let out = |i: usize| {
        let out = -(ring[(i + 1) % n] - ring[i % n]).normalize().perp();
        let ahead = if out.y < 0.0 {
            design.front
        } else {
            design.back
        };
        (out, design.side.lerp(ahead, out.y * out.y))
    };
    let corner = |i: usize| {
        let ((before, by), (after, other)) = (out(i + n - 1), out(i));
        // As far out as either wall wants it, at a right angle to that wall.
        ring[i] + (before.perp() * other - after.perp() * by) / before.perp_dot(after)
    };
    (0..n).map(corner).collect()
}

/// A ring through these corners, clean and with a radius at each. They are in order with the body
/// on the left hand. Where the ring starts does not depend on where they do.
#[must_use]
pub(super) fn rounded(corners: &[DVec2], rounding: &Rounding) -> Ring {
    let corners = clean(corners, rounding);
    let n = corners.len();
    let turns = turns(&corners);
    // How much of what the roundings want beyond the least each side can give them.
    let share = |i: usize| {
        let j = (i + 1) % n;
        let Limits { least, meant } = rounding.takes(turns[i]) + rounding.takes(turns[j]);
        let room = corners[i].distance(corners[j]) * MOST_ROUNDED;
        if meant <= room {
            1.0
        } else {
            ((room - least) / (meant - least)).max(0.0)
        }
    };
    let shares: Vec<f64> = (0..n).map(share).collect();
    let corner = |i: usize| Corner {
        at: corners[i],
        radius: rounding.radius(turns[i], shares[i].min(shares[(i + n - 1) % n])),
    };
    (0..n).map(corner).collect()
}

/// The same corners without those that hardly turn, and without the sides that are too short for the
/// least rounding at both ends. Where a wall has such a short step, it gives way to the keys and
/// never comes nearer to them.
fn clean(corners: &[DVec2], rounding: &Rounding) -> Vec<DVec2> {
    let mut ring = from_its_start(corners.iter().copied());
    while ring.len() > 3 {
        let n = ring.len();
        let turns = turns(&ring);
        let bends: Vec<f64> = (0..n)
            .map(|i| bend(ring[(i + n - 1) % n], ring[i], ring[(i + 1) % n]))
            .collect();
        let flattest = |is_flat: &dyn Fn(usize) -> bool| {
            let flat = (0..n).filter(|&i| is_flat(i));
            flat.min_by(|&a, &b| bends[a].total_cmp(&bends[b]))
        };
        let shortest = || {
            let sides = (0..n).map(|i| (ring[i].distance(ring[(i + 1) % n]), i));
            let short = sides.filter(|&(length, i)| {
                let both = rounding.takes(turns[i]) + rounding.takes(turns[(i + 1) % n]);
                length < LEAST_SIDE || length * MOST_ROUNDED < both.least
            });
            short.min_by(|a, b| a.0.total_cmp(&b.0))
        };
        // First what is no corner at all, so that both ends of a short side are some.
        if let Some(i) = flattest(&|i| bends[i] < 1.0 / DECIMALS) {
            ring.remove(i);
        } else if let Some((_, i)) = shortest() {
            ring.rotate_left(i);
            ring = without_first_side(&ring, [turns[i], turns[(i + 1) % n]]);
        } else if let Some(i) = flattest(&|i| {
            bends[i] < LEAST_BEND || (0.0..LEAST_TURN.to_radians()).contains(&turns[i])
        }) {
            ring.remove(i);
        } else {
            break;
        }
        ring = from_its_start(ring);
    }
    ring
}

/// A ring of more than three corners without the side from its first to its second, which turn by
/// these angles.
fn without_first_side(ring: &[DVec2], [first, second]: [f64; 2]) -> Vec<DVec2> {
    let n = ring.len();
    let (a, b) = (ring[0], ring[1]);
    let (before, after) = (a - ring[n - 1], ring[2] - b);
    let furthest = FURTHEST * a.distance(b);
    let near = |from: DVec2, to: DVec2| from.distance(to) <= furthest;

    if first > 0.0 && second > 0.0 {
        // The end of some body: the corner goes that takes less with it.
        let mut ring = ring.to_vec();
        let of_first = bend(ring[n - 1], a, b) < bend(a, b, ring[2]);
        ring.remove(usize::from(!of_first));
        return ring;
    }
    if first < 0.0 && second < 0.0 {
        // The end of an opening: the sides next to it go on until they meet.
        let meet = crossing(a, before, b, after)
            .filter(|&at| near(a, at) && (at - a).dot(before) >= 0.0)
            .filter(|&at| near(b, at) && (at - b).dot(after) <= 0.0);
        let mut ring = ring[1..].to_vec();
        ring[0] = meet.unwrap_or_else(|| a.midpoint(b));
        return ring;
    }
    // A step: the side that is nearer to the keys moves back in line with the other.
    if first > 0.0 {
        // The same from the other side.
        let mut mirrored: Vec<DVec2> = ring.iter().map(|at| DVec2::new(-at.x, at.y)).collect();
        mirrored.reverse();
        mirrored.rotate_right(2);
        let ring = without_first_side(&mirrored, [second, first]);
        return ring
            .iter()
            .rev()
            .map(|at| DVec2::new(-at.x, at.y))
            .collect();
    }
    let (end, next) = (ring[2], ring[3]);
    // It can take the whole side after it away, as with a wall between two steps alike.
    let moved = crossing(a, after, end, next - end)
        .filter(|&at| near(end, at) && (next - at).dot(next - end) > -1.0 / DECIMALS)
        .filter(|&at| (at - a).dot(after) > 0.0);
    let mut ring = ring.to_vec();
    ring[2] = moved.unwrap_or(end);
    ring.remove(1);
    ring
}

/// How far a corner is from the line between its neighbours.
fn bend(before: DVec2, corner: DVec2, after: DVec2) -> f64 {
    let line = (after - before).normalize_or_zero();
    line.perp_dot(corner - before).abs()
}

/// Where two lines cross, each by a place on it and a direction.
fn crossing(a: DVec2, along: DVec2, b: DVec2, other: DVec2) -> Option<DVec2> {
    let across = along.perp_dot(other);
    let at = a + along * ((b - a).perp_dot(other) / across);
    at.is_finite().then_some(at)
}

/// By how much a ring turns at each of its corners, in radians. To the left, round the body, is
/// positive.
fn turns(ring: &[DVec2]) -> Vec<f64> {
    let n = ring.len();
    let turn = |i: usize| {
        let (arriving, leaving) = (ring[i] - ring[(i + n - 1) % n], ring[(i + 1) % n] - ring[i]);
        arriving.angle_to(leaving)
    };
    (0..n).map(turn).collect()
}

/// A ring with tidy numbers and no corner twice, from a corner that depends on nothing but its
/// shape: the leftmost of those that it leaves to the right, and of several the one furthest back.
fn from_its_start(ring: impl IntoIterator<Item = DVec2>) -> Vec<DVec2> {
    // Without a negative zero.
    let tidy = |at: DVec2| (at * DECIMALS).round() / DECIMALS + 0.0;
    let mut ring: Vec<DVec2> = ring.into_iter().map(tidy).collect();
    ring.dedup();
    while ring.len() > 1 && ring.first() == ring.last() {
        ring.pop();
    }
    let n = ring.len();
    let start = (0..n)
        .filter(|&i| ring[(i + 1) % n].x > ring[i].x)
        .min_by(|&a, &b| order(ring[a], ring[b]));
    ring.rotate_left(start.unwrap_or_default());
    ring
}

/// The order of places: from the left, and then from the back.
pub(super) fn order(a: DVec2, b: DVec2) -> std::cmp::Ordering {
    a.x.total_cmp(&b.x).then(b.y.total_cmp(&a.y))
}

#[cfg(test)]
mod tests {
    use super::*;

    const ROUNDING: Rounding = Rounding {
        corner: 1.2,
        hollow: 1.2,
        depth: 0.6,
        spare: 0.0,
    };

    fn ring(corners: &[(f64, f64)]) -> Vec<DVec2> {
        corners.iter().copied().map(DVec2::from).collect()
    }

    /// The corners of a clean ring, which have to be the same wherever the given one starts.
    fn cleaned(corners: &[(f64, f64)]) -> Vec<(f64, f64)> {
        let mut corners = ring(corners);
        let first = rounded(&corners, &ROUNDING);
        for _ in 0..corners.len() {
            corners.rotate_left(1);
            assert_eq!(rounded(&corners, &ROUNDING), first);
        }
        first.iter().map(|corner| corner.at.into()).collect()
    }

    /// An opening of 40 by 20 whose back wall has a step of this height in the middle. It is walked
    /// clockwise, as the body is round it.
    fn with_step(height: f64) -> [(f64, f64); 6] {
        [
            (0.0, 0.0),
            (0.0, 20.0),
            (20.0, 20.0),
            (20.0, 20.0 + height),
            (40.0, 20.0 + height),
            (40.0, 0.0),
        ]
    }

    #[test]
    fn a_ring_starts_where_it_leaves_its_left_side() {
        let opening = [(0.0, 5.0), (30.0, 5.0), (30.0, -5.0), (0.0, -5.0)];
        assert_eq!(cleaned(&opening), opening);
        let mut island = opening;
        island.reverse();
        assert_eq!(cleaned(&island), island);
    }

    #[test]
    fn a_step_with_room_for_its_roundings_stays() {
        for height in [0.95, 1.9, 4.0] {
            let corners = with_step(height);
            let mut kept = cleaned(&corners);
            kept.sort_by(|a, b| a.partial_cmp(b).unwrap());
            let mut expected = corners;
            expected.sort_by(|a, b| a.partial_cmp(b).unwrap());
            assert_eq!(kept, expected, "{height}");
        }
    }

    #[test]
    fn a_shorter_step_goes_and_the_opening_gets_no_smaller() {
        for height in [0.001, 0.2, 0.7] {
            let back = 20.0 + height;
            let level = [(0.0, back), (40.0, back), (40.0, 0.0), (0.0, 0.0)];
            assert_eq!(cleaned(&with_step(height)), level);
            // The same step the other way round.
            let mut mirrored = with_step(height).map(|(x, y)| (40.0 - x, y));
            mirrored.reverse();
            assert_eq!(cleaned(&mirrored), level);
        }
    }

    #[test]
    fn a_wall_between_two_short_steps_moves_as_a_whole() {
        // Two steps up, and a step up and down again: for the opening, up is further.
        let stairs = [
            (0.0, 0.0),
            (0.0, 20.0),
            (10.0, 20.0),
            (10.0, 20.4),
            (30.0, 20.4),
            (30.0, 20.8),
            (40.0, 20.8),
            (40.0, 0.0),
        ];
        let level = |back: f64| [(0.0, back), (40.0, back), (40.0, 0.0), (0.0, 0.0)];
        assert_eq!(cleaned(&stairs), level(20.8));
        let mut hill = stairs;
        (hill[5].1, hill[6].1) = (20.0, 20.0);
        assert_eq!(cleaned(&hill), level(20.4));
        let mut dent = stairs;
        (dent[3].1, dent[4].1) = (19.6, 19.6);
        (dent[5].1, dent[6].1) = (20.0, 20.0);
        assert_eq!(cleaned(&dent), level(20.0));
    }

    #[test]
    fn a_short_side_goes_where_its_neighbours_meet() {
        // A corner of an opening that is cut off by next to nothing.
        let cut = [
            (0.0, 20.0),
            (39.9, 20.0),
            (40.0, 19.9),
            (40.0, 0.0),
            (0.0, 0.0),
        ];
        let whole = [(0.0, 20.0), (40.0, 20.0), (40.0, 0.0), (0.0, 0.0)];
        assert_eq!(cleaned(&cut), whole);
        // Of a body, the other way round, there is not more than before: one of the two corners is
        // left.
        let mut cut = cut.to_vec();
        cut.reverse();
        let left = cleaned(&cut);
        assert_eq!(left.len(), 4);
        assert!(left.iter().all(|corner| cut.contains(corner)));
    }

    #[test]
    fn a_corner_that_hardly_turns_goes() {
        let bent = |by: f64| {
            [
                (0.0, 20.0),
                (20.0, 20.0 + by),
                (40.0, 20.0),
                (40.0, 0.0),
                (0.0, 0.0),
            ]
        };
        assert_eq!(cleaned(&bent(0.01)).len(), 4);
        assert_eq!(cleaned(&bent(0.05)).len(), 5);
    }

    #[test]
    fn roundings_are_smaller_where_a_side_has_no_room_for_both() {
        let radii = |height: f64| {
            let ring = rounded(&ring(&with_step(height)), &ROUNDING);
            let at = |place: (f64, f64)| {
                let corner = ring.iter().find(|corner| corner.at == place.into());
                corner.unwrap().radius
            };
            // Far from the step they are as they are meant.
            assert_eq!(at((0.0, 0.0)), 1.2);
            assert_eq!(at((40.0, 0.0)), 1.2);
            [at((20.0, 20.0)), at((20.0, 20.0 + height))]
        };
        assert_eq!(radii(3.0), [1.2, 1.2]);
        let mut last = [1.2, 1.2];
        for height in [2.0, 1.5, 1.0] {
            let [body, hollow] = radii(height);
            assert!(body < last[0] && hollow < last[1], "{height}");
            assert!(body >= ROUNDING.depth + LEAST_RADIUS && hollow >= LEAST_HOLLOW);
            // The corners are right angles, so each takes its radius of the side.
            assert!(body + hollow < height);
            last = [body, hollow];
        }
    }

    #[test]
    fn a_sharp_corner_is_rounded_as_its_sides_and_the_caps_allow() {
        // A wedge whose point turns by 166 degrees, so its rounding takes 8 times its radius.
        let wedge = |length: f64| {
            let point = (length, length / 8.0);
            ring(&[(0.0, length / 4.0), (0.0, 0.0), point])
        };
        let radius = |corners: &[DVec2]| {
            let wedge = rounded(corners, &ROUNDING);
            let point = wedge.iter().find(|corner| corner.at.x > 0.0);
            point.unwrap().radius
        };
        assert_eq!(radius(&wedge(30.0)), 1.2);
        assert!(radius(&wedge(8.0)) < 1.0);
        // As the end of an opening, it is cut off by no more than a right angle is.
        let mut opening = wedge(30.0);
        opening.reverse();
        let half = (1.0_f64 / 8.0).atan();
        let cut_off = radius(&opening) * (1.0 / half.sin() - 1.0);
        assert!((cut_off - 1.2 * (2.0_f64.sqrt() - 1.0)).abs() < 1e-9);
    }

    #[test]
    fn the_outer_edge_is_a_box_round_all_openings() {
        let design = Design {
            front: 5.0,
            back: 6.0,
            side: 7.0,
            ..Design::default()
        };
        let opening = |corners: &[(f64, f64)]| Opening {
            edge: rounded(&ring(corners), &ROUNDING),
            islands: Vec::new(),
        };
        let openings = [
            opening(&[(0.0, 0.0), (20.0, 0.0), (20.0, -20.0), (0.0, -20.0)]),
            opening(&[(30.0, -5.0), (50.0, -5.0), (50.0, -30.0), (30.0, -30.0)]),
        ];
        let corners = [(-7.0, -35.0), (57.0, -35.0), (57.0, 6.0), (-7.0, 6.0)];
        let edge = corners.map(|at| Corner {
            at: at.into(),
            radius: design.corner_radius,
        });
        let corners = openings.iter().flat_map(|opening| &opening.edge);
        let corners: Vec<DVec2> = corners.map(|corner| corner.at).collect();
        assert_eq!(outer_edge(&corners, Shape::Box, &design), edge);
    }

    #[test]
    fn the_outer_edge_can_follow_the_openings_all_round() {
        let corners = ring(&[(0.0, 0.0), (100.0, -20.0), (110.0, -70.0), (0.0, -50.0)]);
        // Places within change nothing.
        let more = [corners.clone(), ring(&[(50.0, -30.0), (5.0, -20.0)])].concat();
        let design = Design::default();
        let edge = outer_edge(&more, Shape::Follows, &design);
        assert_eq!(edge.len(), 4);
        for [a, b] in [[0, 1], [1, 2], [2, 3], [3, 0]].map(|side| side.map(|i| edge[i].at)) {
            let out = -(b - a).normalize().perp();
            let beyond = corners.iter().map(|at| (*at - a).dot(out));
            let nearest = beyond.fold(f64::MIN, f64::max);
            // The design has the same on all sides.
            assert!((nearest + design.side).abs() < 1e-6, "{nearest}");
        }
    }
}
