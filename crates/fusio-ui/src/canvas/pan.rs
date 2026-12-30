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
        if super::is_left(event) {
            *held = None;
        }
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
                // To the side, it goes neither nearer nor further away.
                let turns = *y != 0.0 && is_near != self.is_near;
                turns.then(|| tell(render::Message::Near(is_near)))?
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

#[cfg(test)]
mod tests {
    use iced::Size;
    use iced::widget::canvas::Program as _;

    use super::*;

    #[test]
    fn the_wheel_leads_nearer_and_back_and_to_the_side_nowhere() {
        let bounds = Rectangle::with_size(Size::new(100.0, 100.0));
        let cursor = mouse::Cursor::Available(Point::new(50.0, 50.0));
        let turned = |is_near, x, y| {
            let deltas = [
                mouse::ScrollDelta::Lines { x, y },
                mouse::ScrollDelta::Pixels { x, y },
            ];
            deltas.map(|delta| {
                let event = Event::Mouse(mouse::Event::WheelScrolled { delta });
                let action = Pan { is_near }.update(&mut None, &event, bounds, cursor);
                match action.and_then(|action| action.into_inner().0) {
                    Some(Message::InRender(render::Message::Near(is_near))) => Some(is_near),
                    _ => None,
                }
            })
        };
        for (is_near, x, y, expected) in [
            (false, 0.0, 1.0, Some(true)),
            (true, 0.0, 1.0, None),
            (true, 0.0, -1.0, Some(false)),
            (true, 3.0, 0.0, None),
            (true, -3.0, 0.0, None),
            (false, 3.0, 0.0, None),
        ] {
            assert_eq!(turned(is_near, x, y), [expected; 2], "{is_near} {x} {y}");
        }
    }
}
