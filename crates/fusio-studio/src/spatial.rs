//! Which cap is where, in units: x to the right and y down, as kits and layouts count.

use fusio_core::kit::keyset::Keyset;
use fusio_core::kit::kit::{Key, Kit};
use fusio_core::profile::spec::CapSpec;
use kurbo::{Affine, Point, Rect, Vec2};

use crate::edit::KeyRef;

/// A key by the places of its kit and of itself in a loaded keyset.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct KeyAt {
    pub kit: usize,
    pub key: usize,
}

impl KeyAt {
    /// What edits call it.
    #[must_use]
    pub fn in_file(self, keyset: &Keyset) -> KeyRef {
        let kit = &keyset.kits[self.kit];
        KeyRef {
            kit: kit.id.clone(),
            key: kit.keys[self.key].index,
        }
    }
}

/// Every key of a keyset, in the order that they are painted in.
pub fn keys(keyset: &Keyset) -> impl DoubleEndedIterator<Item = (KeyAt, &Kit, &Key)> {
    let kits = keyset.kits.iter().enumerate();
    kits.flat_map(|(n, kit)| {
        let keys = kit.keys.iter().enumerate();
        keys.map(move |(key, found)| (KeyAt { kit: n, key }, kit, found))
    })
}

/// The box round a key before it is turned, on the kit sheet.
#[must_use]
pub fn rect(kit: &Kit, key: &Key) -> Rect {
    key.rect + kit.at.to_vec2()
}

/// How a key is turned on the kit sheet.
fn turn(kit: &Kit, key: &Key) -> Affine {
    Affine::rotate_about(key.rotation_deg.to_radians(), rect(kit, key).center())
}

/// Which of these [`keys`] is at a place on the kit sheet, the uppermost if there are several: one of
/// the `selected` ones, which lie on the others.
#[must_use]
pub fn key_at<'a>(
    keys: impl DoubleEndedIterator<Item = (KeyAt, &'a Kit, &'a Key)>,
    selected: &[KeyAt],
    place: Point,
) -> Option<KeyAt> {
    let there = keys.rev().filter(|(_, kit, key)| {
        let place = turn(kit, key).inverse() * place;
        let place = place - rect(kit, key).origin().to_vec2();
        let mut cells = key.cap.cells().into_iter();
        cells.any(|cell| cell.contains(place))
    });
    let mut there = there.map(|(at, _, _)| at).peekable();
    let uppermost = there.peek().copied();
    there.find(|at| selected.contains(at)).or(uppermost)
}

/// Which of these [`keys`] an upright box on the kit sheet touches.
#[must_use]
pub fn keys_in<'a>(
    keys: impl Iterator<Item = (KeyAt, &'a Kit, &'a Key)>,
    area: Rect,
) -> Vec<KeyAt> {
    let area = [
        Point::new(area.x0, area.y0),
        Point::new(area.x1, area.y0),
        Point::new(area.x1, area.y1),
        Point::new(area.x0, area.y1),
    ];
    let touched = keys.filter(|(_, kit, key)| {
        let footprint = key.footprint().moved(kit.at.to_vec2());
        footprint.cells().any(|cell| touch(&cell, &area))
    });
    touched.map(|(at, _, _)| at).collect()
}

/// Which of these [`keys`] have their centre inside an upright selection box on the kit sheet.
#[must_use]
pub fn keys_centered_in<'a>(
    keys: impl Iterator<Item = (KeyAt, &'a Kit, &'a Key)>,
    area: Rect,
) -> Vec<KeyAt> {
    let area = area.abs();
    keys.filter(|(_, kit, key)| {
        let c = rect(kit, key).center();
        c.x >= area.x0 && c.x <= area.x1 && c.y >= area.y0 && c.y <= area.y1
    })
    .map(|(at, _, _)| at)
    .collect()
}

/// Whether two rectangles have some area in common. If not, one of their sides has all of the
/// other beyond it.
fn touch(a: &[Point; 4], b: &[Point; 4]) -> bool {
    let sides = [a[1] - a[0], a[3] - a[0], b[1] - b[0], b[3] - b[0]];
    sides.into_iter().all(|side| {
        let reach = |corners: &[Point; 4]| {
            let along = corners.map(|corner| corner.to_vec2().dot(side));
            let start = along.into_iter().fold(f64::INFINITY, f64::min);
            (start, along.into_iter().fold(f64::NEG_INFINITY, f64::max))
        };
        let (own, other) = (reach(a), reach(b));
        own.0 < other.1 && other.0 < own.1
    })
}

/// The corners of what a key covers, going round it: four, or an L's six.
#[must_use]
pub fn outline(kit: &Kit, key: &Key) -> Vec<Point> {
    outline_of(&key.cap, rect(kit, key), key.rotation_deg)
}

/// The same of any cap, in this box and turned about its middle.
#[must_use]
pub fn outline_of(cap: &CapSpec, area: Rect, rotation_deg: f64) -> Vec<Point> {
    let cells = cap.cells();
    let mut levels: Vec<f64> = cells.iter().flat_map(|cell| [cell.y0, cell.y1]).collect();
    levels.sort_by(f64::total_cmp);
    levels.dedup();
    let (mut left, mut right) = (Vec::new(), Vec::new());
    for band in levels.windows(2) {
        let middle = f64::midpoint(band[0], band[1]);
        let across = cells
            .iter()
            .filter(|cell| cell.y0 < middle && middle < cell.y1);
        let across = across
            .copied()
            .reduce(|a, b| a.union(b))
            .unwrap_or_default();
        left.extend([
            Point::new(across.x0, band[0]),
            Point::new(across.x0, band[1]),
        ]);
        right.extend([
            Point::new(across.x1, band[0]),
            Point::new(across.x1, band[1]),
        ]);
    }
    left.reverse();
    let corners = right.into_iter().chain(left);
    let mut corners: Vec<Point> = corners.collect();
    corners.dedup();
    let straight = |n: usize| {
        let of = |n: usize| corners[n % corners.len()];
        let (before, after) = (of(n + corners.len() - 1), of(n + 1));
        (of(n) - before).cross(after - of(n)).abs() < 1e-9
    };
    let kept = (0..corners.len()).filter(|&n| !straight(n));
    let turn = Affine::rotate_about(rotation_deg.to_radians(), area.center());
    let place = turn * Affine::translate(area.origin().to_vec2());
    kept.map(|n| place * corners[n]).collect()
}

/// A place on the sheet for a new key of a kit, on the grid and beside or below its others, where no
/// key of any kit lies.
#[must_use]
pub fn free_place(keyset: &Keyset, kit: &str, size: [f64; 2]) -> Point {
    /// How far below a kit to look, in units. Below all kits there is always room.
    const FAR: f64 = 200.0;
    let Some(kit) = keyset.kit(kit) else {
        return Point::ZERO;
    };
    let taken: Vec<Rect> = keys(keyset)
        .map(|(_, kit, key)| key.footprint().bounds() + kit.at.to_vec2())
        .collect();
    free_place_against(kit, &taken, size, FAR)
}

/// A place inside `kit` (in kit-local coordinates) avoiding only `kit`'s own keys — used when
/// lower kits on the sheet will be shifted down to make room for `kit`'s growth.
#[must_use]
pub fn free_place_in_kit(kit: &Kit, size: [f64; 2]) -> Point {
    let taken: Vec<Rect> = kit
        .keys
        .iter()
        .map(|key| key.footprint().bounds() + kit.at.to_vec2())
        .collect();
    free_place_against(kit, &taken, size, 200.0)
}

fn free_place_against(kit: &Kit, taken: &[Rect], size: [f64; 2], far: f64) -> Point {
    if kit.keys.is_empty() {
        return Point::ZERO;
    }
    let own = kit.bounds();
    let steps = |from: f64, to: f64| {
        (0..=((to - from) / 0.25).round() as i32).map(move |n| from + f64::from(n) * 0.25)
    };
    // Its last row first, and then further down.
    let lowest = kit
        .keys
        .iter()
        .map(|key| key.rect.y0)
        .fold(own.y0, f64::max);
    let right = (own.x1 - size[0]).max(own.x0);
    let places = steps(lowest, own.y1 + far)
        .flat_map(|y| steps(own.x0, right).map(move |x| Point::new(x, y)));
    let is_free = |at: &Point| {
        let place = Rect::from_origin_size(*at + kit.at.to_vec2(), (size[0], size[1]));
        // What adding up decimals leaves is no overlap.
        let place = place.inflate(-1e-6, -1e-6);
        !taken.iter().any(|other| place.overlaps(*other))
    };
    places.into_iter().find(is_free).unwrap_or_default()
}

/// Whether a keyset has such a key. It may have gone since somebody knew of it.
#[must_use]
pub fn has(keyset: &Keyset, at: KeyAt) -> bool {
    let kit = keyset.kits.get(at.kit);
    kit.is_some_and(|kit| at.key < kit.keys.len())
}

/// How far to move something at `from`, dragged by `by`, so that it stops on a grid. `None`: it
/// stops anywhere.
#[must_use]
pub fn snapped(from: Point, by: Vec2, step: Option<f64>) -> Vec2 {
    let Some(step) = step.filter(|step| *step > 0.0) else {
        return by;
    };
    let on_grid = |at: f64| (at / step).round() * step;
    let to = from + by;
    Point::new(on_grid(to.x), on_grid(to.y)) - from
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    fn demo() -> Keyset {
        let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/demo");
        Keyset::load(&folder).unwrap()
    }

    /// The demo with its first kit's first key turned into another one, at the origin.
    fn with(shape: &str, w: f64, h: f64, rotation_deg: f64) -> Keyset {
        let mut keyset = demo();
        let cap = format!("cherry R3 {w}x{h}u {shape}").parse();
        let kit = &mut keyset.kits[0];
        kit.keys.truncate(1);
        let key = &mut kit.keys[0];
        key.cap = cap.unwrap();
        key.rect = Rect::new(0.0, 0.0, w, h);
        key.rotation_deg = rotation_deg;
        keyset.kits.truncate(1);
        keyset
    }

    const FIRST: Option<KeyAt> = Some(KeyAt { kit: 0, key: 0 });

    #[test]
    fn an_iso_enter_lacks_its_front_left_corner() {
        let keyset = with("iso", 1.5, 2.0, 0.0);
        assert_eq!(key_at(keys(&keyset), &[], Point::new(0.1, 0.5)), FIRST);
        assert_eq!(key_at(keys(&keyset), &[], Point::new(0.1, 1.5)), None);
        assert_eq!(key_at(keys(&keyset), &[], Point::new(0.4, 1.5)), FIRST);
        let corners = outline(&keyset.kits[0], &keyset.kits[0].keys[0]);
        assert_eq!(corners.len(), 6, "{corners:?}");
    }

    #[test]
    fn a_turned_key_is_where_it_shows() {
        let keyset = with("plain", 2.0, 1.0, 90.0);
        // Its middle is at (1, 0.5), so it now reaches from -0.5 to 1.5 downwards.
        assert_eq!(key_at(keys(&keyset), &[], Point::new(1.0, 1.4)), FIRST);
        assert_eq!(key_at(keys(&keyset), &[], Point::new(0.1, 0.5)), None);
        assert_eq!(
            keys_in(keys(&keyset), Rect::new(0.9, 1.3, 3.0, 3.0)).len(),
            1
        );
        assert_eq!(
            keys_in(keys(&keyset), Rect::new(-1.0, 0.0, 0.4, 1.0)).len(),
            0
        );
    }

    #[test]
    fn keys_centered_in_normalizes_inverted_rect() {
        let keyset = with("plain", 1.0, 1.0, 0.0);
        // Key centre is (0.5, 0.5); inverted rect from (1, 1) to (0, 0) must still include it.
        assert_eq!(
            keys_centered_in(keys(&keyset), Rect::new(1.0, 1.0, 0.0, 0.0)),
            vec![FIRST.unwrap()]
        );
        assert_eq!(
            keys_centered_in(keys(&keyset), Rect::new(2.0, 2.0, 1.0, 1.0)),
            vec![]
        );
    }

    #[test]
    fn keys_stop_on_the_grid_and_not_the_way_they_went() {
        let from = Point::new(0.1, 1.0);
        let by = Vec2::new(0.55, -0.1);
        let to = from + snapped(from, by, Some(0.25));
        assert!((to - Point::new(0.75, 1.0)).hypot() < 1e-9, "{to:?}");
        for no_grid in [None, Some(0.0)] {
            assert_eq!(snapped(from, by, no_grid), by);
        }
    }

    #[test]
    fn a_new_key_goes_where_no_other_is() {
        let mut keyset = demo();
        for kit in ["base", "numpad", "extras", "forty"] {
            for size in [[1.0, 1.0], [2.25, 1.0], [1.5, 2.0], [30.0, 1.0]] {
                let at = free_place(&keyset, kit, size);
                let place = keyset.kits.iter().position(|own| own.id == kit).unwrap();
                let own = &keyset.kits[place];
                assert!(at.x >= own.bounds().x0 && at.y >= own.bounds().y0);
                // Put a key there, and nothing may lie on another.
                let mut key = own.keys[0].clone();
                let [w, h] = size;
                key.rect = Rect::from_origin_size(at, (w, h));
                let placed = key.rect.inflate(-1e-6, -1e-6) + own.at.to_vec2();
                assert_eq!(keys_in(keys(&keyset), placed), [], "{kit} {size:?} {at:?}");
                if w <= 3.0 {
                    key.cap = format!("cherry R3 {w}x{h}u {}", if h > 1.0 { "iso" } else { "" })
                        .parse()
                        .unwrap();
                    keyset.kits[place].keys.push(key);
                }
            }
        }
    }
}
