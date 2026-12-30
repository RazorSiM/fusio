//! The dots that a canvas has where nothing lies on it.

use iced::widget::canvas::{self, Frame, Geometry, Path};
use iced::{Point, Rectangle, Renderer, Size, Theme, mouse};

use crate::app::Message;
use crate::theme::Tokens;

/// How far they are apart.
const STEP: f32 = 24.0;

pub struct Dots(pub &'static Tokens);

impl canvas::Program<Message> for Dots {
    type State = ();

    fn draw(
        &self,
        (): &(),
        renderer: &Renderer,
        _: &Theme,
        bounds: Rectangle,
        _: mouse::Cursor,
    ) -> Vec<Geometry> {
        let mut frame = Frame::new(renderer, bounds.size());
        let count = |side: f32| 0..=(side / STEP) as u16;
        let dots = Path::new(|path| {
            for down in count(bounds.height) {
                for across in count(bounds.width) {
                    let at = [across, down].map(|n| (f32::from(n) + 0.5) * STEP);
                    path.rectangle(Point::new(at[0], at[1]), Size::new(1.5, 1.5));
                }
            }
        });
        frame.fill(&dots, self.0.canvas_grid);
        vec![frame.into_geometry()]
    }
}
