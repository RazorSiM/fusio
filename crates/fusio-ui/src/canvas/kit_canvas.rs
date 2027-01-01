//! The kit sheet: every cap as `fusio-core` draws it, where its key is.

use fusio_studio::spatial;
use iced::widget::canvas::{self, Frame, Geometry, Image, Path};
use iced::widget::image::{FilterMethod, Handle};
use iced::{Point, Rectangle, Renderer, Size, Theme, mouse};

use super::camera::Camera;
use crate::app::{Message, Studio};
use crate::icons::colour;
use crate::jobs::{Sheet, Sprite};
use crate::theme::MEDIUM;

pub struct KitCanvas<'a>(pub &'a Studio);

impl canvas::Program<Message> for KitCanvas<'_> {
    type State = ();

    fn draw(
        &self,
        (): &(),
        renderer: &Renderer,
        _: &Theme,
        bounds: Rectangle,
        _: mouse::Cursor,
    ) -> Vec<Geometry> {
        let studio = self.0;
        let Some(camera) = studio.camera else {
            return Vec::new();
        };
        let drawn = studio.caps.draw(renderer, bounds.size(), |frame| {
            self.grid(frame, camera);
            self.backdrop(frame, camera);
            if let Some(sheet) = &studio.sheet {
                self.caps(frame, bounds.position(), camera, sheet);
            }
        });
        vec![drawn]
    }
}

impl KitCanvas<'_> {
    /// Dots at every unit.
    fn grid(&self, frame: &mut Frame, camera: Camera) {
        let size = frame.size();
        let first = camera.to_sheet(Point::ORIGIN, size).floor();
        let last = camera.to_sheet(Point::new(size.width, size.height), size);
        let count = |from: f64, to: f64| 0..=(to - from) as i32;
        let dots = Path::new(|path| {
            for down in count(first.y, last.y) {
                for across in count(first.x, last.x) {
                    let at = first + kurbo::Vec2::new(across.into(), down.into());
                    let at = camera.to_screen(at, size);
                    path.rectangle(Point::new(at.x - 0.75, at.y - 0.75), Size::new(1.5, 1.5));
                }
            }
        });
        frame.fill(&dots, self.0.tokens.canvas_grid);
    }

    /// What the kits lie on, in the keyset's own colour.
    fn backdrop(&self, frame: &mut Frame, camera: Camera) {
        let area = self.0.sheet_area();
        let size = frame.size();
        let corner = camera.to_screen(area.origin(), size);
        let end = camera.to_screen(kurbo::Point::new(area.x1, area.y1), size);
        let area = Size::new(end.x - corner.x, end.y - corner.y);
        let sheet = Path::rounded_rectangle(corner, area, MEDIUM.into());
        frame.fill(&sheet, colour(self.0.keyset.backdrop.hex));
    }

    /// The caps, on a canvas that is at `origin` in the window.
    fn caps(&self, frame: &mut Frame, origin: Point, camera: Camera, sheet: &Sheet) {
        let size = frame.size();
        let canvas = Rectangle::with_size(size);
        let scale = self.0.scale;
        // Sprites have one size, and while others are drawn for a new zoom they are stretched.
        let stretched = (camera.px_per_mm(scale) / sheet.px_per_mm) as f32;
        let is_sharp = (stretched - 1.0).abs() < 1e-4;
        let put = |frame: &mut Frame, sprite: &Sprite, middle: Point| {
            let [x, y] = sprite.corner_px.map(|side| side as f32 * stretched / scale);
            let [width, height] = sprite.size_px.map(|side| side as f32 * stretched / scale);
            let area = Rectangle::new(
                Point::new(middle.x + x, middle.y + y),
                Size::new(width, height),
            );
            let Some((clipped, handle)) = clip_sprite(sprite, area, canvas) else {
                return;
            };
            let filter = if is_sharp {
                FilterMethod::Nearest
            } else {
                FilterMethod::Linear
            };
            let image = Image::new(handle).filter_method(filter);
            frame.draw_image(clipped, image.snap(is_sharp));
        };
        let keys = self.0.keys_on_sheet().map(|(at, kit, key)| {
            let middle = camera.to_screen(spatial::rect(kit, key).center(), size);
            let middle = super::on_pixel(middle, origin, scale);
            let look = self.0.look(at);
            (at, middle, sheet.layers(look, &at.in_file(&self.0.keyset)))
        });
        let isolated = self.0.isolation.is_some().then(|| {
            let mut set = self.0.isolated_keys().to_vec();
            set.sort_unstable();
            set
        });
        // Keys that are isolated (or selected) lie cleanly on top; when board isolation is active,
        // non-isolated keys are softly veiled into the backdrop so isolated caps pop out.
        let (upper, lower): (Vec<_>, Vec<_>) = if let Some(iso) = &isolated {
            keys.partition(|(at, _, _)| iso.binary_search(at).is_ok())
        } else {
            keys.partition(|(at, _, _)| self.0.selected.binary_search(at).is_ok())
        };
        let draw_group = |frame: &mut Frame,
                          group: &[(
            fusio_studio::spatial::KeyAt,
            Point,
            Option<&fusio_core::preview::render2d::CapLayers>,
        )]| {
            let group: Vec<_> = group
                .iter()
                .filter_map(|(_, at, layers)| Some((at, (*layers)?)))
                .collect();
            for (middle, layers) in &group {
                put(frame, &sheet.sprites[layers.shadow], **middle);
            }
            for (middle, layers) in &group {
                let layers = [Some(layers.cap), layers.legend, layers.clear];
                for layer in layers.into_iter().flatten() {
                    put(frame, &sheet.sprites[layer], **middle);
                }
            }
        };
        draw_group(frame, &lower);
        if isolated.is_some() {
            let area = self.0.sheet_area();
            let corner = camera.to_screen(area.origin(), size);
            let end = camera.to_screen(kurbo::Point::new(area.x1, area.y1), size);
            let rect = Path::rounded_rectangle(
                corner,
                Size::new(end.x - corner.x, end.y - corner.y),
                MEDIUM.into(),
            );
            frame.fill(&rect, colour(self.0.keyset.backdrop.hex).scale_alpha(0.62));
        }
        draw_group(frame, &upper);
    }
}

/// Clip a sprite draw rectangle to the canvas bounds before painting. Under `tiny-skia`,
/// `Frame::draw_image` does not respect ancestor container clip masks, so sprites straddling
/// the edge must be cropped to the visible sub-rectangle.
fn clip_sprite(sprite: &Sprite, area: Rectangle, canvas: Rectangle) -> Option<(Rectangle, Handle)> {
    let visible = area.intersection(&canvas)?;
    if visible.width <= 0.0 || visible.height <= 0.0 {
        return None;
    }
    if area.is_within(&canvas) {
        return Some((area, sprite.handle.clone()));
    }
    let [sw, sh] = sprite.size_px;
    if sw == 0 || sh == 0 || area.width <= 0.0 || area.height <= 0.0 {
        return None;
    }
    let x0 = (((visible.x - area.x) / area.width) * sw as f32)
        .ceil()
        .clamp(0.0, sw as f32) as u32;
    let y0 = (((visible.y - area.y) / area.height) * sh as f32)
        .ceil()
        .clamp(0.0, sh as f32) as u32;
    let x1 = (((visible.x + visible.width - area.x) / area.width) * sw as f32)
        .floor()
        .clamp(0.0, sw as f32) as u32;
    let y1 = (((visible.y + visible.height - area.y) / area.height) * sh as f32)
        .floor()
        .clamp(0.0, sh as f32) as u32;
    if x1 <= x0 || y1 <= y0 {
        return None;
    }
    let Handle::Rgba { width, pixels, .. } = &sprite.handle else {
        return Some((visible, sprite.handle.clone()));
    };
    let (cw, ch) = (x1 - x0, y1 - y0);
    let stride = *width as usize * 4;
    let row_bytes = cw as usize * 4;
    let mut cropped = Vec::with_capacity(ch as usize * row_bytes);
    for row in y0..y1 {
        let start = row as usize * stride + x0 as usize * 4;
        cropped.extend_from_slice(&pixels[start..start + row_bytes]);
    }
    let dst_x = area.x + (x0 as f32 / sw as f32) * area.width;
    let dst_y = area.y + (y0 as f32 / sh as f32) * area.height;
    let dst_w = (cw as f32 / sw as f32) * area.width;
    let dst_h = (ch as f32 / sh as f32) * area.height;
    Some((
        Rectangle::new(Point::new(dst_x, dst_y), Size::new(dst_w, dst_h)),
        Handle::from_rgba(cw, ch, cropped),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn test_sprite(w: u32, h: u32) -> Sprite {
        let mut rgba = Vec::with_capacity((w * h * 4) as usize);
        for y in 0..h {
            for x in 0..w {
                rgba.extend_from_slice(&[x as u8, y as u8, 255, 255]);
            }
        }
        Sprite {
            handle: Handle::from_rgba(w, h, rgba),
            corner_px: [0, 0],
            size_px: [w, h],
        }
    }

    #[test]
    fn clip_sprite_skips_offscreen_and_crops_straddling_edges() {
        let canvas = Rectangle::with_size(Size::new(100.0, 80.0));
        let sprite = test_sprite(20, 20);

        // Completely outside -> None
        let outside = Rectangle::new(Point::new(120.0, 10.0), Size::new(20.0, 20.0));
        assert!(clip_sprite(&sprite, outside, canvas).is_none());

        // Completely inside -> unchanged bounds
        let inside = Rectangle::new(Point::new(10.0, 10.0), Size::new(20.0, 20.0));
        let (rect, _) = clip_sprite(&sprite, inside, canvas).unwrap();
        assert_eq!(rect, inside);

        // Straddling right & bottom edges -> cropped strictly within canvas
        let edge = Rectangle::new(Point::new(90.0, 70.0), Size::new(20.0, 20.0));
        let (rect, handle) = clip_sprite(&sprite, edge, canvas).unwrap();
        assert!(rect.is_within(&canvas), "{rect:?}");
        assert_eq!(
            rect,
            Rectangle::new(Point::new(90.0, 70.0), Size::new(10.0, 10.0))
        );
        let Handle::Rgba {
            width,
            height,
            pixels,
            ..
        } = handle
        else {
            panic!("expected rgba handle");
        };
        assert_eq!((width, height), (10, 10));
        // Top-left cropped pixel is (0, 0); bottom-right is (9, 9).
        assert_eq!(&pixels[0..4], &[0, 0, 255, 255]);
        let last = (9 * 10 + 9) * 4;
        assert_eq!(&pixels[last..last + 4], &[9, 9, 255, 255]);
    }
}
