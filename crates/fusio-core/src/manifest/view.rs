//! The camera that takes the picture of a keyboard on a desk.

use glam::{DAffine3, DMat3, DVec2, DVec3, Vec3Swizzles};

use crate::layout::stand::rows;
use crate::material::KeycapMaterials;
use crate::schema::{KeyboardCamera, PlacedCamera};

/// A short telephoto lens on a sensor of the usual width: from as far away as it needs to be, the
/// rows hardly converge.
const LENS_MM: f64 = 85.0;
const SENSOR_WIDTH_MM: f64 = 36.0;
const SIZE_PX: [u32; 2] = [3840, 2160];

/// How far the camera stands to the right of the typist, in degrees round the keyboard, and how far
/// it looks down. From all of these places the dishes of the caps show, and so do their fronts. The
/// lights stay where they are, so look at a render before you add an angle.
const fn angles(from: KeyboardCamera) -> [f64; 2] {
    match from {
        KeyboardCamera::Right => [15.0, 42.0],
        KeyboardCamera::Left => [-24.0, 44.0],
        KeyboardCamera::High => [-16.0, 55.0],
        KeyboardCamera::Front => [0.0, 56.0],
    }
}

/// The least there is between the keyboard and each edge of the picture, as a share of its width or
/// height.
const AIR: f64 = 0.08;

/// The camera for a keyboard: these points of it, or a hull of them, are in the picture. It is as
/// near as it can be from where it looks, and level.
pub fn camera(from: KeyboardCamera, keyboard: &[DVec3]) -> PlacedCamera {
    let [aside, down] = angles(from).map(f64::to_radians);
    let backwards = DVec3::new(
        aside.sin() * down.cos(),
        -aside.cos() * down.cos(),
        down.sin(),
    );
    let right = DVec3::Z.cross(backwards).normalize();
    let axes = DMat3::from_cols(right, backwards.cross(right), backwards);

    // How far a line of sight along the edge of the free middle goes sideways and up on its way.
    let [width, height] = SIZE_PX.map(f64::from);
    let edge = DVec2::new(1.0, height / width) * (0.5 - AIR) * SENSOR_WIDTH_MM / LENS_MM;
    // Such lines through every point, by where they are at the depth of the origin: the camera is
    // where the outermost ones meet.
    let seen = keyboard.iter().map(|point| axes.transpose() * *point);
    let (low, high) = seen.fold((DVec2::MAX, DVec2::MIN), |(low, high), point| {
        let aslant = edge * point.z;
        (low.min(point.xy() - aslant), high.max(point.xy() + aslant))
    });
    let distance = ((high - low) / (2.0 * edge)).max_element();
    let place = axes * ((low + high) / 2.0).extend(distance);

    let (low, high) = keyboard
        .iter()
        .fold((DVec3::MAX, DVec3::MIN), |(low, high), point| {
            (low.min(*point), high.max(*point))
        });
    let depth = (place - (low + high) / 2.0).dot(backwards);
    let pixel_um = depth * SENSOR_WIDTH_MM / LENS_MM / width * 1e3;
    let grain = KeycapMaterials::default().textured_abs.grain;
    PlacedCamera {
        matrix: rows(DAffine3::from_mat3_translation(axes, place)),
        lens_mm: LENS_MM,
        sensor_width_mm: SENSOR_WIDTH_MM,
        size_px: SIZE_PX,
        grain_filter: grain.filter(pixel_um),
    }
}
