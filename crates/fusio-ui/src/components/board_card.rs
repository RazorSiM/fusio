use iced::widget::{button, column, container, row};
use iced::{Color, Element, Length, alignment};

use super::{Tone, badge_mono, label};
use crate::theme::{BASE, MEDIUM, MONO, MONO_MEDIUM, MONO_SMALL, SANS_SEMIBOLD, Tokens, line};

/// What a card says of a keyboard.
pub struct BoardCard<'a, M> {
    pub picture: Element<'a, M>,
    /// The colour behind the picture.
    pub backdrop: Color,
    pub name: &'a str,
    /// `Built-in`, or where its layout is.
    pub kind: &'a str,
    pub about: String,
    pub state: (Tone, String),
    pub is_chosen: bool,
    pub press: M,
}

/// A keyboard of the keyset: its picture, and how the kits cover it.
pub fn board_card<'a, M: Clone + 'a>(
    tokens: &'static Tokens,
    card: BoardCard<'a, M>,
) -> Element<'a, M> {
    let ink = match card.state.0 {
        Tone::Ok => tokens.ok,
        Tone::StandIn => tokens.stand_in,
        Tone::Warn => tokens.warn,
        Tone::Error => tokens.error,
        Tone::Neutral | Tone::Brand => tokens.muted,
    };
    let middle = alignment::Vertical::Center;
    let name = container(label(card.name, SANS_SEMIBOLD, BASE, tokens.ink));
    let title = row![
        name.width(Length::Fill).clip(true),
        badge_mono(tokens, Tone::Neutral, card.kind),
    ];
    let about = container(label(card.about, MONO, MONO_SMALL, tokens.subtle));
    let state = row![
        about.width(Length::Fill).clip(true),
        label(card.state.1, MONO_MEDIUM, MONO_SMALL, ink),
    ];
    let words = column![
        title.spacing(8).align_y(middle),
        state.spacing(8).align_y(middle),
    ];
    let backdrop = card.backdrop;
    let picture = container(card.picture)
        .padding(5)
        .style(move |_| container::Style {
            background: Some(backdrop.into()),
            border: iced::border::rounded(iced::border::top(MEDIUM - 2.0)),
            ..container::Style::default()
        });
    let is_chosen = card.is_chosen;
    button(column![
        picture,
        container(words.spacing(6)).padding([9, 11])
    ])
    // As wide as the line round the chosen one, so that nothing moves when another is chosen.
    .padding(2)
    .on_press(card.press)
    .style(move |_, status| {
        let hovered = status == button::Status::Hovered;
        let mut edge = line(
            match (is_chosen, hovered) {
                (true, _) => tokens.brand,
                (false, true) => tokens.border,
                (false, false) => tokens.divider,
            },
            MEDIUM,
        );
        edge.width = if is_chosen { 2.0 } else { 1.0 };
        button::Style {
            background: Some(tokens.elevated.into()),
            border: edge,
            ..button::Style::default()
        }
    })
    .into()
}
