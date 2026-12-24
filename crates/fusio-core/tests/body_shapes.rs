//! Bodies round made-up outlines: corners of any angle, several openings, islands, and several
//! pieces.

use std::f64::consts::TAU;

use fusio_core::layout::body::{Body, Corner, Design, Opening, Outline, Ring};
use glam::DVec2;

use body_checks::{check, on_desk};

mod body_checks;

/// The radii of the design, for the outer edge and for the walls of openings.
const OUTER: f64 = 7.0;
const INNER: f64 = 1.2;

fn ring(corners: &[(f64, f64)], radius: f64) -> Ring {
    let corners = corners.iter().map(|at| Corner {
        at: DVec2::from(*at),
        radius,
    });
    corners.collect()
}

/// A box, counter-clockwise, round a middle and turned by some degrees.
fn turned(middle: (f64, f64), size: (f64, f64), degrees: f64, radius: f64) -> Ring {
    let half = DVec2::from(size) / 2.0;
    let turn = DVec2::from_angle(degrees.to_radians());
    let corners = [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)];
    let corner = |corner: (f64, f64)| Corner {
        at: DVec2::from(middle) + turn.rotate(half * DVec2::from(corner)),
        radius,
    };
    corners.map(corner).into()
}

/// An opening whose corners are given counter-clockwise, as those of its islands are.
fn opening(mut edge: Ring, islands: Vec<Ring>) -> Opening {
    edge.reverse();
    Opening { edge, islands }
}

/// A front that goes out to two thumb rows and back in between them, a back that bends by less than
/// a degree, and a left side that does so inwards.
fn slanted() -> Outline {
    let edge = [
        (-8.0, -95.0),
        (70.0, -112.0),
        (110.0, -113.0),
        (140.0, -106.0),
        (170.0, -113.0),
        (210.0, -112.0),
        (288.0, -95.0),
        (288.0, 8.0),
        (140.0, 8.9),
        (-8.0, 8.0),
        (-7.6, -40.0),
    ];
    let mouth = [
        (0.3, -88.0),
        (70.0, -103.0),
        (110.0, -104.0),
        (140.0, -97.0),
        (170.0, -104.0),
        (210.0, -103.0),
        (279.7, -88.0),
        (279.7, 0.3),
        (0.3, 0.3),
    ];
    Outline {
        edge: ring(&edge, OUTER),
        openings: vec![opening(ring(&mouth, INNER), Vec::new())],
    }
}

/// A box with one opening that is straight, and one that is not.
fn two_openings() -> Outline {
    Outline {
        edge: turned((100.0, -50.0), (240.0, 120.0), 0.0, OUTER),
        openings: vec![
            opening(turned((45.0, -50.0), (110.0, 90.0), 0.0, INNER), Vec::new()),
            opening(
                turned((160.0, -50.0), (60.0, 60.0), 12.0, INNER),
                Vec::new(),
            ),
        ],
    }
}

/// An opening with three pieces of body in it: a box, one that is turned, and one with three sharp
/// corners.
fn islands() -> Outline {
    let sharp = ring(&[(150.0, -70.0), (180.0, -70.0), (165.0, -30.0)], INNER);
    let islands = vec![
        turned((30.0, -50.0), (20.0, 40.0), 0.0, INNER),
        turned((90.0, -50.0), (9.0, 50.0), -30.0, INNER),
        sharp,
    ];
    Outline {
        edge: turned((100.0, -50.0), (240.0, 120.0), 0.0, OUTER),
        openings: vec![opening(
            turned((100.0, -50.0), (220.0, 100.0), 0.0, INNER),
            islands,
        )],
    }
}

/// The halves of a split, each turned its own way.
fn halves() -> Vec<Outline> {
    let half = |middle: f64, degrees: f64| Outline {
        edge: turned((middle, -50.0), (130.0, 100.0), degrees, OUTER),
        openings: vec![opening(
            turned((middle, -50.0), (112.0, 82.0), degrees, INNER),
            Vec::new(),
        )],
    };
    vec![half(0.0, -10.0), half(180.0, 14.0)]
}

#[test]
fn any_outline_makes_a_sound_body() {
    let shapes = [
        ("slanted", vec![slanted()]),
        ("two openings", vec![two_openings()]),
        ("islands", vec![islands()]),
        ("halves", halves()),
    ];
    let level = Design {
        typing_angle_deg: 0.0,
        ..Design::default()
    };
    let steep = Design {
        typing_angle_deg: 11.0,
        front_height: 21.0,
        ..Design::default()
    };
    let tucked = Design {
        front_tuck_deg: 20.0,
        back_tuck_deg: 10.0,
        side_tuck_deg: 5.0,
        ..Design::default()
    };
    for design in [Design::default(), level, steep, tucked] {
        for (name, outlines) in &shapes {
            check(name, &Body::of(outlines, &design), outlines, &design);
        }
    }
}

/// Walls look in twelve directions, and each leans from the desk's vertical by what the design has
/// for the front, the back and the sides, or by something in between.
#[test]
fn a_wall_leans_by_the_way_that_it_looks() {
    let corners: Vec<_> = (0..12)
        .map(|i| DVec2::from_angle(TAU * (f64::from(i) + 0.5) / 12.0) * 80.0)
        .map(|at| (at.x, at.y))
        .collect();
    let solid = Outline {
        edge: ring(&corners, OUTER),
        openings: Vec::new(),
    };
    let design = Design {
        front_tuck_deg: 9.0,
        back_tuck_deg: 4.0,
        side_tuck_deg: 1.0,
        ..Design::default()
    };
    let outlines = [solid];
    let body = Body::of(&outlines, &design);
    check("twelve sides", &body, &outlines, &design);
    let mesh = body.mesh();
    let on_desk = on_desk(&body, &design);
    let mut walls = 0;
    for face in &mesh.faces {
        let normal = mesh.corners_of(face)[0].normal;
        let corners = face.first..face.first + face.sides;
        let at: Vec<_> = corners.map(|corner| mesh.position(corner)).collect();
        // The roundings of the bevels are low, and what is straight in them leans by much more.
        let tuck = -on_desk.transform_vector3(normal).z.asin().to_degrees();
        let large = at[0].distance(at[1]) > 20.0 && at[1].distance(at[2]) > 3.0;
        if face.sides != 4 || !large || !(0.0..15.0).contains(&tuck) {
            continue;
        }
        walls += 1;
        let ahead = normal.truncate().normalize().y.powi(2);
        let of_front = if normal.y < 0.0 { 9.0 } else { 4.0 };
        let expected = 1.0 + (of_front - 1.0) * ahead;
        assert!((tuck - expected).abs() < 0.05, "{normal}: {tuck}");
    }
    assert_eq!(walls, 12);
}

/// Two bodies on one desk are what each would be if the other one were not there, as long as the
/// frontmost edge is the same.
#[test]
fn bodies_share_the_desk() {
    let [left, right] = [0.0, 200.0].map(|middle| Outline {
        edge: turned((middle, -50.0), (130.0, 100.0), 0.0, OUTER),
        openings: Vec::new(),
    });
    let design = Design::default();
    let [even, short] = [0.0, 30.0].map(|less| {
        let mut right = right.clone();
        right.edge[0].at.y += less;
        right.edge[1].at.y += less;
        Body::of(&[left.clone(), right], &design)
    });
    let own = Body::of(&[left], &design);
    let same = |body: &Body| body.points().zip(own.points()).all(|(a, b)| a == b);
    assert!(same(&even) && same(&short));
}
