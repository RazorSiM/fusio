//! Moving a picture that is larger than its part of the window, and coming nearer.

use iced::widget::canvas::{self, Action, Event, Geometry};
use iced::{Point, Rectangle, Renderer, Theme, mouse};
use kurbo::Vec2;

use crate::app::Message;
use crate::render;

pub struct Pan {
    /// Whether there is more of the picture than shows.
    pub is_near: bool,
}

impl canvas::Program<Message> for Pan {
    /// Where the pointer was last, while it moves the picture.
    type State = Option<Point>;

    fn update(
        &self,
        held: &mut Option<Point>,
        event: &Event,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> Option<Action<Message>> {
        let Event::Mouse(event) = event else {
            return None;
        };
        let tell = |message| Some(Action::publish(Message::InRender(message)));
        match event {
            mouse::Event::ButtonPressed(mouse::Button::Left | mouse::Button::Middle) => {
                *held = cursor.position_over(bounds);
                None
            }
            mouse::Event::ButtonReleased(_) => {
                *held = None;
                None
            }
            mouse::Event::CursorMoved { position } => {
                let before = held.as_mut().filter(|_| self.is_near)?;
                let by = *position - *before;
                *before = *position;
                tell(render::Message::Pan(Vec2::new(by.x.into(), by.y.into())))
            }
            mouse::Event::WheelScrolled { delta } if cursor.is_over(bounds) => {
                let (mouse::ScrollDelta::Lines { y, .. } | mouse::ScrollDelta::Pixels { y, .. }) =
                    delta;
                let is_near = *y > 0.0;
                (is_near != self.is_near).then(|| tell(render::Message::Near(is_near)))?
            }
            _ => None,
        }
    }

    fn draw(
        &self,
        _: &Option<Point>,
        _: &Renderer,
        _: &Theme,
        _: Rectangle,
        _: mouse::Cursor,
    ) -> Vec<Geometry> {
        Vec::new()
    }

    fn mouse_interaction(
        &self,
        held: &Option<Point>,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> mouse::Interaction {
        match (self.is_near && cursor.is_over(bounds), held) {
            (true, Some(_)) => mouse::Interaction::Grabbing,
            (true, None) => mouse::Interaction::Grab,
            _ => mouse::Interaction::default(),
        }
    }
}
