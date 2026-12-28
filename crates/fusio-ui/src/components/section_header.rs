use iced::widget::{column, row, space};
use iced::{Element, alignment};

use super::{hairline, label};
use crate::app::Message;
use crate::theme::{MONO, SANS_SEMIBOLD, TINY, Tokens, XS};

/// The title of a part of a panel, with how many things are in it.
pub fn section_header<'a>(
    tokens: &Tokens,
    title: &str,
    count: Option<usize>,
) -> Element<'a, Message> {
    let title = label(title.to_uppercase(), SANS_SEMIBOLD, XS, tokens.muted);
    let count = count.map(|count| label(count.to_string(), MONO, TINY, tokens.subtle));
    let line = row![title, count, space::horizontal()];
    let line = line.spacing(6).align_y(alignment::Vertical::Center);
    column![line, hairline(tokens)]
        .spacing(6)
        .padding([6, 0])
        .into()
}
