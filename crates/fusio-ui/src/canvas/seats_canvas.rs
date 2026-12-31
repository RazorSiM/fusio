//! What lies over the picture of a keyboard: which seats do not have the cap that it was designed with,
//! and the seat under the pointer. It is also what the pointer works on.

use fusio_core::layout::coverage::SeatStatus;
use fusio_studio::seats::{SeatAt, Seats};
use iced::mouse::{self, Button, Interaction};
use iced::widget::canvas::{self, Action, Event, Frame, Geometry, LineDash, Path, Stroke};
use iced::{Color, Point, Rectangle, Renderer, Size, Theme};

use super::picture_canvas::fit;
use super::rounded;
use crate::app::{self, UNIT_MM};
use crate::boards::{Message, SeatFilter, tell};
use crate::jobs::Picture;
use crate::theme::{SMALL, Tokens};

/// Where the seats of a keyboard are in a part of the window that shows its picture.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct OnScreen {
    /// Where the layout's origin is.
    origin: Point,
    /// A unit in pixels of the window.
    unit: f32,
}

impl OnScreen {
    pub fn of(picture: &Picture, part: Size, scale: f32) -> Self {
        let (corner, stretched) = fit(picture, part, scale);
        let mm = picture.px_per_mm as f32 / scale * stretched;
        let [x, y] = picture.origin_mm.map(|at| at as f32 * mm);
        Self {
            origin: Point::new(corner.x - x, corner.y - y),
            unit: UNIT_MM as f32 * mm,
        }
    }

    pub fn to_screen(self, place: kurbo::Point) -> Point {
        let (x, y) = (place.x as f32, place.y as f32);
        Point::new(self.origin.x + x * self.unit, self.origin.y + y * self.unit)
    }

    pub fn to_units(self, at: Point) -> kurbo::Point {
        let place = (at - self.origin) * (1.0 / self.unit);
        kurbo::Point::new(place.x.into(), place.y.into())
    }

    /// The upright box round a seat.
    pub fn area(self, seat: &SeatAt) -> Rectangle {
        let corners = seat.outline().into_iter().map(|at| self.to_screen(at));
        let boxes = corners.map(|at| Rectangle::new(at, Size::ZERO));
        boxes.reduce(|a, b| a.union(&b)).unwrap_or_default()
    }
}

/// The line round a seat that is not as the keyboard was designed, or not in pictures.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Sign {
    pub ink: Color,
    /// Whether pictures do not have the cap there that it is about.
    is_dashed: bool,
}

impl Sign {
    /// That of a seat which fares like this. One that is right has none, and neither has a made-up cap.
    pub fn of(tokens: &Tokens, status: SeatStatus, is_shown: bool) -> Option<Self> {
        let ink = match status {
            SeatStatus::AsDesigned if !is_shown => tokens.ok,
            SeatStatus::CouldFit => tokens.stand_in,
            SeatStatus::WrongRow => tokens.warn,
            SeatStatus::Missing => tokens.error,
            SeatStatus::AsDesigned | SeatStatus::Filled => return None,
        };
        let is_dashed = !is_shown;
        Some(Self { ink, is_dashed })
    }

    fn stroke(self, width: f32) -> Stroke<'static> {
        let line = Stroke::default().with_color(self.ink).with_width(width);
        let segments: &[f32] = if self.is_dashed { &[4.0, 3.0] } else { &[] };
        Stroke {
            line_dash: LineDash {
                segments,
                offset: 0,
            },
            ..line
        }
    }
}

/// A sign by itself, on a small cap or an empty seat, for people to see what it means.
pub struct Sample {
    pub tokens: &'static Tokens,
    pub sign: Option<Sign>,
    pub has_cap: bool,
}

impl canvas::Program<app::Message> for Sample {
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
        let edge = 1.5;
        let size = bounds.size() - Size::new(2.0 * edge, 2.0 * edge);
        let cap = Path::rounded_rectangle(Point::new(edge, edge), size, SMALL.into());
        let ground = if self.has_cap {
            self.tokens.border
        } else {
            self.tokens.canvas
        };
        frame.fill(&cap, ground);
        if let Some(sign) = self.sign {
            frame.stroke(&cap, sign.stroke(1.5));
        }
        vec![frame.into_geometry()]
    }
}

pub struct SeatsCanvas<'a> {
    pub tokens: &'static Tokens,
    pub seats: &'a Seats,
    pub picture: &'a Picture,
    pub scale: f32,
    pub over: Option<usize>,
    pub open: Option<usize>,
    /// When true, missing seats are being previewed as new caps and draw dashed brand rings.
    pub preview_new: bool,
    /// Optional status filter highlighting matching seats and suppressing others.
    pub filter: Option<SeatFilter>,
}

impl canvas::Program<app::Message> for SeatsCanvas<'_> {
    type State = ();

    fn update(
        &self,
        (): &mut (),
        event: &Event,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> Option<Action<app::Message>> {
        let Event::Mouse(event) = event else {
            return None;
        };
        let place = cursor.position_in(bounds);
        let on_screen = OnScreen::of(self.picture, bounds.size(), self.scale);
        let seat = place.and_then(|at| self.seats.at(on_screen.to_units(at)));
        match event {
            mouse::Event::CursorMoved { .. } | mouse::Event::CursorLeft => {
                (seat != self.over).then(|| Action::publish(tell(Message::Over(seat))))
            }
            mouse::Event::ButtonPressed(Button::Left) if place.is_some() => {
                let press = seat.map_or(Message::Dismiss, Message::Press);
                Some(Action::publish(tell(press)).and_capture())
            }
            _ => None,
        }
    }

    fn draw(
        &self,
        (): &(),
        renderer: &Renderer,
        _: &Theme,
        bounds: Rectangle,
        _: mouse::Cursor,
    ) -> Vec<Geometry> {
        let mut frame = Frame::new(renderer, bounds.size());
        let on_screen = OnScreen::of(self.picture, bounds.size(), self.scale);
        let ring = |seat: &SeatAt| {
            let corners = seat.outline().into_iter();
            let corners: Vec<_> = corners.map(|at| on_screen.to_screen(at)).collect();
            rounded(&corners, SMALL)
        };
        let line = |colour: Color, width| Stroke::default().with_color(colour).with_width(width);
        let sign = |seat: &SeatAt| {
            if let Some(filter) = self.filter {
                if !filter.matches_seat(seat) {
                    return None;
                }
                let ink = match filter {
                    SeatFilter::AsDesigned => self.tokens.ok,
                    SeatFilter::CouldFit => self.tokens.stand_in,
                    SeatFilter::WrongRow => self.tokens.warn,
                    SeatFilter::Filled => self.tokens.brand,
                    SeatFilter::Missing => self.tokens.error,
                };
                return Some(Sign {
                    ink,
                    is_dashed: !seat.is_shown() && seat.status() != SeatStatus::Filled,
                });
            }
            if self.preview_new && seat.status() == SeatStatus::Missing {
                Some(Sign {
                    ink: self.tokens.brand,
                    is_dashed: true,
                })
            } else {
                Sign::of(self.tokens, seat.status(), seat.is_shown())
            }
        };
        for seat in &self.seats.0 {
            if let Some(sign) = sign(seat) {
                let ring = ring(seat);
                // Caps can have any colour, also that of the line.
                frame.stroke(&ring, line(self.tokens.surface.scale_alpha(0.7), 3.5));
                frame.stroke(&ring, sign.stroke(1.5));
            }
        }
        let of = |seat: Option<usize>| self.seats.0.get(seat?);
        if let Some(seat) = of(self.over).filter(|_| self.over != self.open) {
            let ring = ring(seat);
            frame.stroke(&ring, line(self.tokens.brand_line, 4.0));
            frame.stroke(&ring, line(self.tokens.brand, 1.5));
        }
        if let Some(seat) = of(self.open) {
            let ink = sign(seat).map_or(self.tokens.brand, |sign| sign.ink);
            let ring = ring(seat);
            frame.stroke(&ring, line(ink.scale_alpha(0.35), 5.0));
            frame.stroke(&ring, line(ink, 2.0));
        }
        vec![frame.into_geometry()]
    }

    fn mouse_interaction(&self, (): &(), bounds: Rectangle, cursor: mouse::Cursor) -> Interaction {
        if self.over.is_some() && cursor.is_over(bounds) {
            Interaction::Pointer
        } else {
            Interaction::None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_place_on_the_screen_is_one_on_the_keyboard() {
        let picture = |px_per_mm: f64| Picture {
            px_per_mm,
            look: (0, 0),
            size_mm: [300.0, 120.0],
            origin_mm: [-20.0, -10.0],
            strips: Vec::new(),
            size_px: [300.0, 120.0].map(|side| (side * px_per_mm) as u32),
        };
        // It fits, it is still the one for another size, and there is room beside it.
        for (px_per_mm, part) in [
            (4.0, Size::new(600.0, 240.0)),
            (1.0, Size::new(600.0, 240.0)),
            (4.0, Size::new(700.0, 240.0)),
        ] {
            let on_screen = OnScreen::of(&picture(px_per_mm), part, 2.0);
            let left = (part.width - 600.0) / 2.0;
            let origin = on_screen.to_screen(kurbo::Point::ZERO);
            assert!((origin - Point::new(left + 40.0, 20.0)).x.abs() < 0.01);
            assert!((origin.y - 20.0).abs() < 0.01);
            let place = kurbo::Point::new(3.25, 1.5);
            let back = on_screen.to_units(on_screen.to_screen(place));
            assert!((back - place).hypot() < 1e-4);
            assert!((on_screen.unit - 38.1).abs() < 0.01);
        }
    }
}
