use iced::widget::{button, container};
use iced::{Color, Element};

use super::label;
use crate::theme::{SANS, SM, SMALL, Tokens, line};

/// A small cross that takes something away.
pub fn cross<'a, M: Clone + 'a>(tokens: &'static Tokens, press: M) -> Element<'a, M> {
    let sign = container(label("×", SANS, SM, tokens.muted)).center(20);
    button(sign)
        .padding(0)
        .on_press(press)
        .style(move |_, status| button::Style {
            background: (status == button::Status::Hovered).then(|| tokens.error_soft.into()),
            border: line(Color::TRANSPARENT, SMALL),
            ..button::Style::default()
        })
        .into()
}
