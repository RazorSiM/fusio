use fusio_core::colour::HexColour;
use iced::widget::{Row, container, space};
use iced::{Color, Element};

use crate::icons::colour;
use crate::theme::{Tokens, line};

/// A small square in a colour.
pub fn chip<'a, M: 'a>(tokens: &Tokens, fill: Color, side: f32) -> Element<'a, M> {
    let edge = if tokens.is_dark() {
        Color::WHITE
    } else {
        Color::BLACK
    };
    container(space().width(side).height(side))
        .style(move |_| container::Style {
            background: Some(fill.into()),
            border: line(edge.scale_alpha(0.18), (side / 4.0).min(4.0)),
            ..container::Style::default()
        })
        .into()
}

/// The first colours of a palette beside each other.
pub fn colour_strip<'a, M: 'a>(
    tokens: &Tokens,
    colours: impl Iterator<Item = HexColour>,
) -> Element<'a, M> {
    const MOST: usize = 10;
    let chips = colours
        .take(MOST)
        .map(|hex| chip(tokens, colour(hex), 12.0));
    Row::with_children(chips).spacing(3).into()
}
