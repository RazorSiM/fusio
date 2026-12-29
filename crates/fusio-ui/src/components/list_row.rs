use iced::widget::{button, container};
use iced::{Color, Element, Length, Padding};

use crate::theme::{SMALL, Tokens, line};

/// A row of a list that can be chosen.
pub fn list_row<'a, M: Clone + 'a>(
    tokens: &'static Tokens,
    content: impl Into<Element<'a, M>>,
    padding: impl Into<Padding>,
    is_chosen: bool,
    press: M,
) -> Element<'a, M> {
    button(container(content).width(Length::Fill))
        .width(Length::Fill)
        .padding(padding)
        .on_press(press)
        .style(move |_, status| {
            let (ground, edge) = match status {
                _ if is_chosen => (Some(tokens.brand_soft), tokens.brand_line),
                button::Status::Hovered => (Some(tokens.hover), Color::TRANSPARENT),
                _ => (None, Color::TRANSPARENT),
            };
            button::Style {
                background: ground.map(Into::into),
                border: line(edge, SMALL),
                text_color: tokens.ink,
                ..button::Style::default()
            }
        })
        .into()
}
