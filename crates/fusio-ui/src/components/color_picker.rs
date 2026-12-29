//! The field of a hue's colours, and the line of all hues. A drag in either is one change.

use iced::mouse::{self, Button, Interaction};
use iced::widget::canvas::{self, Action, Event, Frame, Geometry, Path, Stroke};
use iced::widget::{Canvas, canvas as drawn};
use iced::{Color, Element, Length, Point, Rectangle, Renderer, Size, Theme};

use crate::app::{Grip, Message};
use crate::canvas::is_left;
use crate::hsv::Hsv;
use crate::icons::colour;
use crate::theme::{SMALL, Tokens};

/// Which part of a colour is picked.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Part {
    /// Saturation to the right, and value upwards.
    Field,
    Hue,
}

struct Picker {
    part: Part,
    hsv: Hsv,
    tokens: &'static Tokens,
    /// See [`Studio::grip`](crate::app::Studio::grip).
    grip: Grip,
}

pub fn colour_field<'a>(tokens: &'static Tokens, hsv: Hsv, grip: Grip) -> Element<'a, Message> {
    picker(tokens, hsv, grip, Part::Field).height(118).into()
}

pub fn hue_line<'a>(tokens: &'static Tokens, hsv: Hsv, grip: Grip) -> Element<'a, Message> {
    picker(tokens, hsv, grip, Part::Hue).height(16).into()
}

fn picker(tokens: &'static Tokens, hsv: Hsv, grip: Grip, part: Part) -> Canvas<Picker, Message> {
    let picker = Picker {
        part,
        hsv,
        tokens,
        grip,
    };
    drawn(picker).width(Length::Fill)
}

impl Picker {
    /// The colour at a place. Beyond the edge it is that at the edge.
    fn at(&self, place: Point, size: Size) -> Hsv {
        let across = f64::from((place.x / size.width).clamp(0.0, 1.0));
        let down = f64::from((place.y / size.height).clamp(0.0, 1.0));
        match self.part {
            Part::Field => Hsv {
                saturation: across,
                value: 1.0 - down,
                ..self.hsv
            },
            Part::Hue => Hsv {
                hue: across * 360.0,
                ..self.hsv
            },
        }
    }
}

impl canvas::Program<Message> for Picker {
    /// The drag that goes on while the button is down.
    type State = Option<Grip>;

    fn update(
        &self,
        held: &mut Option<Grip>,
        event: &Event,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> Option<Action<Message>> {
        let pick = |grip| {
            let place = cursor.position_from(bounds.position())?;
            let picked = Message::PickColour(grip, self.at(place, bounds.size()));
            Some(Action::publish(picked).and_capture())
        };
        match event {
            Event::Mouse(mouse::Event::ButtonPressed(Button::Left)) if cursor.is_over(bounds) => {
                *held = Some(self.grip);
                pick(self.grip)
            }
            Event::Mouse(mouse::Event::CursorMoved { .. }) => pick((*held)?),
            event if is_left(event) => {
                *held = None;
                None
            }
            // Maybe outside the window.
            Event::Mouse(mouse::Event::ButtonReleased(Button::Left)) => {
                held.take()?;
                Some(Action::publish(Message::KeepColour).and_capture())
            }
            _ => None,
        }
    }

    fn draw(
        &self,
        _: &Option<Grip>,
        renderer: &Renderer,
        _: &Theme,
        bounds: Rectangle,
        _: mouse::Cursor,
    ) -> Vec<Geometry> {
        let size = bounds.size();
        let (middle, right) = (size.height / 2.0, Point::new(size.width, 0.0));
        let mut ground = Frame::new(renderer, size);
        let pure = |hue: f64| {
            colour(
                Hsv {
                    hue,
                    saturation: 1.0,
                    value: 1.0,
                }
                .hex(),
            )
        };
        let knob = if self.part == Part::Field {
            let area = Path::rounded_rectangle(Point::ORIGIN, size, SMALL.into());
            ground.fill(&area, pure(self.hsv.hue));
            let whiter = canvas::gradient::Linear::new(Point::ORIGIN, right)
                .add_stop(0.0, Color::WHITE)
                .add_stop(1.0, Color::WHITE.scale_alpha(0.0));
            ground.fill(&area, canvas::Gradient::Linear(whiter));
            let darker = canvas::gradient::Linear::new(Point::ORIGIN, Point::new(0.0, size.height))
                .add_stop(0.0, Color::BLACK.scale_alpha(0.0))
                .add_stop(1.0, Color::BLACK);
            ground.fill(&area, canvas::Gradient::Linear(darker));
            let edge = Stroke::default().with_color(self.tokens.border);
            ground.stroke(&area, edge);
            let [across, up] = [self.hsv.saturation, self.hsv.value].map(|share| share as f32);
            Point::new(across * size.width, (1.0 - up) * size.height)
        } else {
            let corner = Point::new(0.0, middle - 6.0);
            let line = Path::rounded_rectangle(corner, Size::new(size.width, 12.0), 6.0.into());
            let hues = (0..=6).fold(
                canvas::gradient::Linear::new(Point::ORIGIN, right),
                |hues, sixth| hues.add_stop(sixth as f32 / 6.0, pure(f64::from(sixth) * 60.0)),
            );
            ground.fill(&line, canvas::Gradient::Linear(hues));
            Point::new((self.hsv.hue / 360.0) as f32 * size.width, middle)
        };
        // All of the knob shows at the edges too.
        let inside = |at: f32, side: f32| at.clamp(7.0, (side - 7.0).max(7.0));
        let knob = Point::new(inside(knob.x, size.width), inside(knob.y, size.height));
        let mut over = Frame::new(renderer, size);
        let fill = match self.part {
            Part::Field => colour(self.hsv.hex()),
            Part::Hue => Color::WHITE,
        };
        over.fill(&Path::circle(knob, 6.0), fill);
        over.stroke(
            &Path::circle(knob, 7.0),
            Stroke::default().with_color(Color::BLACK.scale_alpha(0.5)),
        );
        over.stroke(
            &Path::circle(knob, 5.5),
            Stroke::default().with_color(Color::WHITE).with_width(2.0),
        );
        vec![ground.into_geometry(), over.into_geometry()]
    }

    fn mouse_interaction(
        &self,
        held: &Option<Grip>,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> Interaction {
        match (held.is_some(), cursor.is_over(bounds)) {
            (true, _) => Interaction::Grabbing,
            (false, true) => Interaction::Crosshair,
            _ => Interaction::None,
        }
    }
}

#[cfg(test)]
mod tests {
    use iced::widget::canvas::Program as _;

    use fusio_core::colour::HexColour;

    use super::*;
    use crate::theme::DARK;

    /// The view is made anew after every message, and what the pointer holds is not.
    #[test]
    fn a_drag_is_the_one_that_it_began_as() {
        let bounds = Rectangle::with_size(Size::new(100.0, 100.0));
        let mut held = None;
        let mut say = |grip, event| {
            let hsv = Hsv {
                hue: 0.0,
                saturation: 0.0,
                value: 0.0,
            };
            let picker = Picker {
                part: Part::Field,
                hsv,
                tokens: &DARK,
                grip,
            };
            let cursor = mouse::Cursor::Available(Point::new(50.0, 50.0));
            let action = picker.update(&mut held, &Event::Mouse(event), bounds, cursor);
            match action.and_then(|action| action.into_inner().0) {
                Some(Message::PickColour(grip, _)) => Some(grip),
                Some(Message::KeepColour) => Some(99),
                _ => None,
            }
        };
        let moved = mouse::Event::CursorMoved {
            position: Point::ORIGIN,
        };
        let (down, up) = (
            mouse::Event::ButtonPressed(Button::Left),
            mouse::Event::ButtonReleased(Button::Left),
        );
        assert_eq!(say(3, moved), None);
        assert_eq!(say(3, down), Some(3));
        assert_eq!(say(4, moved), Some(3), "it is let go, and says which it is");
        assert_eq!(say(4, up), Some(99));
        assert_eq!((say(4, up), say(4, moved)), (None, None));
        assert_eq!((say(4, down), say(4, moved)), (Some(4), Some(4)));
        let left = Event::Window(iced::window::Event::Unfocused);
        let cursor = mouse::Cursor::Unavailable;
        let picker = Picker {
            part: Part::Hue,
            hsv: HexColour::new(0, 0, 0).into(),
            tokens: &DARK,
            grip: 4,
        };
        assert!(picker.update(&mut held, &left, bounds, cursor).is_none());
        assert_eq!(held, None);
    }
}
