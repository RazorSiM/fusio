//! The profile rules: design numbers in, resolved cap parameters out.
//!
//! A [`Profile`] is a set of design numbers, not a table of caps. The rules turn it into the exact
//! parameters of a cap of any width and height: which outline the foot has, which outline the top
//! has, the polynomial of its dish, and how far its edges are rounded. All lengths are millimetres
//! and all slopes are millimetres per millimetre; x runs right, y to the back and z up, from the
//! middle of the cap's foot.
//!
//! How a cap of width `w` (in units) follows from its row's numbers, which are those of a 1u cap:
//!
//! - The foot is the key pitch less the gap, with small round corners.
//! - The top outline is the foot moved in: by the same distance at the sides, by the row's own
//!   distance at the front and the back.
//! - The dish is a scoop across x on a plane tilted along y, which gets shallower with width. Or it is
//!   a sphere's, stretched to the length of the top.
//! - The front and back walls are planes, or bulge evenly, so where the dish rises towards the sides,
//!   the top edge bows inwards with it. Round a spherical dish, so do the edges at the sides.
//! - What changes with width changes by the [`widening`]: 0 at 1u, approaching 1.
//!
//! A cap that is more than one such loft is a list of solids joined by boolean operations, see
//! [`ResolvedCap`].

use glam::DVec2;

use super::cherry::CHERRY;
use super::design::{Bump, DishRule, LShape, Profile, Releg, Row, Scoop, Snap};
use super::params::{
    Axis, Bevel, Bow, CapParams, Corners, Dish, Edges, Flanks, Frame, Op, Part, PolyParams,
    PolyVertex, Prism, RectOutline, ResolvedCap, ScoopSection, Sides, Solid, Sway, Wall, lerp,
};
use super::sa::SA;
use super::{CapShape, Homing, ProfileId, SculptRow};

/// How far a width is from 1u towards an endless cap: 0 at 1u, 0.5 at 2u, approaching 1.
#[must_use]
pub fn widening(width: f64) -> f64 {
    1.0 - 1.0 / width
}

/// How much of a 1u cap's own scoop a width keeps: 1 at 1u, 0 from 1.5u, smooth in between.
fn ease(width: f64) -> f64 {
    let t = ((width - 1.0) / 0.5).clamp(0.0, 1.0);
    1.0 - t * t * (3.0 - 2.0 * t)
}

/// The front and the back wall of a cap in section, from its foot to its top edge.
fn ends(foot: &Sides, top: &Sides, dish: &Dish, bulge: &Sides) -> Edges<Wall> {
    let wall = |foot: f64, edge: f64, bulge: f64| Wall::new(foot, edge, dish.middle_z(edge), bulge);
    Edges {
        front: wall(foot.front, top.front, -bulge.front),
        back: wall(foot.back, top.back, bulge.back),
    }
}

/// A height over every cap: where cutters that are open at the top end.
const OVER_ANY_CAP: f64 = 30.0;

impl ProfileId {
    /// This profile's design numbers.
    #[must_use]
    pub fn profile(self) -> &'static Profile {
        match self {
            Self::Cherry => &CHERRY,
            Self::Sa => &SA,
        }
    }
}

impl Profile {
    /// A row's design numbers, `None` if the profile has no such row.
    #[must_use]
    pub fn row(&self, row: SculptRow) -> Option<&Row> {
        self.rows[row as usize].as_ref()
    }

    /// The numbers of an L-shaped Enter, or `None` for a shape that is rectangular in plan.
    #[must_use]
    pub fn l_shape(&self, shape: CapShape) -> Option<&LShape> {
        match shape {
            CapShape::Iso => Some(&self.iso),
            CapShape::BigEnter => Some(&self.big_enter),
            CapShape::Plain | CapShape::Convex | CapShape::Stepped | CapShape::Releg => None,
        }
    }

    /// The bar or nub of a homing style, or `None` for a scoop, which has none.
    #[must_use]
    pub fn bump(&self, homing: Homing) -> Option<&Bump> {
        match homing {
            Homing::Bar => Some(&self.bar),
            Homing::Nub => Some(&self.nub),
            Homing::Scoop => None,
        }
    }

    /// Half the size of a cap's foot; `width` and `height` are in units.
    #[must_use]
    pub fn foot_half(&self, width: f64, height: f64) -> DVec2 {
        (DVec2::new(width, height) * self.unit - self.gap) / 2.0
    }

    /// The foot of a cap and the frame of its dish, both centred on the origin.
    fn foot(&self, half: DVec2) -> (RectOutline, Frame) {
        let radii = Corners::all(DVec2::splat(self.foot_radius));
        let foot = RectOutline::straight(Sides::centred(half), radii);
        let frame = Frame {
            centre: DVec2::ZERO,
            half: half.x,
        };
        (foot, frame)
    }

    /// How many times as long as that of a 1u cap the top of one with this foot is, along x and y.
    fn stretch(&self, half: DVec2) -> DVec2 {
        (half - self.side) / (self.foot_half(1.0, 1.0) - self.side)
    }

    /// How the top edges at the sides of a cap sway. Only round a spherical dish they do.
    fn sway(&self, foot: &Sides, top: &Sides, dish: &Dish, bulge: &Sides) -> Flanks<Sway> {
        if let DishRule::Cylindrical(_) = self.dish {
            return Flanks::default();
        }
        let half = top.back.max(-top.front);
        let edge = |foot_x: f64, edge_x: f64, bulge: f64| {
            let top = dish.z(DVec2::new(edge_x, dish.frame.centre.y));
            dish.sway(&Wall::new(foot_x, edge_x, top, bulge), edge_x, half)
        };
        Flanks {
            left: edge(foot.left, top.left, -bulge.left),
            right: edge(foot.right, top.right, bulge.right),
        }
    }

    /// The radii of the back and of the front top corners at a width.
    fn corner_radii(&self, width: f64, front_y: f64) -> Edges<DVec2> {
        let (rule, wider) = (&self.corner, widening(width));
        Edges {
            front: DVec2::new(rule.front_x, front_y) + rule.front_gain * wider,
            back: rule.back + rule.back_gain * wider,
        }
    }

    /// A rectangular cap with its row's dish, or with a scooped homing dish in the same walls.
    ///
    /// # Panics
    ///
    /// If the profile has no such row. A [`CapSpec`](super::spec::CapSpec) always has one that it has.
    #[must_use]
    pub fn plain(
        &self,
        row: SculptRow,
        width: f64,
        height: f64,
        scoop: Option<&Scoop>,
    ) -> CapParams {
        let row = self.row(row).expect("the profile has the row");
        let sculpt = row.tall.filter(|_| height > 1.0).unwrap_or(row.sculpt);
        let (wider, own) = (widening(width), ease(width));
        let half = self.foot_half(width, height);
        let (foot, frame) = self.foot(half);
        let mut dish = match &self.dish {
            DishRule::Cylindrical(rule) => Dish::scooped(
                frame,
                half.x - self.side,
                &ScoopSection {
                    height: sculpt.height + row.rise * wider - rule.settle * (1.0 - own),
                    tilt: sculpt.tilt,
                    kappa: sculpt.kappa,
                    depth: sculpt.depth * (1.0 - rule.flatten * wider),
                    shape: std::array::from_fn(|i| lerp(rule.shape_wide[i], rule.shape_1u[i], own)),
                },
            ),
            DishRule::Spherical { radius } => {
                let stretch = self.stretch(half);
                Dish::spherical(frame, sculpt.height, sculpt.tilt, *radius, stretch)
            }
        };
        let mut sides = foot.sides.inset(Sides {
            left: self.side,
            right: self.side,
            front: sculpt.front + self.front_gain * wider,
            back: sculpt.back,
        });
        let bulge = Sides {
            front: sculpt.bulge.front,
            back: sculpt.bulge.back,
            ..Sides::all(self.side_bulge)
        };
        let walls = |dish: &Dish, top: &Sides| ends(&foot.sides, top, dish, &bulge);
        if let Some(scoop) = scoop {
            let deep = dish.deepened(scoop);
            let wall = walls(&dish, &sides);
            sides.front = deep.meets(&wall.front, sides.front);
            sides.back = deep.meets(&wall.back, sides.back);
            dish = deep;
        }
        let radii = self.corner_radii(width, sculpt.corner_y);
        let wall = walls(&dish, &sides);
        let across = half.x - self.side;
        let top = RectOutline {
            sides,
            corners: Corners::paired(radii.back, radii.front),
            bow: Edges {
                front: dish.bow(&wall.front, sides.front, across, 1.0),
                back: dish.bow(&wall.back, sides.back, across, self.back_bow),
            },
            sway: self.sway(&foot.sides, &sides, &dish, &bulge),
        };
        CapParams {
            bulge,
            ..CapParams::new(foot, top, dish, Bevel::even(self.bevel))
        }
    }

    /// A convex spacebar.
    #[must_use]
    pub fn convex(&self, width: f64, height: f64) -> CapParams {
        let rule = &self.convex;
        let (foot, frame) = self.foot(self.foot_half(width, height));
        let sides = foot.sides.inset(Sides {
            left: rule.side,
            right: rule.side,
            front: rule.front,
            back: rule.back,
        });
        let dish = Dish {
            along: rule.arc,
            ..Dish::plane(frame, 0.0, 0.0)
        };
        let bulge = Sides::all(rule.bulge);
        let corners = Corners::paired(rule.corner_back, rule.corner_front);
        let top = RectOutline {
            sway: self.sway(&foot.sides, &sides, &dish, &bulge),
            ..RectOutline::straight(sides, corners)
        };
        CapParams {
            bulge,
            ..CapParams::new(foot, top, dish, Bevel::even(rule.bevel))
        }
    }

    /// The two parts of a stepped cap: the raised one, which carries the legend, and the ledge.
    #[must_use]
    pub fn stepped(&self, row: SculptRow, width: f64, height: f64) -> [CapParams; 2] {
        /// How far the ledge's front and back walls lean inside the raised part's. Two walls in
        /// one plane would leave slivers where the parts are joined.
        const TUCK: f64 = 0.002;

        let rule = &self.stepped;
        let mut raised = self.plain(row, width - rule.step, height, None);
        raised.top.sides.right = raised.foot.sides.right - rule.right;
        raised.top.corners.back_right = rule.corner_back;
        raised.top.corners.front_right = rule.corner_front;
        // Flush with the whole foot's left end.
        let shift = -rule.step * self.unit / 2.0;
        for sides in [&mut raised.foot.sides, &mut raised.top.sides] {
            sides.left += shift;
            sides.right += shift;
        }
        raised.dish.frame.centre.x += shift;

        // The ledge starts at the raised part's middle, so the two overlap and no walls coincide.
        let mut foot = raised.foot;
        foot.sides.left = raised.dish.frame.centre.x;
        foot.sides.right = self.foot_half(width, height).x;
        let frame = Frame {
            centre: foot.sides.centre(),
            half: (foot.sides.right - foot.sides.left) / 2.0,
        };
        let ledge = &rule.ledge;
        let dish = Dish::plane(frame, ledge.height, raised.dish.tilt());
        let wall = ends(&foot.sides, &raised.top.sides, &raised.dish, &raised.bulge);
        // `inset`: about how far in from the foot the edge is.
        let edge = |wall: &Wall, inset: f64| {
            let inwards = -wall.foot.signum();
            let tucked = Wall {
                foot: wall.foot + inwards * TUCK,
                ..*wall
            };
            dish.meets(&tucked, wall.foot + inwards * inset)
        };
        let sides = Sides {
            left: foot.sides.left + ledge.left,
            right: foot.sides.right - ledge.right,
            front: edge(&wall.front, 2.0),
            back: edge(&wall.back, 0.1),
        };
        // Its walls are the lower part of those that bulge up to the raised part's top.
        let bulge = |wall: &Wall, edge: f64| wall.bulge_up_to(dish.middle_z(edge)).abs();
        let bulge = Sides {
            front: bulge(&wall.front, sides.front),
            back: bulge(&wall.back, sides.back),
            ..Sides::all(ledge.bulge)
        };
        let corners = Corners {
            back_right: ledge.corner_back,
            front_right: ledge.corner_front,
            // Inside the raised part.
            ..Corners::all(DVec2::ONE)
        };
        let top = RectOutline::straight(sides, corners);
        let bevel = Bevel {
            wall: ledge.bevel_wall,
            dish: ledge.bevel_top,
        };
        let ledge = CapParams {
            bulge,
            ..CapParams::new(foot, top, dish, bevel)
        };
        [raised, ledge]
    }

    /// The sharp corners of an L-shaped foot, counter-clockwise from the front left, about the
    /// middle of its bounding box.
    #[must_use]
    pub fn l_foot(&self, shape: &LShape) -> [DVec2; 6] {
        let [width, height] = shape.size();
        let DVec2 { x: a, y: b } = self.foot_half(width, height);
        let gap = self.gap / 2.0;
        // The narrower row's left end.
        let inner = -a + (shape.upper - shape.lower).abs() * self.unit;
        let corners = if shape.upper > shape.lower {
            [
                (inner, -b),
                (a, -b),
                (a, b),
                (-a, b),
                (-a, gap),
                (inner, gap),
            ]
        } else {
            [
                (-a, -b),
                (a, -b),
                (a, b),
                (inner, b),
                (inner, -gap),
                (-a, -gap),
            ]
        };
        corners.map(DVec2::from)
    }

    /// An L-shaped Enter.
    #[must_use]
    pub fn l_cap(&self, shape: &LShape) -> PolyParams {
        let [width, height] = shape.size();
        let half = self.foot_half(width, height);
        let frame = Frame {
            centre: DVec2::ZERO,
            half: half.x,
        };
        let across = half.x - self.side;
        let dish = match &self.dish {
            DishRule::Cylindrical(_) => {
                let scoop = shape.scoop.as_ref();
                let scoop = scoop.expect("a cylindrical dish has a scoop");
                let section = ScoopSection {
                    height: shape.height,
                    tilt: shape.tilt,
                    kappa: scoop.kappa,
                    depth: scoop.depth,
                    shape: scoop.shape,
                };
                let mut dish = Dish::scooped(frame, across, &section);
                dish.along[2..].copy_from_slice(&scoop.arc);
                dish
            }
            DishRule::Spherical { radius } => {
                let stretch = self.stretch(half);
                Dish::spherical(frame, shape.height, shape.tilt, *radius, stretch)
            }
        };

        let foot = self.l_foot(shape);
        let along = |side: usize| (foot[(side + 1) % 6] - foot[side]).normalize();
        let before = |i: usize| (i + 5) % 6;
        // Each corner moves in along the inward normals of both its sides.
        let mut top: [DVec2; 6] = std::array::from_fn(|i| {
            [before(i), i].iter().fold(foot[i], |at, &side| {
                at + along(side).perp() * shape.insets[side]
            })
        });
        // The wall on a side, from its foot to a top edge at the height that the dish has in the
        // middle of the outer sides.
        let is_spherical = dish.bowl.is_some();
        let rim = dish.z(DVec2::new(across, 0.0));
        let walls: [Wall; 6] = std::array::from_fn(|side| {
            // Out of the wall, along x or along y.
            let way = -along(side).perp();
            let (from, to) = (foot[side].dot(way.abs()), top[side].dot(way.abs()));
            let height = if is_spherical { rim } else { dish.middle_z(to) };
            Wall::new(from, to, height, (way.x + way.y) * self.side_bulge)
        });
        if is_spherical {
            // The dish is lower round the corner that the L leaves out, and the walls end sooner.
            let sharp = top;
            for (side, wall) in walls.iter().enumerate() {
                let (at, way) = if along(side).x == 0.0 {
                    (sharp[side].with_y(0.0), DVec2::X)
                } else {
                    (sharp[side].with_x(0.0), DVec2::Y)
                };
                let moved = way * wall.lean_at_top() * (dish.z(at) - rim);
                top[side] += moved;
                top[(side + 1) % 6] += moved;
            }
        }
        let radii = self.corner_radii(width, shape.corner_y);
        let top = std::array::from_fn(|i| {
            // Going round counter-clockwise, front sides run right and back sides run left.
            let faces_front = along(i).x + along(before(i)).x > 0.0;
            let own = if faces_front { radii.front } else { radii.back };
            let is_across = along(i).x != 0.0;
            PolyVertex {
                at: top[i],
                radii: shape.corners[i].unwrap_or(own),
                bow: if is_across {
                    dish.bow(&walls[i], top[i].y, across, 1.0)
                } else {
                    Bow::default()
                },
                sway: if is_spherical && !is_across {
                    dish.sway(&walls[i], top[i].x, half.y - self.side)
                } else {
                    Sway::default()
                },
            }
        });
        let foot = std::array::from_fn(|i| {
            let is_concave = along(before(i)).perp_dot(along(i)) < 0.0;
            let radius = if is_concave {
                shape.foot_notch
            } else {
                self.foot_radius
            };
            PolyVertex {
                at: foot[i],
                radii: DVec2::splat(radius),
                bow: Bow::default(),
                sway: Sway::default(),
            }
        });
        PolyParams {
            bulge: Sides::all(self.side_bulge),
            ..PolyParams::new(foot, top, dish, Bevel::even(shape.bevel))
        }
    }

    /// The slot of an indicator window in `host`, `grow` mm bigger at the sides, back and bottom.
    ///
    /// It is where two prisms overlap: an upright one with the corners seen from above, and one
    /// from front to back with the corners seen from the front.
    fn window_slot(&self, host: &CapParams, grow: f64) -> Solid {
        let rule = &self.window;
        let middle = host.dish.frame.centre.x;
        let x = [middle - rule.half - grow, middle + rule.half + grow];
        let front = host.foot.sides.front - 1.0;
        let upright = Prism {
            axis: Axis::Z,
            x,
            y: [front, rule.back + grow],
            z: [rule.bottom - 1.0, OVER_ANY_CAP],
            corners: Corners::paired(rule.back_radius + grow, 0.0),
        };
        let through = Prism {
            axis: Axis::Y,
            x,
            y: [front - 1.0, rule.back + 1.0],
            z: [rule.bottom - grow, OVER_ANY_CAP],
            corners: Corners::paired(0.0, rule.bottom_radius + grow),
        };
        Solid::Tree(vec![
            Part::base(Solid::Prism(upright)),
            Part::new(Op::Intersect, Solid::Prism(through)),
        ])
    }

    /// Joins the parts of a rectangular cap: `host`, which carries the legend, the solids that are
    /// fused to it, and an indicator window in it.
    pub(super) fn assemble(
        &self,
        host: CapParams,
        fused: impl IntoIterator<Item = Solid>,
        window: bool,
    ) -> ResolvedCap {
        let top_rect = host.top_rect();
        let mut body = vec![Part::base(Solid::cap(host.clone()))];
        body.extend(fused.into_iter().map(|s| Part::new(Op::Union, s)));
        let mut clear = Vec::new();
        if window {
            let hole = self.window_slot(&host, self.window.gap);
            let slot = self.window_slot(&host, 0.0);
            body.push(Part::new(Op::Difference, hole));
            // The insert is the host itself inside the slot, so it is flush with every face.
            clear.push(Part::base(Solid::cap(host)));
            clear.push(Part::new(Op::Intersect, slot));
        }
        ResolvedCap {
            body,
            clear,
            legend: 0,
            top_rect,
        }
    }
}

// -------------------------------------------------------------------------- relegendable caps

impl Profile {
    /// A relegendable cap.
    ///
    /// Both pieces are cut from one outside at the shoulder. The base is the outside up to there,
    /// with a rounded edge, plus the boss, less the pry notches. The lid is the outside from there
    /// up, a gap higher, less the boss grown by the gap. A tab on the lid's inside catches in each
    /// of the pockets in the boss's sides.
    #[must_use]
    pub fn releg(&self, width: f64, height: f64) -> ResolvedCap {
        let rule = &self.releg;
        let half = self.foot_half(width, height);
        let outside = self.flat_topped(rule, width, height);
        let boss = self.boss(half, 0.0, 0.0);
        let top_rect = boss.top_rect();

        let shoulder = CapParams {
            top: outside.section(rule.shoulder),
            dish: Dish::plane(outside.dish.frame, rule.shoulder, 0.0),
            bevel: Bevel::even(rule.shoulder_bevel),
            ..outside.clone()
        };
        let base = rule.shoulder + rule.gap;
        let mut lid = CapParams {
            foot: outside.section(base),
            foot_bevel: rule.rim_bevel,
            lift: base,
            ..outside
        };
        lid.dish.along[0] -= base;

        let difference = |solid| Part::new(Op::Difference, solid);
        ResolvedCap {
            body: vec![
                Part::base(Solid::cap(shoulder)),
                Part::new(Op::Union, self.pocketed_boss(boss, half)),
                difference(self.pry_notch(half.x, 1.0)),
                difference(self.pry_notch(half.x, -1.0)),
            ],
            clear: vec![
                Part::base(Solid::cap(lid)),
                difference(self.lid_inside(half)),
            ],
            legend: 1,
            top_rect,
        }
    }

    /// The outside of a relegendable cap: its row's cap, whose walls run on up to a flat top. The
    /// corners grow with the walls.
    fn flat_topped(&self, rule: &Releg, width: f64, height: f64) -> CapParams {
        let mut cap = self.plain(rule.row, width, height, None);
        let (foot, top) = (cap.foot.sides, cap.top.sides);
        // How many times its old length each wall has, and with it its distance from the foot.
        let side_z = |x: f64| cap.dish.z(DVec2::new(x, 0.0));
        let grow = Sides {
            left: rule.top / side_z(top.left),
            right: rule.top / side_z(top.right),
            front: rule.top / cap.dish.middle_z(top.front),
            back: rule.top / cap.dish.middle_z(top.back),
        };
        let radius = DVec2::splat(self.foot_radius);
        let corners = &cap.top.corners;
        // Planes meet a flat top in straight lines.
        cap.top = RectOutline::straight(
            Sides {
                left: lerp(foot.left, top.left, grow.left),
                right: lerp(foot.right, top.right, grow.right),
                front: lerp(foot.front, top.front, grow.front),
                back: lerp(foot.back, top.back, grow.back),
            },
            Corners::paired(
                radius.lerp(corners.back_right, grow.back),
                radius.lerp(corners.front_right, grow.front),
            ),
        );
        cap.bulge = Sides::all(0.0);
        cap.dish = Dish::plane(cap.dish.frame, rule.top, rule.tilt);
        cap.bevel = Bevel::even(rule.bevel);
        cap
    }

    /// The boss on the base of a cap with this foot, its walls moved out by `grow` and its top up
    /// by `rise`.
    fn boss(&self, cap_half: DVec2, grow: f64, rise: f64) -> CapParams {
        let rule = &self.releg.boss;
        let mut sides = Sides::centred(cap_half).inset(rule.foot_inset);
        sides = sides.inset(Sides {
            left: -grow,
            right: -grow,
            front: -grow,
            back: -grow,
        });
        let frame = Frame {
            centre: sides.centre(),
            half: (sides.right - sides.left) / 2.0,
        };
        let foot = RectOutline::straight(sides, Corners::all(DVec2::splat(rule.foot_radius)));
        let top = RectOutline {
            bow: rule.bow,
            ..RectOutline::straight(sides.inset(rule.top_inset), rule.corners)
        };
        let dish = Dish::plane(frame, rule.height + rise, 0.0);
        CapParams::new(foot, top, dish, Bevel::even(rule.bevel))
    }

    /// The boss from just under the shoulder up, with its pockets.
    ///
    /// Each pocket is a box cut out of the boss. The floor of the pocket is then put back: the boss
    /// with its walls moved in by the pocket's depth, inside a slightly bigger box.
    fn pocketed_boss(&self, boss: CapParams, cap_half: DVec2) -> Solid {
        /// How much bigger the box round a floor is, so that no two faces coincide.
        const CLEAR: f64 = 0.05;
        /// How far under the shoulder the boss starts: its own foot must not show below.
        const BURIED: f64 = 0.5;

        let rule = &self.releg;
        let snap = &rule.snap;
        // Well inside the boss at its narrowest, behind the floor of every pocket.
        let narrowest = boss.top.sides;
        let behind = |side: f64| {
            let wall = if side > 0.0 {
                narrowest.right
            } else {
                -narrowest.left
            };
            wall - snap.depth - 0.5
        };
        let z = [rule.shoulder - BURIED - 0.1, snap.ceiling];
        let everywhere = [-1.0, 1.0].map(|s| 3.0 * s * (cap_half.x + cap_half.y));
        let over_shoulder = Prism::block(
            everywhere,
            everywhere,
            [rule.shoulder - BURIED, OVER_ANY_CAP],
        );

        let mut parts = vec![
            Part::base(Solid::cap(boss)),
            Part::new(Op::Intersect, Solid::Prism(over_shoulder)),
        ];
        let pockets = |grow: f64| {
            snap.places().map(move |(side, y)| {
                let half = snap.half + grow;
                Prism::block(
                    [side * (behind(side) - grow), side * (cap_half.x + 1.0)],
                    [y - half, y + half],
                    [z[0] - grow, z[1] + grow],
                )
            })
        };
        parts.extend(pockets(0.0).map(|p| Part::new(Op::Difference, Solid::Prism(p))));
        parts.extend(pockets(CLEAR).map(|p| {
            let floor = self.boss(cap_half, -snap.depth, 0.0);
            let floor = vec![
                Part::base(Solid::cap(floor)),
                Part::new(Op::Intersect, Solid::Prism(p)),
            ];
            Part::new(Op::Union, Solid::Tree(floor))
        }));
        Solid::Tree(parts)
    }

    /// What the lid is hollowed out with: the boss grown by the gap, less a box where each tab
    /// stays, a gap short of its pocket all round.
    fn lid_inside(&self, cap_half: DVec2) -> Solid {
        let rule = &self.releg;
        let (snap, gap) = (&rule.snap, rule.gap);
        let mut parts = vec![Part::base(Solid::cap(self.boss(cap_half, gap, gap)))];
        parts.extend(snap.places().map(|(side, y)| {
            let half = snap.half - 2.0 * gap;
            let tab = Prism::block(
                [side * (cap_half.x - snap.tab), side * (cap_half.x + 1.0)],
                [y - half, y + half],
                [rule.shoulder - 1.0, snap.ceiling - gap],
            );
            Part::new(Op::Difference, Solid::Prism(tab))
        }));
        Solid::Tree(parts)
    }

    /// The slot under the lid's edge on one side (-1: left, 1: right), open to the outside.
    fn pry_notch(&self, cap_half_x: f64, side: f64) -> Solid {
        let (rule, shoulder) = (&self.releg.notch, self.releg.shoulder);
        let block = Prism::block(
            [side * (cap_half_x - rule.inset), side * (cap_half_x + 2.0)],
            [rule.y - rule.half, rule.y + rule.half],
            [rule.floor, shoulder + 1.0],
        );
        let (left, right) = if side > 0.0 {
            (rule.radius, 0.0)
        } else {
            (0.0, rule.radius)
        };
        Solid::Prism(Prism {
            corners: Corners {
                back_right: right,
                back_left: left,
                front_left: left,
                front_right: right,
            },
            ..block
        })
    }
}

impl Snap {
    /// Where the pockets are: the side (1: right, -1: left) and the middle along y.
    fn places(&self) -> impl Iterator<Item = (f64, f64)> {
        [1.0, -1.0]
            .into_iter()
            .flat_map(|side| self.y.map(|y| (side, y)))
    }
}
