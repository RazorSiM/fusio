use iced::widget::{button, container};
use iced::{Color, Element, alignment};

use super::label;
use crate::theme::{MONO, SANS_MEDIUM, SM, SMALL, Tokens, XS, line};

/// Words to click, without a ground of their own.
pub fn link<'a, M: Clone + 'a>(
    tokens: &'static Tokens,
    words: impl Into<String>,
    press: M,
) -> Element<'a, M> {
    let words = label(words.into(), SANS_MEDIUM, XS, tokens.brand);
    button(words)
        .padding(0)
        .on_press(press)
        .style(|_, _| button::Style::default())
        .into()
}

/// A button with one sign on it. Without a message it does nothing.
pub fn sign<'a, M: Clone + 'a>(
    tokens: &'static Tokens,
    sign: &'a str,
    press: Option<M>,
) -> Element<'a, M> {
    let ink = if press.is_some() {
        tokens.muted
    } else {
        tokens.subtle.scale_alpha(0.4)
    };
    let sign = container(label(sign, MONO, SM, ink));
    let sign = sign
        .center_x(20)
        .center_y(20)
        .align_y(alignment::Vertical::Center);
    button(sign)
        .padding(0)
        .on_press_maybe(press)
        .style(move |_, status| button::Style {
            background: (status == button::Status::Hovered).then(|| tokens.hover.into()),
            border: line(Color::TRANSPARENT, SMALL),
            ..button::Style::default()
        })
        .into()
}
