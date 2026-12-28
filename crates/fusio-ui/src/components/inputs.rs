//! What the inspector shows values in. Nothing can be typed or chosen in these yet.

use iced::widget::{Row, button, column, container, row, space};
use iced::{Color, Element, Length, alignment};

use super::label;
use crate::app::Message;
use crate::icons;
use crate::theme::{BASE, FULL, MONO, SANS, SANS_MEDIUM, SMALL, Tokens, XS, line};

/// A value with its name, and what it is counted in.
pub fn field<'a>(
    tokens: &'static Tokens,
    name: &'a str,
    value: impl Into<String>,
    unit: &'a str,
) -> Element<'a, Message> {
    let unit = (!unit.is_empty()).then(|| label(unit, MONO, XS, tokens.subtle).into());
    boxed(tokens, name, value.into(), unit)
}

/// A value that is one of a few.
pub fn select<'a>(
    tokens: &'static Tokens,
    name: &'a str,
    value: impl Into<String>,
) -> Element<'a, Message> {
    boxed(tokens, name, value.into(), Some(icons::chevron().into()))
}

fn boxed<'a>(
    tokens: &'static Tokens,
    name: &'a str,
    value: String,
    end: Option<Element<'a, Message>>,
) -> Element<'a, Message> {
    let value = container(label(value, SANS, BASE, tokens.ink)).clip(true);
    let content = row![value.width(Length::Fill), end].spacing(6);
    let content = container(content.align_y(alignment::Vertical::Center));
    let content = content.width(Length::Fill).center_y(30).padding([0, 9]);
    let content = content.style(|_| container::Style {
        background: Some(tokens.elevated.into()),
        border: line(tokens.border, SMALL),
        ..container::Style::default()
    });
    column![label(name, SANS_MEDIUM, XS, tokens.muted), content]
        .spacing(4)
        .into()
}

/// Something that is on or off.
pub fn toggle_row<'a>(
    tokens: &'static Tokens,
    name: &'a str,
    hint: &'a str,
    is_on: bool,
) -> Element<'a, Message> {
    let (track, thumb) = if is_on {
        (tokens.brand_fill, tokens.on_fill)
    } else {
        (tokens.border, tokens.ink)
    };
    let filled = |colour: Color| {
        move |_: &iced::Theme| container::Style {
            background: Some(colour.into()),
            border: line(colour, FULL),
            ..container::Style::default()
        }
    };
    let thumb = container(space().width(14).height(14)).style(filled(thumb));
    let side = if is_on {
        alignment::Horizontal::Right
    } else {
        alignment::Horizontal::Left
    };
    let switch = container(thumb).width(32).height(18).padding(2);
    let copy = column![
        label(name, SANS_MEDIUM, BASE, tokens.ink),
        label(hint, SANS, XS, tokens.subtle),
    ];
    let content = row![
        copy.spacing(1),
        space::horizontal(),
        switch.align_x(side).style(filled(track)),
    ];
    content
        .padding([4, 0])
        .align_y(alignment::Vertical::Center)
        .into()
}

/// A few choices beside each other. Without a message, one only shows what is so.
pub fn segments<'a>(
    tokens: &'static Tokens,
    choices: impl IntoIterator<Item = (&'a str, bool, Option<Message>)>,
    width: Length,
) -> Element<'a, Message> {
    let choices = choices.into_iter().map(|(name, is_on, press)| {
        let ink = if is_on { tokens.ink } else { tokens.muted };
        let name = container(label(name, SANS_MEDIUM, XS, ink)).center_x(width);
        let choice = button(name)
            .padding([4, 10])
            .width(width)
            .on_press_maybe(press);
        let choice = choice.style(move |_, status| {
            let hovered = status == button::Status::Hovered;
            let ground = if is_on {
                Some(tokens.elevated)
            } else {
                hovered.then_some(tokens.hover)
            };
            button::Style {
                background: ground.map(Into::into),
                border: line(
                    if is_on {
                        tokens.border
                    } else {
                        Color::TRANSPARENT
                    },
                    4.0,
                ),
                ..button::Style::default()
            }
        });
        choice.into()
    });
    container(Row::with_children(choices).spacing(2))
        .padding(2)
        .style(|_| container::Style {
            background: Some(tokens.chrome.into()),
            border: line(tokens.divider, SMALL),
            ..container::Style::default()
        })
        .into()
}
