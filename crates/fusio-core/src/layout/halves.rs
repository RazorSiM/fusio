//! The two halves of a split keyboard: which keys are on which side, and how far the two are apart.
//!
//! Keys are their corners from above, in any unit. Whether y goes up or down does not matter.

use glam::DVec2;
use manifold3d::CrossSection;

/// Gaps that differ by less are equally wide.
const NOISE: f64 = 1e-6;

/// The keys of a split keyboard by the side that they are on.
#[derive(Debug, Clone, PartialEq)]
pub struct Halves {
    /// The left keys and the right ones, by their places in the list that they come from.
    pub sides: [Vec<usize>; 2],
    /// How far the two are apart, from left to right. It is negative if they reach into each other.
    pub gap: f64,
}

impl Halves {
    /// The halves of a keyboard: the cut between two keys in its middle third that leaves the two
    /// parts furthest apart, and of several alike the one nearest to the middle.
    ///
    /// There are none if no two keys have a cut between them there.
    #[must_use]
    pub fn find(keys: &[Vec<DVec2>]) -> Option<Self> {
        let all = || keys.iter().flatten().map(|at| at.x);
        let (left, right) = (
            all().fold(f64::MAX, f64::min),
            all().fold(f64::MIN, f64::max),
        );
        let third = (right - left) / 3.0;
        let mut middles: Vec<(f64, usize)> = keys.iter().map(|key| middle(key)).zip(0..).collect();
        middles.sort_by(|a, b| a.0.total_cmp(&b.0));
        let mut best: Option<(f64, Self)> = None;
        for n in 1..middles.len() {
            let ((before, _), (after, _)) = (middles[n - 1], middles[n]);
            let cut = f64::midpoint(before, after);
            if after - before < NOISE || !(left + third..=right - third).contains(&cut) {
                continue;
            }
            let from_middle = (cut - f64::midpoint(left, right)).abs();
            let side = |part: &[(f64, usize)]| part.iter().map(|(_, key)| *key).collect();
            let found = Self::of(keys, [side(&middles[..n]), side(&middles[n..])]);
            let is_better = best.as_ref().is_none_or(|(distance, best)| {
                let wider = found.gap - best.gap;
                wider > NOISE || (wider > -NOISE && from_middle < distance - NOISE)
            });
            if is_better {
                best = Some((from_middle, found));
            }
        }
        best.map(|(_, halves)| halves)
    }

    /// The halves with these keys on the left and on the right.
    #[must_use]
    pub fn of(keys: &[Vec<DVec2>], sides: [Vec<usize>; 2]) -> Self {
        let corners = |side: &Vec<usize>| -> Vec<DVec2> {
            side.iter().flat_map(|key| keys[*key].clone()).collect()
        };
        let [left, right] = sides.each_ref().map(corners);
        let gap = gap(&hull(&left), &hull(&right)).unwrap_or_else(|| {
            // One is behind the other.
            let most = left.iter().map(|at| at.x).fold(f64::MIN, f64::max);
            right.iter().map(|at| at.x).fold(f64::MAX, f64::min) - most
        });
        Self { sides, gap }
    }
}

/// The middle of a key, from left to right.
fn middle(key: &[DVec2]) -> f64 {
    key.iter().map(|at| at.x).sum::<f64>() / key.len() as f64
}

/// The corners of the smallest outline round these places that has no hollow.
#[must_use]
pub fn hull(places: &[DVec2]) -> Vec<DVec2> {
    let places: Vec<[f64; 2]> = places.iter().map(DVec2::to_array).collect();
    let hull = CrossSection::hull_simple_polygon(&places).to_polygons();
    hull.concat().into_iter().map(DVec2::from).collect()
}

/// How far an outline can go to the right until it touches another one, both without hollows. `None`
/// if it never does, because it is all before or behind that.
#[must_use]
pub fn gap(left: &[DVec2], right: &[DVec2]) -> Option<f64> {
    // Between two corners' heights, the distance changes evenly.
    let heights = left.iter().chain(right).map(|at| at.y);
    let gaps = heights.filter_map(|y| {
        let ([_, from], [to, _]) = (across(left, y)?, across(right, y)?);
        Some(to - from)
    });
    gaps.reduce(f64::min)
}

/// Where a line from left to right goes into an outline and out of it.
fn across(outline: &[DVec2], y: f64) -> Option<[f64; 2]> {
    let next = outline.iter().cycle().skip(1);
    let sides = outline.iter().zip(next);
    let ends = sides.flat_map(|(a, b)| {
        let (low, high) = (a.y.min(b.y), a.y.max(b.y));
        let on = |x: f64| (low..=high).contains(&y).then_some(x);
        if high - low < NOISE {
            [on(a.x), on(b.x)]
        } else {
            let at = a.x + (b.x - a.x) * (y - a.y) / (b.y - a.y);
            [on(at), None]
        }
    });
    ends.flatten().fold(None, |found, x| {
        let [least, most] = found.unwrap_or([x, x]);
        Some([least.min(x), most.max(x)])
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(x: f64, y: f64, w: f64) -> Vec<DVec2> {
        let corners = [(x, y), (x + w, y), (x + w, y + 1.0), (x, y + 1.0)];
        corners.map(DVec2::from).into()
    }

    fn block(x: f64, y: f64, across: u32, down: u32) -> Vec<Vec<DVec2>> {
        let places = (0..down).flat_map(|n| (0..across).map(move |i| (i, n)));
        places
            .map(|(i, n)| key(x + f64::from(i), y + f64::from(n), 1.0))
            .collect()
    }

    /// How many keys each half has, and the gap.
    fn found(keys: &[Vec<DVec2>]) -> ([usize; 2], f64) {
        let halves = Halves::find(keys).unwrap();
        (halves.sides.each_ref().map(Vec::len), halves.gap)
    }

    #[test]
    fn the_widest_gap_near_the_middle_parts_the_halves() {
        // A numpad at the right is further away.
        let keys = [
            block(0.0, 0.0, 6, 4),
            block(7.0, 0.0, 6, 4),
            block(15.0, 0.0, 3, 4),
        ];
        let (count, gap) = found(&keys.concat());
        assert_eq!(count, [24, 36]);
        assert!((gap - 1.0).abs() < 1e-9);
    }

    #[test]
    fn a_grid_without_a_gap_is_cut_in_its_middle() {
        let (count, gap) = found(&block(0.0, 0.0, 12, 4));
        assert_eq!(count, [24, 24]);
        assert!(gap.abs() < 1e-9);
    }

    #[test]
    fn halves_are_apart_where_they_are_nearest() {
        // Rows that start further right one after the other, on both sides.
        let rows = (0..4).flat_map(|n| {
            let (y, from) = (f64::from(n), f64::from(n) * 0.25);
            let row = |x: f64| block(x + from, y, 5, 1);
            [row(0.0), row(6.5)]
        });
        let (count, gap) = found(&rows.flatten().collect::<Vec<_>>());
        assert_eq!(count, [20, 20]);
        // As boxes they are only 0.75 apart. The outline of each half goes straight from the end of
        // its first row to that of its last, so it comes a quarter nearer to the other.
        assert!((gap - 1.25).abs() < 1e-9, "{gap}");
    }

    #[test]
    fn a_key_or_a_column_has_no_halves() {
        assert_eq!(Halves::find(&block(0.0, 0.0, 1, 3)), None);
        assert_eq!(Halves::find(&[]), None);
        assert_eq!(found(&block(0.0, 0.0, 2, 1)).0, [1, 1]);
    }

    #[test]
    fn one_behind_the_other_never_touch() {
        let [front, back] = [key(0.0, 0.0, 1.0), key(5.0, 3.0, 1.0)];
        assert_eq!(gap(&front, &back), None);
        assert!((gap(&front, &key(1.5, 0.5, 1.0)).unwrap() - 0.5).abs() < 1e-9);
        assert!((gap(&key(1.5, 0.5, 1.0), &front).unwrap() + 2.5).abs() < 1e-9);
    }
}
