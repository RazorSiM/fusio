//! The parts of the window that are drawn and not put together from widgets.

pub mod camera;
pub mod cap_canvas;
pub mod dots;
pub mod guide_canvas;
pub mod kit_canvas;
pub mod overlay;
pub mod pan;
pub mod picture_canvas;
pub mod seats_canvas;

use iced::widget::canvas::{Event, Path, path::Builder};
use iced::{Point, Vector, window};

/// Whether somebody goes to another window. A button that is down goes up there, and nobody here hears
/// of it.
pub fn is_left(event: &Event) -> bool {
    matches!(event, Event::Window(window::Event::Unfocused))
}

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

/// The place next to `at` where a picture begins with a pixel of the screen, for something that is
/// drawn from `origin` in the window.
///
/// It is a quarter of a pixel inside that one: without a graphics card, whatever is behind the point
/// is cut off, and a hair too little would be a whole pixel. With one it is rounded.
fn on_pixel(at: Point, origin: Point, scale: f32) -> Point {
    let on_pixel = |at: f32, origin: f32| (((origin + at) * scale).round() + 0.25) / scale - origin;
    Point::new(on_pixel(at.x, origin.x), on_pixel(at.y, origin.y))
}

/// How far two places are apart.
fn distance(a: Point, b: Point) -> f32 {
    let Vector { x, y } = a - b;
    x.hypot(y)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `iced` does this without a graphics card: it cuts, and does not round.
    #[test]
    fn pictures_side_by_side_begin_where_the_one_before_ends() {
        const ROWS: u16 = 290;
        for scale in [1.0, 1.25, 1.5, 1.75, 2.0] {
            for step in 0..200u16 {
                let origin = Point::new(284.0 + f32::from(step) / 7.0, 593.6);
                let first = on_pixel(Point::new(74.3, 0.4), origin, scale);
                let cut = |at: f32| (at * scale) as i32;
                let across = cut(origin.x + first.x);
                let down = cut(origin.y + first.y);
                assert!((f32::from(across as i16) - (origin.x + 74.3) * scale).abs() <= 0.51);
                for strip in 1..5 {
                    let below = first.y + f32::from(strip * ROWS) / scale;
                    assert_eq!(cut(origin.y + below), down + i32::from(strip * ROWS));
                }
            }
        }
    }
}
