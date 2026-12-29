//! The parts of the window that are drawn and not put together from widgets.

pub mod board_canvas;
pub mod camera;
pub mod cap_canvas;
pub mod kit_canvas;
pub mod overlay;

use iced::widget::canvas::{Path, path::Builder};
use iced::{Point, Vector};

/// A closed line through corners, each of them rounded.
fn rounded(corners: &[Point], radius: f32) -> Path {
    let middle = |a: Point, b: Point| Point::new(f32::midpoint(a.x, b.x), f32::midpoint(a.y, b.y));
    Path::new(|path: &mut Builder| {
        let (Some(&first), Some(&last)) = (corners.first(), corners.last()) else {
            return;
        };
        path.move_to(middle(last, first));
        for (n, &corner) in corners.iter().enumerate() {
            let next = corners[(n + 1) % corners.len()];
            path.arc_to(corner, middle(corner, next), radius);
        }
        path.close();
    })
}

/// How far two places are apart.
fn distance(a: Point, b: Point) -> f32 {
    let Vector { x, y } = a - b;
    x.hypot(y)
}
