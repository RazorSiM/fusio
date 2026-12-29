//! The keyboard that wears the caps, as large as its part of the window allows.

use iced::widget::canvas::{self, Action, Event, Frame, Geometry, Image};
use iced::widget::image::FilterMethod;
use iced::{Point, Rectangle, Renderer, Size, Theme, mouse};

use crate::app::{Message, Studio};

pub struct BoardCanvas<'a>(pub &'a Studio);

impl canvas::Program<Message> for BoardCanvas<'_> {
    /// The size that was last told.
    type State = Size;

    fn update(
        &self,
        told: &mut Size,
        _: &Event,
        bounds: Rectangle,
        _: mouse::Cursor,
    ) -> Option<Action<Message>> {
        let size = bounds.size();
        (*told != size).then(|| {
            *told = size;
            Action::publish(Message::BoardSized(size))
        })
    }

    fn draw(
        &self,
        _: &Size,
        renderer: &Renderer,
        _: &Theme,
        bounds: Rectangle,
        _: mouse::Cursor,
    ) -> Vec<Geometry> {
        let Some(board) = &self.0.board else {
            return Vec::new();
        };
        let mut frame = Frame::new(renderer, bounds.size());
        let scale = self.0.scale;
        let [width, height] = board.size_px.map(|side| side as f32 / scale);
        // It may still be the picture for another size.
        let stretched = (bounds.width / width).min(bounds.height / height);
        let is_sharp = (stretched - 1.0).abs() < 0.01;
        let stretched = if is_sharp { 1.0 } else { stretched };
        let free = bounds.size() - Size::new(width, height) * stretched;
        let corner = Point::new(free.width / 2.0, free.height / 2.0);
        let corner = super::on_pixel(corner, bounds.position(), scale);
        let mut above = 0;
        for (strip, rows) in &board.strips {
            let long = |rows: u32| rows as f32 / scale * stretched;
            let area = Rectangle::new(
                Point::new(corner.x, corner.y + long(above)),
                Size::new(width * stretched, long(*rows)),
            );
            let filter = if is_sharp {
                FilterMethod::Nearest
            } else {
                FilterMethod::Linear
            };
            let image = Image::new(strip.clone()).filter_method(filter);
            frame.draw_image(area, image.snap(is_sharp));
            above += rows;
        }
        vec![frame.into_geometry()]
    }
}
