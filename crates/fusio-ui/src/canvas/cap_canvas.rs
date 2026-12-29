//! One cap by itself, as the kit sheet has it.

use fusio_studio::spatial::KeyAt;
use iced::widget::canvas::{self, Frame, Geometry, Image};
use iced::{Point, Rectangle, Renderer, Size, Theme, mouse};

use crate::app::{Message, Studio};

/// A cap in the middle of its place, as large as fits.
pub struct CapCanvas<'a> {
    pub studio: &'a Studio,
    pub key: KeyAt,
}

impl canvas::Program<Message> for CapCanvas<'_> {
    type State = ();

    fn draw(
        &self,
        (): &(),
        renderer: &Renderer,
        _: &Theme,
        bounds: Rectangle,
        _: mouse::Cursor,
    ) -> Vec<Geometry> {
        let studio = self.studio;
        let Some(sheet) = &studio.sheet else {
            return Vec::new();
        };
        let look = studio.look(self.key);
        let Some(layers) = sheet.layers(look, &self.key.in_file(&studio.keyset)) else {
            return Vec::new();
        };
        let mut frame = Frame::new(renderer, bounds.size());
        let shadow = &sheet.sprites[layers.shadow];
        // The shadow is what reaches furthest.
        let [width, height] = shadow.size_px.map(|side| side as f32);
        let scale = (bounds.width / width).min(bounds.height / height);
        let middle = Point::new(bounds.width / 2.0, bounds.height / 2.0);
        let all = [
            Some(layers.shadow),
            Some(layers.cap),
            layers.legend,
            layers.clear,
        ];
        for layer in all.into_iter().flatten() {
            let sprite = &sheet.sprites[layer];
            let [x, y] = sprite.corner_px.map(|side| side as f32 * scale);
            let [width, height] = sprite.size_px.map(|side| side as f32 * scale);
            let corner = Point::new(middle.x + x, middle.y + y);
            let area = Rectangle::new(corner, Size::new(width, height));
            frame.draw_image(area, Image::new(sprite.handle.clone()));
        }
        vec![frame.into_geometry()]
    }
}
