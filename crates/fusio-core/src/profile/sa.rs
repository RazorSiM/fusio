//! The SA profile: its design numbers.
//!
//! Those of the rows, the walls, the edges and the spacebar are measured from the side views of
//! Signature Plastics' drawing of the family, which are to scale: 0.725 inches from foot to foot,
//! 0.5 at the top and 0.462 up to the dish of row 3. The drawing has no measures of the deep dish,
//! the homing bumps, the ledge of a stepped cap, the window and the relegendable cap. Those are
//! Fusio's own.

use glam::DVec2;

use super::design::{
    Boss, Bump, Convex, DishRule, LShape, Ledge, LegendStyle, Notch, Profile, Releg, Row, Scoop,
    Sculpt, Snap, Stepped, TopCorners, Window,
};
use super::params::{Corners, Edges, Sides};
use super::underside::MX;
use super::{Homing, SculptRow};

/// How far the top outline sits in from the foot where a cap is level.
const SIDE: f64 = 2.8575;
/// How far the walls of a level cap bulge.
const BULGE: f64 = 0.6063;
/// Height of the dish of row 3: 0.462 inches.
const LEVEL: f64 = 11.7348;
/// The radii of the top corners.
const CORNER: DVec2 = DVec2::splat(1.9);

/// The home row, which is level. Caps taller than 1u have its sculpt in every row, as they reach
/// over two.
const HOME: Sculpt = Sculpt {
    height: LEVEL,
    tilt: 0.0,
    kappa: 0.0,
    depth: 0.0,
    front: SIDE,
    back: SIDE,
    bulge: Edges {
        front: BULGE,
        back: BULGE,
    },
    corner_y: CORNER.y,
};

const fn row(sculpt: Sculpt) -> Row {
    Row {
        sculpt,
        rise: 0.0,
        tall: Some(HOME),
    }
}

const fn all(distance: f64) -> Sides {
    Sides {
        left: distance,
        right: distance,
        front: distance,
        back: distance,
    }
}

const fn corners(radius: f64) -> Corners<DVec2> {
    let radii = DVec2::splat(radius);
    Corners {
        back_right: radii,
        back_left: radii,
        front_left: radii,
        front_right: radii,
    }
}

/// SA profile: tall, sculpted rows with spherical tops and walls that bulge.
pub static SA: Profile = Profile {
    unit: 19.05,
    gap: 0.635,
    foot_radius: 0.635,
    side: SIDE,
    side_bulge: BULGE,
    bevel: 0.32,
    front_gain: 0.0,
    back_bow: 1.0,
    dish: DishRule::Spherical { radius: 36.83 },
    corner: TopCorners {
        back: CORNER,
        back_gain: DVec2::ZERO,
        front_x: CORNER.x,
        front_gain: DVec2::ZERO,
    },
    rows: [
        None,
        // 13 degrees towards the typist.
        Some(row(Sculpt {
            height: 14.427,
            tilt: 0.230_868,
            front: 2.897,
            back: 3.143,
            bulge: Edges {
                front: 0.7528,
                back: 0.7032,
            },
            ..HOME
        })),
        // 7 degrees towards the typist.
        Some(row(Sculpt {
            height: 12.319,
            tilt: 0.122_785,
            front: 2.837,
            back: 2.972,
            bulge: Edges {
                front: 0.4124,
                back: 0.4934,
            },
            ..HOME
        })),
        Some(row(HOME)),
        // The row of the Q turned round.
        Some(row(Sculpt {
            height: 12.319,
            tilt: -0.122_785,
            front: 2.972,
            back: 2.837,
            bulge: Edges {
                front: 0.4934,
                back: 0.4124,
            },
            ..HOME
        })),
        None,
    ],
    bottom_row: SculptRow::R3,
    homing: Homing::Scoop,
    legends: LegendStyle::Centred,
    convex: Convex {
        // A circle of 33.8 mm.
        arc: [12.446, 0.0, -0.014_793, 0.0, -3.237e-6],
        side: 2.857,
        front: 2.857,
        back: 2.857,
        bulge: 0.5667,
        bevel: 0.435,
        corner_back: CORNER,
        corner_front: CORNER,
    },
    // As deep as leaves the top edge where it is.
    scoop: Scoop {
        deepen: 1.75,
        drop: 0.43,
    },
    // Both in front of the legend.
    bar: Bump {
        at: DVec2::new(0.0, -4.3),
        half: 1.6,
        radius: 0.34,
        lift: 0.142,
    },
    nub: Bump {
        at: DVec2::new(0.0, -4.3),
        half: 0.0,
        radius: 0.3673,
        lift: 0.1125,
    },
    stepped: Stepped {
        step: 0.5,
        right: SIDE,
        corner_back: CORNER,
        corner_front: CORNER,
        ledge: Ledge {
            height: 6.0,
            left: 1.5,
            // The wall of a cap without a step, up to here.
            right: 0.789,
            corner_back: DVec2::splat(1.25),
            corner_front: DVec2::splat(1.25),
            bulge: 0.1445,
            bevel_wall: 0.32,
            bevel_top: 0.32,
        },
    },
    iso: LShape {
        row: SculptRow::R3,
        upper: 1.5,
        lower: 1.25,
        insets: [SIDE; 6],
        corners: [None, None, None, None, None, Some(DVec2::splat(1.6))],
        foot_notch: 1.7,
        corner_y: CORNER.y,
        bevel: 0.32,
        height: LEVEL,
        tilt: 0.0,
        scoop: None,
    },
    big_enter: LShape {
        row: SculptRow::R2,
        upper: 1.5,
        lower: 2.25,
        insets: [SIDE; 6],
        corners: [None, None, None, None, Some(DVec2::splat(1.6)), None],
        foot_notch: 1.7,
        corner_y: CORNER.y,
        bevel: 0.32,
        height: LEVEL,
        tilt: 0.0,
        scoop: None,
    },
    releg: Releg {
        row: SculptRow::R3,
        top: 12.6,
        tilt: 0.0,
        bevel: 0.3,
        shoulder: 8.6,
        shoulder_bevel: 0.25,
        gap: 0.01,
        rim_bevel: 0.19,
        notch: Notch {
            inset: 2.46,
            y: 0.0,
            half: 1.98,
            radius: 0.5,
            floor: 8.2,
        },
        snap: Snap {
            y: [-4.1, 4.1],
            half: 1.0,
            depth: 0.75,
            ceiling: 9.34,
            tab: 3.03,
        },
        boss: Boss {
            foot_inset: all(0.8),
            foot_radius: 2.25,
            top_inset: all(2.39),
            height: 11.4,
            bevel: 0.21,
            corners: corners(0.9),
            bow: Edges {
                front: [0.0; 3],
                back: [0.0; 3],
            },
        },
    },
    window: Window {
        half: 1.4674,
        back: -3.4,
        back_radius: 0.49,
        bottom: 1.0,
        bottom_radius: 0.19,
        gap: 0.01,
    },
    underside: MX,
};
