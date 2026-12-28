//! The Cherry profile: its design numbers.

use glam::DVec2;

use super::design::{
    Boss, Bump, Convex, DishRule, LScoop, LShape, Ledge, LegendStyle, Notch, Profile, Releg, Row,
    Scoop, ScoopRule, Sculpt, Snap, Stepped, TopCorners, Window,
};
use super::params::{Corners, Edges, Sides};
use super::underside::MX;
use super::{Homing, SculptRow};

/// How far the top outline sits in from the foot at the sides.
const SIDE: f64 = 3.03;

/// Its walls are planes.
const STRAIGHT: Edges<f64> = Edges {
    front: 0.0,
    back: 0.0,
};

const fn v(x: f64, y: f64) -> DVec2 {
    DVec2::new(x, y)
}

/// Cherry profile: low, sculpted rows with cylindrical tops.
pub static CHERRY: Profile = Profile {
    unit: 19.05,
    gap: 0.95,
    foot_radius: 0.38,
    side: SIDE,
    side_bulge: 0.0,
    bevel: 0.3125,
    front_gain: 0.0713,
    back_bow: 1.83,
    dish: DishRule::Cylindrical(ScoopRule {
        shape_1u: [0.8255, 0.4674, -0.2929],
        shape_wide: [0.8077, 0.2044, -0.0122],
        flatten: 0.2763,
        settle: 0.0322,
    }),
    corner: TopCorners {
        back: v(1.52, 1.525),
        back_gain: v(0.245, 0.097),
        front_x: 1.517,
        front_gain: v(0.144, 0.146),
    },
    rows: [
        Some(Row {
            sculpt: Sculpt {
                height: 12.2616,
                tilt: 0.03478,
                kappa: -0.00052,
                depth: 0.5234,
                front: 3.1449,
                back: 0.4389,
                bulge: STRAIGHT,
                corner_y: 1.670,
            },
            rise: 0.178,
            tall: None,
        }),
        Some(Row {
            sculpt: Sculpt {
                height: 9.3191,
                tilt: -0.00019,
                kappa: -0.00052,
                depth: 0.5247,
                front: 3.2064,
                back: 0.3257,
                bulge: STRAIGHT,
                corner_y: 1.611,
            },
            rise: 0.178,
            tall: None,
        }),
        Some(Row {
            sculpt: Sculpt {
                height: 7.1602,
                tilt: -0.05495,
                kappa: -0.00009,
                depth: 0.5204,
                front: 3.2758,
                back: 0.2341,
                bulge: STRAIGHT,
                corner_y: 1.579,
            },
            rise: 0.137,
            tall: None,
        }),
        Some(Row {
            sculpt: Sculpt {
                height: 6.3924,
                tilt: -0.10294,
                kappa: -0.00102,
                depth: 0.5238,
                front: 3.3514,
                back: 0.1924,
                bulge: STRAIGHT,
                corner_y: 1.560,
            },
            rise: 0.1394,
            tall: Some(Sculpt {
                height: 6.8414,
                tilt: -0.00899,
                kappa: 0.00104,
                depth: 0.5114,
                front: 3.3512,
                back: 0.2337,
                bulge: STRAIGHT,
                corner_y: 1.653,
            }),
        }),
        Some(Row {
            sculpt: Sculpt {
                height: 7.2382,
                tilt: -0.19336,
                kappa: -0.00489,
                depth: 0.5405,
                front: 3.5638,
                back: 0.1939,
                bulge: STRAIGHT,
                corner_y: 1.486,
            },
            rise: 0.1414,
            tall: Some(Sculpt {
                height: 7.0109,
                tilt: -0.08306,
                kappa: -0.00059,
                depth: 0.5252,
                front: 3.5660,
                back: 0.1923,
                bulge: STRAIGHT,
                corner_y: 1.553,
            }),
        }),
        Some(Row {
            sculpt: Sculpt {
                height: 8.7089,
                tilt: -0.26083,
                kappa: -0.00743,
                depth: 0.5517,
                front: 3.7729,
                back: 0.2246,
                bulge: STRAIGHT,
                corner_y: 1.446,
            },
            rise: 0.2309,
            tall: Some(Sculpt {
                height: 8.0052,
                tilt: -0.13713,
                kappa: -0.00170,
                depth: 0.5349,
                front: 3.7751,
                back: 0.1924,
                bulge: STRAIGHT,
                corner_y: 1.507,
            }),
        }),
    ],
    bottom_row: SculptRow::R4,
    homing: Homing::Bar,
    legends: LegendStyle::Corner,
    convex: Convex {
        arc: [8.7072, -0.11490, -0.013_441, 2.22e-4, -4.54e-5],
        side: 3.003,
        front: 3.303,
        back: 0.229,
        bulge: 0.0,
        bevel: 0.265,
        corner_back: v(1.69, 1.53),
        corner_front: v(1.62, 1.71),
    },
    scoop: Scoop {
        deepen: 1.93,
        drop: 0.443,
    },
    bar: Bump {
        at: v(0.0, -3.7227),
        half: 1.5974,
        radius: 0.3414,
        lift: 0.1424,
    },
    nub: Bump {
        at: v(0.0, 1.7308),
        half: 0.0,
        radius: 0.3673,
        lift: 0.1125,
    },
    stepped: Stepped {
        step: 0.5,
        right: 3.0134,
        corner_back: v(1.181, 1.014),
        corner_front: v(1.179, 1.241),
        ledge: Ledge {
            height: 3.8353,
            left: 1.4545,
            right: 1.6415,
            corner_back: v(1.8766, 1.2291),
            corner_front: v(1.9088, 2.489),
            bulge: 0.0,
            bevel_wall: 0.2318,
            bevel_top: 0.2286,
        },
    },
    iso: LShape {
        row: SculptRow::R3,
        upper: 1.5,
        lower: 1.25,
        insets: [3.398, SIDE, 0.235, SIDE, 3.285, SIDE],
        corners: [
            Some(v(2.072, 1.786)),
            None,
            None,
            None,
            None,
            Some(v(1.468, 1.563)),
        ],
        foot_notch: 0.38,
        corner_y: 1.653,
        bevel: 0.3475,
        height: 6.9093,
        tilt: -0.00989,
        scoop: Some(LScoop {
            kappa: 0.00216,
            depth: 0.4912,
            shape: [0.7437, 0.2200, 0.0364],
            arc: [0.0, 0.0, 0.0],
        }),
    },
    big_enter: LShape {
        row: SculptRow::R2,
        upper: 1.5,
        lower: 2.25,
        insets: [3.387, SIDE, 0.237, 3.003, 0.358, SIDE],
        corners: [None, None, None, None, Some(v(1.745, 1.582)), None],
        foot_notch: 0.38,
        corner_y: 1.653,
        bevel: 0.295,
        height: 6.9003,
        tilt: -0.01121,
        scoop: Some(LScoop {
            kappa: 0.00176,
            depth: 0.4653,
            shape: [0.9893, -0.2509, 0.2616],
            arc: [0.000_184_499, 6.909e-6, -1.039e-6],
        }),
    },
    releg: Releg {
        row: SculptRow::R1,
        top: 9.8630,
        tilt: -0.00038,
        bevel: 0.205,
        shoulder: 6.8499,
        shoulder_bevel: 0.2075,
        gap: 0.01,
        rim_bevel: 0.19,
        notch: Notch {
            inset: 2.5153,
            y: 1.1255,
            half: 1.9796,
            radius: 0.4966,
            floor: 6.4499,
        },
        snap: Snap {
            y: [-2.9793, 5.2207],
            half: 1.0,
            depth: 0.7521,
            ceiling: 7.5899,
            tab: 3.1622,
        },
        boss: Boss {
            foot_inset: Sides {
                left: 0.81604,
                right: 0.81604,
                front: 0.81622,
                back: 0.78667,
            },
            foot_radius: 2.25,
            top_inset: Sides {
                left: 2.73004,
                right: 2.73004,
                front: 3.08447,
                back: 0.29867,
            },
            height: 8.9087,
            bevel: 0.2075,
            corners: Corners {
                back_right: v(0.86616, 0.83869),
                back_left: v(0.86616, 0.83869),
                front_left: v(0.86869, 0.90331),
                front_right: v(0.86869, 0.90331),
            },
            bow: Edges {
                front: [-0.034_721, 0.17329, 0.0],
                back: [0.034_003, -0.16887, 0.0],
            },
        },
    },
    window: Window {
        half: 1.4674,
        back: -2.8626,
        back_radius: 0.4909,
        bottom: 1.01,
        bottom_radius: 0.1913,
        gap: 0.01,
    },
    underside: MX,
};
