use iced::widget::{Row, button, container};
use iced::{Element, Length};

use super::label;
use crate::theme::{MONO, MONO_SMALL, Tokens, line};

/// A technical name on a ground of its own: a cap, or a file.
pub fn tag<'a, M: 'a>(tokens: &'static Tokens, name: impl Into<String>) -> Element<'a, M> {
    container(label(name.into(), MONO, MONO_SMALL, tokens.ink))
        .padding([3, 7])
        .style(|_| container::Style {
            background: Some(tokens.canvas.into()),
            border: line(tokens.divider, 4.0),
            ..container::Style::default()
        })
        .into()
}

/// The same to click.
pub fn tag_button<'a, M: Clone + 'a>(
    tokens: &'static Tokens,
    name: impl Into<String>,
    press: Option<M>,
) -> Element<'a, M> {
    button(label(name.into(), MONO, MONO_SMALL, tokens.ink))
        .padding([3, 7])
        .on_press_maybe(press)
        .style(|_, status| {
            let hovered = status == button::Status::Hovered;
            button::Style {
                background: Some(
                    if hovered {
                        tokens.hover
                    } else {
                        tokens.elevated
                    }
                    .into(),
                ),
                border: line(
                    if hovered {
                        tokens.brand_line
                    } else {
                        tokens.border
                    },
                    4.0,
                ),
                ..button::Style::default()
            }
        })
        .into()
}

/// Tags beside each other, on as many lines as they need.
pub fn tags<'a, M: 'a>(tags: impl IntoIterator<Item = Element<'a, M>>) -> Element<'a, M> {
    let tags = Row::with_children(tags).spacing(6).width(Length::Fill);
    tags.wrap().vertical_spacing(6).into()
}
