//! A picture as large as its part of the window allows: a keyboard that wears the caps, or a kit
//! sheet.

use iced::keyboard::{self, Modifiers};
use iced::mouse::{self, Button, Interaction};
use iced::widget::canvas::{self, Action, Event, Frame, Geometry, Image, Path, Stroke};
use iced::widget::image::FilterMethod;
use iced::{Color, Point, Rectangle, Renderer, Size, Theme};

use super::rounded;
use super::seats_canvas::OnScreen;
use crate::app::{ColourTarget, Message, Studio};
use crate::icons::colour;
use crate::jobs::Picture;
use crate::theme::SMALL;

pub struct PictureCanvas<'a, F> {
    pub picture: Option<&'a Picture>,
    /// So many pixels of the screen are one of the window.
    pub scale: f32,
    /// Whom to tell how large its part of the window is.
    pub sized: F,
}

impl<M, F: Fn(Size) -> M> canvas::Program<M> for PictureCanvas<'_, F> {
    /// The size that was last told.
    type State = Size;

    fn update(
        &self,
        told: &mut Size,
        _: &Event,
        bounds: Rectangle,
        _: mouse::Cursor,
    ) -> Option<Action<M>> {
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

/// Interactive hit-testing layer over the Live Keyboard Preview in Kits & Colours: clicking a cap
/// selects its key on the sheet; clicking the case opens the Case Inspector.
pub struct KeyboardOverlay<'a>(pub &'a Studio);

#[derive(Debug, Default)]
pub struct KeyboardHover {
    seat: Option<usize>,
    over_case: bool,
    modifiers: Modifiers,
}

impl KeyboardOverlay<'_> {
    fn picture_rect(&self, bounds: Rectangle) -> Option<Rectangle> {
        let picture = &self.0.board.as_ref()?.picture;
        let (corner, stretched) = fit(picture, bounds.size(), self.0.scale);
        let [w, h] = picture
            .size_px
            .map(|side| side as f32 / self.0.scale * stretched);
        Some(Rectangle::new(corner, Size::new(w, h)))
    }
}

impl canvas::Program<Message> for KeyboardOverlay<'_> {
    type State = KeyboardHover;

    fn update(
        &self,
        state: &mut KeyboardHover,
        event: &Event,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> Option<Action<Message>> {
        if let Event::Keyboard(keyboard::Event::ModifiersChanged(modifiers)) = event {
            state.modifiers = *modifiers;
            return None;
        }
        let Some(board) = &self.0.board else {
            return None;
        };
        let Event::Mouse(mouse_event) = event else {
            return None;
        };
        let place = cursor.position_in(bounds);
        let on_screen = OnScreen::of(&board.picture, bounds.size(), self.0.scale);
        let seat = place.and_then(|at| board.seats.at(on_screen.to_units(at)));
        let pic_rect = self.picture_rect(bounds);
        let over_case = place
            .is_some_and(|at| seat.is_none() && pic_rect.is_some_and(|rect| rect.contains(at)));

        match mouse_event {
            mouse::Event::CursorMoved { .. } | mouse::Event::CursorLeft => {
                let changed = state.seat != seat || state.over_case != over_case;
                state.seat = seat;
                state.over_case = over_case;
                changed.then(Action::request_redraw)
            }
            mouse::Event::ButtonPressed(Button::Left) if place.is_some() => {
                if let Some(seat_idx) = seat {
                    if let Some(at) = board.seats.0[seat_idx].key(&self.0.keyset) {
                        let adds = state.modifiers.shift();
                        let selected = if adds {
                            if self.0.selected.contains(&at) {
                                self.0
                                    .selected
                                    .iter()
                                    .copied()
                                    .filter(|other| *other != at)
                                    .collect()
                            } else {
                                [&self.0.selected[..], &[at]].concat()
                            }
                        } else {
                            vec![at]
                        };
                        return Some(Action::publish(Message::Select(selected)).and_capture());
                    }
                    return Some(Action::capture());
                }
                if over_case {
                    return Some(Action::publish(Message::SelectCase).and_capture());
                }
                Some(Action::publish(Message::Select(Vec::new())).and_capture())
            }
            _ => None,
        }
    }

    fn draw(
        &self,
        state: &KeyboardHover,
        renderer: &Renderer,
        _: &Theme,
        bounds: Rectangle,
        _: mouse::Cursor,
    ) -> Vec<Geometry> {
        let Some(board) = &self.0.board else {
            return Vec::new();
        };
        let tokens = self.0.tokens;
        let mut frame = Frame::new(renderer, bounds.size());
        let on_screen = OnScreen::of(&board.picture, bounds.size(), self.0.scale);
        let line = |colour: Color, width| Stroke::default().with_color(colour).with_width(width);
        let ring = |seat: &fusio_studio::seats::SeatAt| {
            let corners: Vec<_> = seat
                .outline()
                .into_iter()
                .map(|at| on_screen.to_screen(at))
                .collect();
            rounded(&corners, SMALL)
        };

        if (self.0.selected_case.is_selected() || state.over_case)
            && let Some(rect) = self.picture_rect(bounds)
        {
            let inset = 3.0;
            let case_box = Path::rounded_rectangle(
                Point::new(rect.x + inset, rect.y + inset),
                Size::new(
                    (rect.width - inset * 2.0).max(4.0),
                    (rect.height - inset * 2.0).max(4.0),
                ),
                6.0.into(),
            );
            let edge = if self.0.selected_case.is_selected() {
                tokens.brand
            } else {
                tokens.brand_line
            };
            frame.stroke(
                &case_box,
                line(
                    edge,
                    if self.0.selected_case.is_selected() {
                        2.0
                    } else {
                        1.25
                    },
                ),
            );
        }

        // Highlight seats whose sheet keys are currently selected (with live colour/style hover preview).
        if !self.0.selected.is_empty() {
            let preview_colour = self
                .0
                .hover_colour
                .as_deref()
                .and_then(|name| self.0.seen()?.colour(name).map(|c| c.hex));
            let preview_style = self.0.hover_style.as_deref().and_then(|name| {
                let seen = self.0.seen()?;
                let s = seen.style(name)?;
                Some((seen.colour(&s.cap)?.hex, seen.colour(&s.legend)?.hex))
            });
            for seat in &board.seats.0 {
                if seat
                    .key(&self.0.keyset)
                    .is_some_and(|at| self.0.selected.contains(&at))
                {
                    let r = ring(seat);
                    if let Some((cap_hex, ink_hex)) = preview_style {
                        frame.fill(&r, colour(cap_hex).scale_alpha(0.60));
                        let center = on_screen.to_screen(seat.area.center());
                        frame.fill(&Path::circle(center, 5.0), colour(ink_hex));
                    } else if let Some(hex) = preview_colour {
                        let c = colour(hex);
                        match self.0.colour_target {
                            ColourTarget::Caps => frame.fill(&r, c.scale_alpha(0.55)),
                            ColourTarget::Letters => {
                                let center = on_screen.to_screen(seat.area.center());
                                frame.fill(&Path::circle(center, 5.5), c);
                            }
                        }
                    }
                    frame.stroke(&r, line(tokens.brand_line, 4.0));
                    frame.stroke(&r, line(tokens.brand, 1.75));
                }
            }
        }

        if let Some(seat_idx) = state.seat
            && let Some(seat) = board.seats.0.get(seat_idx)
            && seat.key(&self.0.keyset).is_some()
        {
            let r = ring(seat);
            frame.stroke(&r, line(tokens.brand_line, 3.0));
            frame.stroke(&r, line(tokens.brand, 1.25));
        }

        vec![frame.into_geometry()]
    }

    fn mouse_interaction(
        &self,
        state: &KeyboardHover,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> Interaction {
        let on_clickable_seat = state.seat.is_some_and(|idx| {
            self.0
                .board
                .as_ref()
                .and_then(|board| board.seats.0.get(idx))
                .and_then(|seat| seat.key(&self.0.keyset))
                .is_some()
        });
        if cursor.is_over(bounds) && (on_clickable_seat || state.over_case) {
            Interaction::Pointer
        } else {
            Interaction::None
        }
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
