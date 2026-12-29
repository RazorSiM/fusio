//! The field of a hue's colours, and the line of all hues. A drag in either is one change.

use iced::mouse::{self, Button, Interaction};
use iced::widget::canvas::{self, Action, Event, Frame, Geometry, Path, Stroke};
use iced::widget::{Canvas, canvas as drawn};
use iced::{Color, Element, Length, Point, Rectangle, Renderer, Size, Theme};

use crate::app::Message;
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
}

pub fn colour_field<'a>(tokens: &'static Tokens, hsv: Hsv) -> Element<'a, Message> {
    picker(tokens, hsv, Part::Field).height(118).into()
}

pub fn hue_line<'a>(tokens: &'static Tokens, hsv: Hsv) -> Element<'a, Message> {
    picker(tokens, hsv, Part::Hue).height(16).into()
}

fn picker(tokens: &'static Tokens, hsv: Hsv, part: Part) -> Canvas<Picker, Message> {
    drawn(Picker { part, hsv, tokens }).width(Length::Fill)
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
    /// Whether the button is down.
    type State = bool;

    fn update(
        &self,
        is_down: &mut bool,
        event: &Event,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> Option<Action<Message>> {
        let pick = || {
            let place = cursor.position_from(bounds.position())?;
            Some(Action::publish(Message::PickColour(self.at(place, bounds.size()))).and_capture())
        };
        match event {
            Event::Mouse(mouse::Event::ButtonPressed(Button::Left)) if cursor.is_over(bounds) => {
                *is_down = true;
                pick()
            }
            Event::Mouse(mouse::Event::CursorMoved { .. }) if *is_down => pick(),
            // Maybe outside the window.
            Event::Mouse(mouse::Event::ButtonReleased(Button::Left)) if *is_down => {
                *is_down = false;
                Some(Action::publish(Message::KeepColour).and_capture())
            }
            _ => None,
        }
    }

    fn draw(
        &self,
        _: &bool,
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
        is_down: &bool,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> Interaction {
        match (is_down, cursor.is_over(bounds)) {
            (true, _) => Interaction::Grabbing,
            (false, true) => Interaction::Crosshair,
            _ => Interaction::None,
        }
    }
}
