//! How the kit sheet is looked at.

use iced::Size;
use kurbo::{Point, Rect, Vec2};

use crate::app::UNIT_MM;

/// A place on the sheet in the middle of its part of the window, and how large a unit is there.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Camera {
    /// In units.
    pub middle: Point,
    /// A unit in pixels of the window.
    pub zoom: f64,
}

impl Camera {
    const LEAST: f64 = 8.0;
    const MOST: f64 = 320.0;

    /// One as it was some time ago. `None` if nobody can look at the sheet like that.
    pub fn at(middle: Point, zoom: f64) -> Option<Self> {
        let is_good = middle.is_finite() && (Self::LEAST..=Self::MOST).contains(&zoom);
        is_good.then_some(Self { middle, zoom })
    }

    /// See an area, in units, on a part of the window. `scale` is that of the screen.
    pub fn on(area: Rect, size: Size, scale: f32) -> Self {
        let across = f64::from(size.width) / area.width().max(1.0);
        let down = f64::from(size.height) / area.height().max(1.0);
        Self {
            middle: area.center(),
            zoom: Self::whole(across.min(down), scale, f64::floor),
        }
    }

    /// The nearest zoom at which a unit is a whole number of the screen's pixels, so that caps of a
    /// size look the same everywhere.
    fn whole(zoom: f64, scale: f32, round: fn(f64) -> f64) -> f64 {
        let scale = f64::from(scale);
        round(zoom.clamp(Self::LEAST, Self::MOST) * scale) / scale
    }

    /// Come nearer by a factor, or go away if it is less than 1. The place under the pointer stays
    /// where it is.
    pub fn zoomed(self, factor: f64, pointer: Vec2, scale: f32) -> Self {
        let round = if factor > 1.0 { f64::ceil } else { f64::floor };
        let zoom = Self::whole(self.zoom * factor, scale, round);
        Self {
            middle: self.middle + pointer / self.zoom - pointer / zoom,
            zoom,
        }
    }

    /// Move the sheet by so many pixels.
    pub fn moved(self, by: Vec2) -> Self {
        Self {
            middle: self.middle - by / self.zoom,
            ..self
        }
    }

    /// Where a place on the sheet shows, on a part of the window with this size.
    pub fn to_screen(self, place: Point, size: Size) -> iced::Point {
        let at = (place - self.middle) * self.zoom;
        iced::Point::new(
            size.width / 2.0 + at.x as f32,
            size.height / 2.0 + at.y as f32,
        )
    }

    /// The place on the sheet that shows there.
    pub fn to_sheet(self, at: iced::Point, size: Size) -> Point {
        self.middle + from_middle(at, size) / self.zoom
    }

    pub fn px_per_mm(self, scale: f32) -> f64 {
        self.zoom * f64::from(scale) / UNIT_MM
    }
}

/// How far a place on a part of the window is from its middle.
pub fn from_middle(at: iced::Point, size: Size) -> Vec2 {
    let middle = Vec2::new(f64::from(size.width) / 2.0, f64::from(size.height) / 2.0);
    Vec2::new(f64::from(at.x), f64::from(at.y)) - middle
}

#[cfg(test)]
mod tests {
    use super::*;

    const SIZE: Size = Size::new(800.0, 400.0);

    #[test]
    fn the_place_under_the_pointer_stays() {
        let camera = Camera::on(Rect::new(0.0, 0.0, 20.0, 6.0), SIZE, 1.5);
        let pointer = iced::Point::new(130.0, 310.0);
        let place = camera.to_sheet(pointer, SIZE);
        for factor in [1.1, 0.9, 100.0, 0.001] {
            let zoomed = camera.zoomed(factor, from_middle(pointer, SIZE), 1.5);
            let now = zoomed.to_sheet(pointer, SIZE);
            assert!((now - place).hypot() < 1e-9, "{factor}: {now:?} {place:?}");
            assert!((zoomed.zoom * 1.5).fract().abs() < 1e-9);
        }
    }

    #[test]
    fn all_of_an_area_shows() {
        let area = Rect::new(-3.0, 2.0, 21.0, 9.0);
        let camera = Camera::on(area, SIZE, 1.0);
        for corner in [area.origin(), Point::new(area.x1, area.y1)] {
            let at = camera.to_screen(corner, SIZE);
            assert!(iced::Rectangle::with_size(SIZE).expand(0.5).contains(at));
        }
    }
}
