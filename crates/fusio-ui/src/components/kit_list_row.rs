use fusio_core::kit::kit::Kit;
use iced::widget::{container, row, space};
use iced::{Element, alignment};

use super::{label, list_row};
use crate::app::Message;
use crate::theme::{BASE, MONO, MONO_SMALL, SANS_MEDIUM, Tokens, line};

/// A kit: its name, and how many keys it has.
pub fn kit_list_row<'a>(
    tokens: &'static Tokens,
    kit: &'a Kit,
    is_chosen: bool,
    press: Message,
) -> Element<'a, Message> {
    let dot = container(space().width(8).height(8)).style(|_| container::Style {
        background: Some(tokens.brand.into()),
        border: line(tokens.brand, 2.0),
        ..container::Style::default()
    });
    // One whose file cannot be read has none.
    let name = if kit.name.is_empty() {
        &kit.id
    } else {
        &kit.name
    };
    let count = format!("{} keys", kit.keys.len());
    let content = row![
        dot,
        label(name, SANS_MEDIUM, BASE, tokens.ink),
        space::horizontal(),
        label(count, MONO, MONO_SMALL, tokens.subtle),
    ];
    let content = content.spacing(8).align_y(alignment::Vertical::Center);
    list_row(tokens, content, [7, 9], is_chosen, press)
}
