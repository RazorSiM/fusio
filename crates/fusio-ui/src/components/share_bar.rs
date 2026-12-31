use iced::border::{self, Radius};
use iced::widget::{column, container, row, space};
use iced::{Color, Element, Length, alignment};

use super::{card, label};
use crate::theme::{FULL, MONO, MONO_SMALL, SANS, SANS_MEDIUM, SANS_SEMIBOLD, SM, Tokens, XL, XS};

/// A dot in the colour of what is named beside it.
pub fn dot<'a, M: 'a>(ink: Color) -> Element<'a, M> {
    let dot = container(space().width(8).height(8));
    dot.style(move |_| filled(ink, FULL.into())).into()
}

fn filled(ink: Color, corners: Radius) -> container::Style {
    container::Style {
        background: Some(ink.into()),
        border: border::rounded(corners),
        ..container::Style::default()
    }
}

/// A part of something: its share from 0 to 100, how it is said, and its colour.
pub type Part = (f64, String, Color);

/// How much of something there is, in two parts: its name, a bar, and the two numbers.
pub fn share_bar<'a, M: 'a>(
    tokens: &'static Tokens,
    name: &'a str,
    [first, second]: [Part; 2],
) -> Element<'a, M> {
    /// How finely the bar is divided.
    const STEPS: f64 = 1000.0;
    const HEIGHT: f32 = 8.0;
    let steps = |share: f64| (share / 100.0 * STEPS).round() as u16;
    let [own, other] = [first.0, second.0].map(steps);
    let piece = |steps: u16, ink: Color, corners: Radius| {
        let piece = container(space().height(HEIGHT)).width(Length::FillPortion(steps));
        (steps > 0).then(|| piece.style(move |_| filled(ink, corners)))
    };
    // Only the ends of the whole are round.
    let end = |is_end: bool| if is_end { FULL } else { 0.0 };
    let left = Radius::default().left(FULL).right(end(other == 0));
    let right = Radius::default().left(end(own == 0)).right(FULL);
    let rest = (STEPS as u16).saturating_sub(own + other);
    let rest = (rest > 0).then(|| space().width(Length::FillPortion(rest)));
    let gap = (own > 0 && other > 0).then(|| space().width(1));
    let bar = row![
        piece(own, first.2, left),
        gap,
        piece(other, second.2, right),
        rest
    ];
    let bar = container(bar).width(Length::Fill).height(HEIGHT);
    let bar = bar.style(|_| filled(tokens.hover, FULL.into()));
    let says = |words: String, ink, width: f32| {
        let words = container(label(words, MONO, MONO_SMALL, ink)).width(width);
        words.align_x(alignment::Horizontal::Right)
    };
    let content = row![
        container(label(name, SANS_MEDIUM, SM, tokens.ink)).width(104),
        bar,
        row![says(first.1, first.2, 40.0), says(second.1, second.2, 48.0)],
    ];
    let content = content.spacing(12).align_y(alignment::Vertical::Center);
    container(content).center_y(26).into()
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
