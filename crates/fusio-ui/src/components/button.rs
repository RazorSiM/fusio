use iced::widget::{Button, button, container, row};
use iced::{Color, Element, alignment};

use super::label;
use crate::app::Message;
use crate::theme::{MONO, SANS_MEDIUM, SM, SMALL, TINY, Tokens, line};

/// The one thing to do next. Without a message it is there, but does nothing yet.
pub fn primary<'a>(
    tokens: &'static Tokens,
    text: &'a str,
    shortcut: &'a str,
    press: Option<Message>,
) -> Element<'a, Message> {
    let ink = tokens.on_fill;
    let key = container(label(shortcut, MONO, TINY, ink.scale_alpha(0.8)))
        .padding([1, 4])
        .style(|_| container::Style {
            background: Some(Color::from_rgba8(128, 128, 128, 0.18).into()),
            border: line(Color::TRANSPARENT, 3.0),
            ..container::Style::default()
        });
    let content = row![label(text, SANS_MEDIUM, SM, ink), key];
    let content = content.spacing(6).align_y(alignment::Vertical::Center);
    small(content.into(), press)
        .style(move |_, status| {
            let ground = match status {
                button::Status::Hovered => tokens.brand_strong,
                button::Status::Disabled => tokens.brand_fill.scale_alpha(0.45),
                _ => tokens.brand_fill,
            };
            button::Style {
                background: Some(ground.into()),
                border: line(Color::TRANSPARENT, SMALL),
                ..button::Style::default()
            }
        })
        .into()
}

/// Something else that can be done.
pub fn ghost<'a>(
    tokens: &'static Tokens,
    text: &'a str,
    press: Option<Message>,
) -> Element<'a, Message> {
    let ink = if press.is_some() {
        tokens.muted
    } else {
        tokens.subtle
    };
    small(label(text, SANS_MEDIUM, SM, ink).into(), press)
        .style(move |_, status| button::Style {
            background: (status == button::Status::Hovered).then(|| tokens.hover.into()),
            border: line(Color::TRANSPARENT, SMALL),
            ..button::Style::default()
        })
        .into()
}

fn small(content: Element<'_, Message>, press: Option<Message>) -> Button<'_, Message> {
    let content = container(content).center_y(26);
    button(content).padding([0, 9]).on_press_maybe(press)
}
