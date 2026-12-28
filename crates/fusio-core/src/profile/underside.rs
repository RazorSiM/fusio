//! Undersides: what makes a cap hollow, and the stems and ribs in it.
//!
//! [`CapSpec::resolve`] has the outside of a cap, over a flat underside. [`CapSpec::hollow`] has what
//! a cap is like from below, for who turns it over. The two do not depend on each other: the outside
//! of a hollow cap is that of a solid one.
//!
//! An inside is a loft like the outside, thinner by the walls and lower by the roof. Stems and ribs
//! are not fused to it. They reach half way into the roof and the walls, which nobody can see.

use glam::DVec2;

use super::CapShape;
use super::design::{Profile, Ribs, Stabilisers, Stem, UndersideRule};
use super::params::{
    AnyLoft, CapParams, Dish, Hollow, Inside, Loft, Op, PolyParams, PolyVertex, Post, ResolvedCap,
    Rib, Sides, bulged,
};
use super::spec::CapSpec;

/// How much further in the front and back walls of a stepped cap's ledge are than those of its raised
/// part, on the inside. Two walls in one plane would leave slivers where the two are joined.
const TUCK: f64 = 0.01;

/// Stems for MX-style switches and the stabilisers that go with them, and walls to match.
pub(super) const MX: UndersideRule = UndersideRule {
    wall: 1.5,
    roof: 1.5,
    lining: 0.9,
    stem: Stem {
        foot: 0.4,
        radius: 2.75,
        cross: DVec2::new(2.05, 0.585),
    },
    rib: Ribs {
        foot: 2.3,
        half: 0.4,
    },
    stabilisers: Stabilisers {
        from: 2.0,
        short_reach: 11.938,
        long: 3.0,
        longest: 8.0,
    },
};

impl CapSpec {
    /// What makes it hollow, for [`mesh::build_hollow`](crate::mesh::build_hollow).
    #[must_use]
    pub fn hollow(&self) -> Hollow {
        let profile = self.profile().profile();
        let rule = &profile.underside;
        let lofts = lofts(&self.resolve());
        let insides: Vec<Inside> = lofts
            .into_iter()
            .enumerate()
            .map(|(i, loft)| Inside {
                loft: loft.within(rule, if i == 0 { 0.0 } else { TUCK }),
                lining: rule.lining,
                is_under_legend: i == 0,
            })
            .collect();
        let walls = Walls::of(&insides[0].loft);
        let (size, long_way) = if self.is_wide() {
            (self.raised_width(profile), DVec2::X)
        } else {
            (self.height(), DVec2::Y)
        };
        let middle = DVec2::new(self.stem_x(profile, &walls), 0.0);
        let mut stems = vec![middle];
        if let Some(reach) = rule.stabilisers.reach(size, profile.unit) {
            stems.extend([-reach, reach].map(|along| middle + long_way * along));
        }

        // A lone stem has a rib on each side. More of them stand in a row, with ribs across it.
        let alone = stems.len() == 1;
        let ways = [DVec2::X, DVec2::NEG_X, DVec2::Y, DVec2::NEG_Y];
        let has_rib = |way: &DVec2| {
            let into_window = self.window() && *way == DVec2::NEG_Y;
            (alone || way.dot(long_way) == 0.0) && !into_window
        };
        let ways = ways.into_iter().filter(has_rib);
        let ribs = stems
            .iter()
            .flat_map(|stem| ways.clone().map(|way| walls.rib(rule, *stem, way)));
        Hollow {
            ribs: ribs.collect(),
            posts: stems.iter().map(|stem| walls.post(rule, *stem)).collect(),
            insides,
        }
    }

    /// Whether it is longer from side to side than from front to back, and so are the row of its stems
    /// and the stripes inside. The two rows of an L make it long the other way, also where one of them
    /// is wider.
    #[must_use]
    pub fn is_wide(&self) -> bool {
        let is_l = self.profile().profile().l_shape(self.shape()).is_some();
        !is_l && self.width() > self.height()
    }

    /// The width of the part that its stems are under, in units: a stepped cap's raised part is a cap
    /// of its own, and all of any other.
    fn raised_width(&self, profile: &Profile) -> f64 {
        match self.shape() {
            CapShape::Stepped => self.width() - profile.stepped.step,
            _ => self.width(),
        }
    }

    /// Where its stem is, left or right of the middle: under the raised part of a stepped cap, and
    /// under what the two rows of an L have in common.
    fn stem_x(&self, profile: &Profile, walls: &Walls) -> f64 {
        match profile.l_shape(self.shape()) {
            Some(l) => (self.width() - l.upper.min(l.lower)) / 2.0 * profile.unit,
            None => walls.dish.frame.centre.x,
        }
    }
}

impl Stabilisers {
    /// How far their stems are from the middle one, for a cap of this size in units. `None` if it
    /// is too short for any.
    fn reach(&self, size: f64, unit: f64) -> Option<f64> {
        if size < self.from {
            None
        } else if size < self.long {
            Some(self.short_reach)
        } else {
            Some((size.min(self.longest) - 1.0) / 2.0 * unit)
        }
    }
}

/// The lofts of a cap that stand on its foot. Its other parts are on them or are cut out of them.
fn lofts(cap: &ResolvedCap) -> Vec<AnyLoft> {
    let parts = cap.body.iter().filter(|part| part.op == Op::Union);
    parts.filter_map(|part| AnyLoft::of(&part.solid)).collect()
}

impl AnyLoft {
    /// What is inside a loft whose walls and roof are as thick as this, and the walls of a rectangular
    /// one thicker by `tuck` at the front and the back.
    fn within(self, rule: &UndersideRule, tuck: f64) -> Self {
        fn lower<Outline>(loft: &mut Loft<Outline>, by: f64) {
            loft.dish.along[0] -= by;
        }
        match self {
            Self::Cap(mut cap) => {
                let CapParams { foot, top, .. } = &mut *cap;
                let walls = Sides {
                    front: rule.wall + tuck,
                    back: rule.wall + tuck,
                    ..Sides::all(rule.wall)
                };
                for outline in [foot, top] {
                    outline.sides = outline.sides.inset(walls);
                }
                lower(&mut cap, rule.roof);
                Self::Cap(cap)
            }
            Self::Poly(mut cap) => {
                let PolyParams { foot, top, .. } = &mut *cap;
                for outline in [foot, top] {
                    let corners = outline.map(|corner| corner.at);
                    let along = |i: usize| (corners[(i + 1) % 6] - corners[i % 6]).normalize();
                    for (i, PolyVertex { at, .. }) in outline.iter_mut().enumerate() {
                        *at += (along(i).perp() + along(i + 5).perp()) * rule.wall;
                    }
                }
                lower(&mut cap, rule.roof);
                Self::Poly(cap)
            }
        }
    }
}

/// The walls and the roof round a hollow, to put stems and ribs in.
struct Walls {
    /// The sharp corners of the inside's foot and of its top edge, counter-clockwise.
    corners: [Vec<DVec2>; 2],
    /// How far its walls bulge.
    bulge: Sides,
    dish: Dish,
}

impl Walls {
    fn of(inside: &AnyLoft) -> Self {
        match inside {
            AnyLoft::Cap(cap) => Self {
                corners: [&cap.foot, &cap.top].map(|outline| {
                    let Sides {
                        left,
                        right,
                        front,
                        back,
                    } = outline.sides;
                    [(left, front), (right, front), (right, back), (left, back)]
                        .map(DVec2::from)
                        .to_vec()
                }),
                bulge: cap.bulge,
                dish: cap.dish,
            },
            AnyLoft::Poly(cap) => Self {
                corners: [&cap.foot, &cap.top]
                    .map(|outline| outline.iter().map(|corner| corner.at).collect()),
                bulge: cap.bulge,
                dish: cap.dish,
            },
        }
    }

    /// How far the wall is from a place, along x or along y: at the foot and at the top edge.
    fn ahead(&self, at: DVec2, way: DVec2) -> [f64; 2] {
        let [foot, top] = &self.corners;
        let aside = way.perp();
        let side = |i: usize| [foot[i], foot[(i + 1) % foot.len()]];
        let faces = (0..foot.len()).filter(|&i| {
            let [from, to] = side(i).map(|corner| (corner - at).dot(aside));
            from.min(to) < 0.0 && from.max(to) > 0.0 && (side(i)[0] - at).dot(way) > 0.0
        });
        let ahead = |outline: &[DVec2], i: usize| (outline[i] - at).dot(way);
        let nearest = faces.min_by(|&a, &b| ahead(foot, a).total_cmp(&ahead(foot, b)));
        let wall = nearest.expect("stems are inside the walls");
        [ahead(foot, wall), ahead(top, wall)]
    }

    /// How far the wall that is this way bulges at a share of its height.
    fn bulge(&self, way: DVec2, share: f64) -> f64 {
        let Sides {
            left,
            right,
            front,
            back,
        } = self.bulge;
        let half_way = match (way.x > 0.5, way.x < -0.5, way.y > 0.5) {
            (true, ..) => right,
            (_, true, _) => left,
            (_, _, true) => back,
            _ => front,
        };
        half_way * bulged(share)
    }

    /// The dish that is this far up in the roof.
    fn in_roof(&self, by: f64) -> Dish {
        let mut dish = self.dish;
        dish.along[0] += by;
        dish
    }

    fn post(&self, rule: &UndersideRule, at: DVec2) -> Post {
        Post {
            at,
            foot: rule.stem.foot,
            radius: rule.stem.radius,
            cross: rule.stem.cross,
            top: self.in_roof(rule.roof / 2.0),
        }
    }

    /// The rib from a stem to the wall that is this way.
    fn rib(&self, rule: &UndersideRule, stem: DVec2, way: DVec2) -> Rib {
        let top = self.in_roof(rule.roof / 2.0);
        let [foot, edge] = self.ahead(stem, way);
        // The wall leans inwards on its way up.
        let share = rule.rib.foot / self.dish.z(stem + way * edge);
        let low = foot + (edge - foot) * share + self.bulge(way, share);
        let [low, high] = [low, edge].map(|wall| wall + rule.wall / 2.0);
        // From between the arms of the cross and the stem's outside.
        let start = f64::midpoint(rule.stem.cross.x, rule.stem.radius);
        let corner = |along: f64, aside: f64| stem + way * along + way.perp() * aside;
        let half = rule.rib.half;
        let ring = |far: f64| {
            [
                corner(start, half),
                corner(start, -half),
                corner(far, -half),
                corner(far, half),
            ]
        };
        Rib {
            foot: ring(low).map(|at| at.extend(rule.rib.foot)),
            top: ring(high).map(|at| at.extend(top.z(at))),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::profile::ProfileId;
    use crate::profile::spec::catalogue;

    fn stems(cap: &str) -> Vec<[f64; 2]> {
        let hollow = cap.parse::<CapSpec>().unwrap().hollow();
        let places = hollow.posts.iter().map(|post| post.at.to_array());
        places
            .map(|at| at.map(|mm| (mm * 1e3).round() / 1e3 + 0.0))
            .collect()
    }

    #[test]
    fn stems_are_where_switches_and_stabilisers_are() {
        assert_eq!(stems("cherry R3 1u"), [[0.0, 0.0]]);
        assert_eq!(stems("cherry R3 1.75u"), [[0.0, 0.0]]);
        for width in ["2", "2.25", "2.5", "2.75"] {
            let row = [[0.0, 0.0], [-11.938, 0.0], [11.938, 0.0]];
            assert_eq!(stems(&format!("cherry R4 {width}u")), row, "{width}u");
        }
        for (width, reach) in [
            ("3", 19.05),
            ("6", 47.625),
            ("6.25", 50.006),
            ("7", 57.15),
            ("8", 66.675),
            ("10", 66.675),
        ] {
            let row = [[0.0, 0.0], [-reach, 0.0], [reach, 0.0]];
            assert_eq!(
                stems(&format!("cherry R4 {width}u convex")),
                row,
                "{width}u"
            );
        }
        let column = |x: f64| vec![[x, 0.0], [x, -11.938], [x, 11.938]];
        assert_eq!(stems("cherry R3 1x2u"), column(0.0));
        assert_eq!(stems("cherry R3 1.5x2u iso"), column(2.381));
        assert_eq!(stems("cherry R2 2.25x2u big-enter"), column(7.144));
        assert_eq!(stems("cherry R3 1.75u stepped"), [[-4.763, 0.0]]);
    }

    /// Every size of a stepped cap in steps of a quarter unit, with the size of its raised part.
    fn stepped() -> impl Iterator<Item = (CapSpec, CapSpec)> {
        let cap = |size: f64, shape| format!("cherry R3 {size}u {shape}").parse().unwrap();
        let sizes = (5..=40).map(|quarters| f64::from(quarters) / 4.0);
        sizes.map(move |size| (cap(size, "stepped"), cap(size - 0.5, "plain")))
    }

    #[test]
    fn a_stepped_cap_has_the_stems_of_its_raised_part() {
        let row = |cap: &CapSpec| -> Vec<DVec2> {
            let posts = cap.hollow().posts;
            posts.iter().map(|post| post.at - posts[0].at).collect()
        };
        for (cap, raised) in stepped() {
            let (stems, expected) = (row(&cap), row(&raised));
            assert_eq!(stems.len(), expected.len(), "{cap}");
            let same = |(a, b): (&DVec2, &DVec2)| a.abs_diff_eq(*b, 1e-9);
            assert!(stems.iter().zip(&expected).all(same), "{cap}: {stems:?}");
        }
    }

    #[test]
    fn stems_and_ribs_end_inside_the_plastic() {
        let stepped = stepped().map(|(cap, _)| cap);
        for spec in catalogue(ProfileId::Cherry).into_iter().chain(stepped) {
            let hollow = spec.hollow();
            let walls = Walls::of(&hollow.insides[0].loft);
            let rule = spec.profile().profile().underside;
            let roof = rule.roof;
            for rib in &hollow.ribs {
                for (low, high) in rib.foot.iter().zip(&rib.top) {
                    assert!(low.z < high.z, "{spec}");
                    let over = high.z - walls.dish.z(high.truncate());
                    assert!(over > 0.0 && over < roof, "{spec}");
                }
            }
            for post in &hollow.posts {
                assert!(post.foot < post.top.z(post.at), "{spec}");
                // The walls lean inwards, so their outside is nearest at its upper end.
                for way in [DVec2::X, DVec2::NEG_X, DVec2::Y, DVec2::NEG_Y] {
                    let [foot, edge] = walls.ahead(post.at, way).map(|wall| wall + rule.wall);
                    let high = post.top.z(post.at + way * post.radius);
                    let share = high / walls.in_roof(roof).z(post.at + way * edge);
                    let outside = foot + (edge - foot) * share;
                    assert!(post.radius < outside, "{spec}: {} to {way}", post.at);
                }
            }
        }
    }

    #[test]
    fn no_rib_crosses_a_window() {
        let ribs = |cap: &str| cap.parse::<CapSpec>().unwrap().hollow().ribs.len();
        assert_eq!(ribs("cherry R1 1.75u"), 4);
        assert_eq!(ribs("cherry R1 1.75u window"), 3);
        assert_eq!(ribs("cherry R4 6.25u convex"), 6);
    }
}
