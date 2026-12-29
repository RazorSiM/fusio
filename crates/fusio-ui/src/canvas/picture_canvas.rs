//! A picture as large as its part of the window allows: a keyboard that wears the caps, or a kit
//! sheet.

use iced::widget::canvas::{self, Action, Event, Frame, Geometry, Image};
use iced::widget::image::FilterMethod;
use iced::{Point, Rectangle, Renderer, Size, Theme, mouse};

use crate::app::Message;
use crate::jobs::Picture;

pub struct PictureCanvas<'a, F> {
    pub picture: Option<&'a Picture>,
    /// So many pixels of the screen are one of the window.
    pub scale: f32,
    /// Whom to tell how large its part of the window is.
    pub sized: F,
}

impl<F: Fn(Size) -> Message> canvas::Program<Message> for PictureCanvas<'_, F> {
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
            Action::publish((self.sized)(size))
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
        let Some(picture) = self.picture else {
            return Vec::new();
        };
        let mut frame = Frame::new(renderer, bounds.size());
        let scale = self.scale;
        let (corner, stretched) = fit(picture, bounds.size(), scale);
        let is_sharp = stretched.to_bits() == 1.0_f32.to_bits();
        let width = picture.size_px[0] as f32 / scale;
        let corner = super::on_pixel(corner, bounds.position(), scale);
        let mut above = 0;
        for (strip, rows) in &picture.strips {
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

/// Where the top left corner of a picture is in a part of the window, and how much larger it is there
/// than it was drawn: that is usual while it is still the picture for another size.
pub fn fit(picture: &Picture, part: Size, scale: f32) -> (Point, f32) {
    let [width, height] = picture.size_px.map(|side| side as f32 / scale);
    let stretched = (part.width / width).min(part.height / height);
    let is_sharp = (stretched - 1.0).abs() < 0.01;
    let stretched = if is_sharp { 1.0 } else { stretched };
    let free = part - Size::new(width, height) * stretched;
    (Point::new(free.width / 2.0, free.height / 2.0), stretched)
}
