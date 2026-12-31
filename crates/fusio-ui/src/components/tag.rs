use iced::widget::{Row, button, container};
use iced::{Color, Element, Length};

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
    clickable(
        tokens,
        label(name.into(), MONO, MONO_SMALL, tokens.ink),
        press,
    )
}

/// A cap to add with a click, and a number that says why.
pub fn tag_to_add<'a, M: Clone + 'a>(
    tokens: &'static Tokens,
    name: impl Into<String>,
    (number, ink): (String, Color),
    press: Option<M>,
) -> Element<'a, M> {
    let inks = if press.is_some() {
        [tokens.ink, ink, tokens.brand]
    } else {
        [tokens.subtle; 3]
    };
    let words = [name.into(), number, "+".to_owned()];
    let words = words.into_iter().zip(inks);
    let words = words.map(|(words, ink)| label(words, MONO, MONO_SMALL, ink).into());
    clickable(tokens, Row::with_children(words).spacing(7), press)
}

fn clickable<'a, M: Clone + 'a>(
    tokens: &'static Tokens,
    content: impl Into<Element<'a, M>>,
    press: Option<M>,
) -> Element<'a, M> {
    button(content)
        .padding([3, 7])
        .on_press_maybe(press)
        .style(|_, status| {
            let hovered = status == button::Status::Hovered;
            let (ground, edge) = if hovered {
                (tokens.hover, tokens.brand_line)
            } else {
                (tokens.elevated, tokens.border)
            };
            button::Style {
                background: Some(ground.into()),
                border: line(edge, 4.0),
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
