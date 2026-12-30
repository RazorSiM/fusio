use iced::widget::{column, container, progress_bar, row};
use iced::{Color, Element, Length, alignment};

use super::{card, label};
use crate::theme::{
    FULL, MONO, MONO_SMALL, SANS, SANS_MEDIUM, SANS_SEMIBOLD, SM, Tokens, XL, XS, line,
};

/// How much of something is covered: its name, a bar, and the numbers.
pub fn share_bar<'a, M: 'a>(
    tokens: &'static Tokens,
    name: &'a str,
    percent: f64,
    says: String,
) -> Element<'a, M> {
    let ink = match percent {
        85.0.. => tokens.ok,
        60.0.. => tokens.brand,
        _ => tokens.warn,
    };
    let bar = progress_bar(0.0..=100.0, percent as f32);
    let bar = bar.length(Length::Fill).girth(8);
    let bar = bar.style(move |_| progress_bar::Style {
        background: tokens.hover.into(),
        bar: ink.into(),
        border: line(Color::TRANSPARENT, FULL),
    });
    let says = container(label(says, MONO, MONO_SMALL, tokens.muted));
    let content = row![
        container(label(name, SANS_MEDIUM, SM, tokens.ink)).width(116),
        bar,
        says.width(126).align_x(alignment::Horizontal::Right),
    ];
    let content = content.spacing(12).align_y(alignment::Vertical::Center);
    container(content).center_y(30).into()
}

/// A number that matters, with what it is and a line about it.
pub fn number_card<'a, M: 'a>(
    tokens: &'static Tokens,
    name: &'a str,
    (number, ink): (String, Color),
    unit: String,
    about: String,
) -> Element<'a, M> {
    let number = row![
        label(number, SANS_SEMIBOLD, XL, ink),
        container(label(unit, MONO, XS, tokens.muted)).padding(iced::padding::bottom(4)),
    ];
    let content = column![
        label(name.to_uppercase(), SANS_SEMIBOLD, XS, tokens.muted),
        number.spacing(10).align_y(alignment::Vertical::Bottom),
        label(about, SANS, XS, tokens.subtle),
    ];
    container(content.spacing(8))
        .padding([16, 18])
        .width(Length::Fill)
        .clip(true)
        .style(|_| card(tokens.surface, tokens.divider))
        .into()
}
