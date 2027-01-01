use iced::widget::{Button, button, container, row, text};
use iced::{Color, Element, Length, alignment};

use super::{COMMAND, label};
use crate::theme::{BASE, MONO, SANS_MEDIUM, SM, SMALL, TINY, Tokens, line};

/// The one thing to do next. Without a message it is there, but does nothing yet.
pub fn primary<'a, M: Clone + 'a>(
    tokens: &'static Tokens,
    text: impl text::IntoFragment<'a>,
    letter: &'a str,
    press: Option<M>,
) -> Element<'a, M> {
    let ink = tokens.on_fill;
    let key = container(label(
        format!("{COMMAND} {letter}"),
        MONO,
        TINY,
        ink.scale_alpha(0.8),
    ))
    .padding([1, 4])
    .style(|_| container::Style {
        background: Some(Color::from_rgba8(128, 128, 128, 0.18).into()),
        border: line(Color::TRANSPARENT, 3.0),
        ..container::Style::default()
    });
    let key = (!letter.is_empty()).then_some(key);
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
pub fn ghost<'a, M: Clone + 'a>(
    tokens: &'static Tokens,
    text: impl text::IntoFragment<'a>,
    press: Option<M>,
) -> Element<'a, M> {
    let ink = if press.is_some() {
        tokens.muted
    } else {
        tokens.subtle.scale_alpha(0.55)
    };
    small(label(text, SANS_MEDIUM, SM, ink).into(), press)
        .style(move |_, status| button::Style {
            background: (status == button::Status::Hovered).then(|| tokens.hover.into()),
            border: line(Color::TRANSPARENT, SMALL),
            ..button::Style::default()
        })
        .into()
}

/// Something to do that is not the main thing.
pub fn secondary<'a, M: Clone + 'a>(
    tokens: &'static Tokens,
    text: impl text::IntoFragment<'a>,
    press: M,
) -> Element<'a, M> {
    outlined(
        label(text, SANS_MEDIUM, SM, tokens.ink).into(),
        press,
        move |hovered| {
            let ground = if hovered {
                tokens.hover
            } else {
                tokens.elevated
            };
            (ground, tokens.border)
        },
    )
}

/// Something to do that takes something away.
pub fn danger<'a, M: Clone + 'a>(
    tokens: &'static Tokens,
    text: impl text::IntoFragment<'a>,
    press: M,
) -> Element<'a, M> {
    outlined(
        label(text, SANS_MEDIUM, SM, tokens.error).into(),
        press,
        move |hovered| {
            let ground = if hovered {
                tokens.error_soft
            } else {
                Color::TRANSPARENT
            };
            (ground, tokens.error.scale_alpha(0.5))
        },
    )
}

fn outlined<'a, M: Clone + 'a>(
    content: Element<'a, M>,
    press: M,
    colours: impl Fn(bool) -> (Color, Color) + 'a,
) -> Element<'a, M> {
    small(content, Some(press))
        .style(move |_, status| {
            let (ground, edge) = colours(status == button::Status::Hovered);
            button::Style {
                background: Some(ground.into()),
                border: line(edge, SMALL),
                ..button::Style::default()
            }
        })
        .into()
}

fn small<'a, M: Clone + 'a>(content: Element<'a, M>, press: Option<M>) -> Button<'a, M> {
    let content = container(content).center_y(26);
    button(content).padding([0, 9]).on_press_maybe(press)
}

/// The main thing to do in a side panel, as wide as that. Without a message it cannot be done now.
pub fn wide_primary<'a, M: Clone + 'a>(
    tokens: &'static Tokens,
    text: impl text::IntoFragment<'a>,
    press: impl Into<Option<M>>,
) -> Element<'a, M> {
    let press = press.into();
    let is_off = press.is_none();
    wide(
        label(text, SANS_MEDIUM, BASE, tokens.on_fill).into(),
        press,
        move |hovered| {
            if is_off {
                return (tokens.brand_fill.scale_alpha(0.45), Color::TRANSPARENT);
            }
            let ground = if hovered {
                tokens.brand_strong
            } else {
                tokens.brand_fill
            };
            (ground, Color::TRANSPARENT)
        },
    )
}

/// Something else to do there.
pub fn wide_secondary<'a, M: Clone + 'a>(
    tokens: &'static Tokens,
    text: &'a str,
    press: M,
) -> Element<'a, M> {
    wide(
        label(text, SANS_MEDIUM, BASE, tokens.ink).into(),
        Some(press),
        move |hovered| {
            let ground = if hovered {
                tokens.hover
            } else {
                tokens.elevated
            };
            (ground, tokens.border)
        },
    )
}

/// Something to do there that is seldom wanted.
pub fn wide_ghost<'a, M: Clone + 'a>(
    tokens: &'static Tokens,
    text: &'a str,
    press: M,
) -> Element<'a, M> {
    wide(
        label(text, SANS_MEDIUM, SM, tokens.muted).into(),
        Some(press),
        move |hovered| {
            let ground = if hovered {
                tokens.hover
            } else {
                Color::TRANSPARENT
            };
            (ground, Color::TRANSPARENT)
        },
    )
}

fn wide<'a, M: Clone + 'a>(
    content: Element<'a, M>,
    press: Option<M>,
    colours: impl Fn(bool) -> (Color, Color) + 'a,
) -> Element<'a, M> {
    button(container(content).center_x(Length::Fill).center_y(32))
        .padding(0)
        .width(Length::Fill)
        .on_press_maybe(press)
        .style(move |_, status| {
            let (ground, edge) = colours(status == button::Status::Hovered);
            button::Style {
                background: Some(ground.into()),
                border: line(edge, SMALL),
                ..button::Style::default()
            }
        })
        .into()
}
