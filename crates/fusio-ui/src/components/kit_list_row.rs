use fusio_core::kit::kit::Kit;
use iced::widget::{button, container, row, space, tooltip};
use iced::{Element, alignment};

use super::{card, label, list_row};
use crate::theme::{BASE, MONO, MONO_SMALL, SANS, SANS_MEDIUM, Tokens, XS, line};

/// A kit: whether it is on the sheet, its name, and how many keys it has. `turn` hides it there or
/// shows it again.
pub fn kit_list_row<'a, M: Clone + 'a>(
    tokens: &'static Tokens,
    kit: &'a Kit,
    is_chosen: bool,
    is_hidden: bool,
    press: M,
    turn: M,
) -> Element<'a, M> {
    let (dot, ink, words) = if is_hidden {
        (tokens.border, tokens.subtle, "Show it on the sheet")
    } else {
        (tokens.brand, tokens.ink, "Hide it on the sheet")
    };
    let square = container(space().width(8).height(8)).style(move |_| container::Style {
        background: Some(dot.into()),
        border: line(dot, 2.0),
        ..container::Style::default()
    });
    let dot = button(container(square).center(18))
        .padding(0)
        .on_press(turn)
        .style(move |_, status| {
            let hovered = status == button::Status::Hovered;
            button::Style {
                background: hovered.then(|| tokens.hover.into()),
                border: line(iced::Color::TRANSPARENT, 4.0),
                ..button::Style::default()
            }
        });
    let words = container(label(words, SANS, XS, tokens.muted))
        .padding([5, 8])
        .style(|_| card(tokens.elevated, tokens.border));
    let dot = tooltip(dot, words, tooltip::Position::Top).gap(4);
    // One whose file cannot be read has none.
    let name = if kit.name.is_empty() {
        &kit.id
    } else {
        &kit.name
    };
    let count = format!("{} keys", kit.keys.len());
    let content = row![
        dot,
        label(name, SANS_MEDIUM, BASE, ink),
        space::horizontal(),
        label(count, MONO, MONO_SMALL, tokens.subtle),
    ];
    let content = content.spacing(3).align_y(alignment::Vertical::Center);
    // The square is where the design has it, with room round it to click.
    let padding = iced::padding::horizontal(9).vertical(6).left(4);
    list_row(tokens, content, padding, is_chosen, press)
}
