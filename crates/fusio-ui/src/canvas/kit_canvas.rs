//! The kit sheet: every cap as `fusio-core` draws it, where its key is.

use fusio_studio::spatial;
use iced::widget::canvas::{self, Frame, Geometry, Image, Path};
use iced::widget::image::FilterMethod;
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
                self.caps(frame, camera, sheet);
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

    fn caps(&self, frame: &mut Frame, camera: Camera, sheet: &Sheet) {
        let size = frame.size();
        let scale = self.0.scale;
        // Sprites have one size, and while others are drawn for a new zoom they are stretched.
        let stretched = (camera.px_per_mm(scale) / sheet.px_per_mm) as f32;
        let is_sharp = (stretched - 1.0).abs() < 1e-4;
        let mut put = |sprite: &Sprite, middle: Point| {
            let [x, y] = sprite.corner_px.map(|side| side as f32 * stretched / scale);
            let [width, height] = sprite.size_px.map(|side| side as f32 * stretched / scale);
            let area = Rectangle::new(
                Point::new(middle.x + x, middle.y + y),
                Size::new(width, height),
            );
            let filter = if is_sharp {
                FilterMethod::Nearest
            } else {
                FilterMethod::Linear
            };
            let image = Image::new(sprite.handle.clone()).filter_method(filter);
            frame.draw_image(area, image.snap(is_sharp));
        };
        let on_pixel = |at: f32| (at * scale).round() / scale;
        let keys = spatial::keys(&self.0.keyset).map(|(at, kit, key)| {
            let middle = camera.to_screen(spatial::rect(kit, key).center(), size);
            let middle = Point::new(on_pixel(middle.x), on_pixel(middle.y));
            let look = self.0.compiled.looks.keys[at.kit][at.key];
            (at, middle, sheet.layers(look, &at.in_file(&self.0.keyset)))
        });
        // Keys that are worked on lie on the others, with their shadows.
        let (upper, lower): (Vec<_>, Vec<_>) =
            keys.partition(|(at, _, _)| self.0.selected.binary_search(at).is_ok());
        for keys in [lower, upper] {
            let keys = keys.iter();
            let keys: Vec<_> = keys
                .filter_map(|(_, at, layers)| Some((at, (*layers)?)))
                .collect();
            for (middle, layers) in &keys {
                put(&sheet.sprites[layers.shadow], **middle);
            }
            for (middle, layers) in &keys {
                let layers = [Some(layers.cap), layers.legend, layers.clear];
                for layer in layers.into_iter().flatten() {
                    put(&sheet.sprites[layer], **middle);
                }
            }
        }
    }
}
