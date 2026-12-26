//! The stems and ribs in a hollow cap, each a closed solid of quads.

use glam::{DVec2, DVec3};

use super::quad::{Builder, CapMesh, Detail};
use crate::profile::params::{Post, Rib};

/// Where the tips of the cross's arms meet the way round a stem, in degrees off the arm's middle.
/// The corners between the arms are half way between them, so the quads from the cross to the
/// outside are of about the same size.
const TIP: f64 = 16.0;

/// A stem: an outside that is round, an inside that is a cross, and two flat ends between them.
#[must_use]
pub fn post(post: &Post, detail: Detail) -> CapMesh {
    // The cross's corners counter-clockwise, three to an arm, and where each is on the way round.
    let DVec2 { x: tip, y: half } = post.cross;
    let corners: Vec<(DVec2, f64)> = (0..4)
        .flat_map(|arm| {
            let quarter = 90.0 * f64::from(arm);
            let turn = DVec2::from_angle(quarter.to_radians());
            [(tip, -half, -TIP), (tip, half, TIP), (half, half, 45.0)]
                .map(|(x, y, angle)| (turn.rotate(DVec2::new(x, y)), quarter + angle))
        })
        .collect();

    // Both rings have equally many points, side by side. The cross's come with the normal of the
    // side that begins there.
    let segments = detail.times(2);
    let mut cross = Vec::new();
    let mut round = Vec::new();
    for (i, (from, start)) in corners.iter().enumerate() {
        let (to, end) = corners[(i + 1) % corners.len()];
        let end = if end < *start { end + 360.0 } else { end };
        let facing = (to - from).perp().normalize();
        for step in 0..segments {
            let share = step as f64 / segments as f64;
            cross.push((from.lerp(to, share), facing));
            let angle = start + (end - start) * share;
            round.push(DVec2::from_angle(angle.to_radians()));
        }
    }

    let mut builder = Builder::plain(detail);
    let mut ring = |plan: Vec<DVec2>| {
        let at = |plan: &DVec2| post.at + plan;
        let low = plan.iter().map(|p| at(p).extend(post.foot));
        let high = plan.iter().map(|p| at(p).extend(post.top.z(at(p))));
        [low.collect(), high.collect()].map(|ring: Vec<DVec3>| builder.places(ring))
    };
    let [out_low, out_high] = ring(round.iter().map(|out| *out * post.radius).collect());
    let [in_low, in_high] = ring(cross.iter().map(|(at, _)| *at).collect());
    let count = round.len();
    for i in 0..count {
        let j = (i + 1) % count;
        let [from, to] = [round[i], round[j]].map(|out| out.extend(0.0));
        builder.smooth([
            (out_low[i], from),
            (out_low[j], to),
            (out_high[j], to),
            (out_high[i], from),
        ]);
        let into_cross = cross[i].1.extend(0.0);
        builder.flat([in_low[j], in_low[i], in_high[i], in_high[j]], into_cross);
        builder.flat([out_low[j], out_low[i], in_low[i], in_low[j]], DVec3::NEG_Z);
        builder.flat([out_high[i], out_high[j], in_high[j], in_high[i]], DVec3::Z);
    }
    builder.finish(0.0)
}

/// A rib: a block with six sides.
#[must_use]
pub fn rib(rib: &Rib, detail: Detail) -> CapMesh {
    let mut builder = Builder::plain(detail);
    let [foot, top] = [rib.foot, rib.top].map(|ring| builder.places(ring));
    let mut face = |vertices: [_; 4], places: [DVec3; 4]| {
        let normal = (places[2] - places[0]).cross(places[3] - places[1]);
        builder.flat(vertices, normal.normalize());
    };
    face(
        [foot[3], foot[2], foot[1], foot[0]],
        [rib.foot[3], rib.foot[2], rib.foot[1], rib.foot[0]],
    );
    face([top[0], top[1], top[2], top[3]], rib.top);
    for i in 0..4 {
        let j = (i + 1) % 4;
        face(
            [foot[i], foot[j], top[j], top[i]],
            [rib.foot[i], rib.foot[j], rib.top[j], rib.top[i]],
        );
    }
    builder.finish(0.0)
}
