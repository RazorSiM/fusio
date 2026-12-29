use iced::widget::{button, column, row, space};
use iced::{Element, alignment};

use super::{hairline, label};
use crate::theme::{MONO, SANS_MEDIUM, SANS_SEMIBOLD, TINY, Tokens, XS};

/// The title of a part of a panel, with how many things are in it.
pub fn section_header<'a, M: Clone + 'a>(
    tokens: &Tokens,
    title: &str,
    count: Option<usize>,
) -> Element<'a, M> {
    header(tokens, title, count, None)
}

/// The same, with something to do there.
pub fn section_header_with<'a, M: Clone + 'a>(
    tokens: &'static Tokens,
    title: &str,
    count: usize,
    action: &'a str,
    press: M,
) -> Element<'a, M> {
    let action = button(label(action, SANS_MEDIUM, XS, tokens.brand));
    let action = action.padding(0).on_press(press);
    let action = action.style(|_, _| button::Style::default());
    header(tokens, title, Some(count), Some(action.into()))
}

fn header<'a, M: Clone + 'a>(
    tokens: &Tokens,
    title: &str,
    count: Option<usize>,
    action: Option<Element<'a, M>>,
) -> Element<'a, M> {
    let title = label(title.to_uppercase(), SANS_SEMIBOLD, XS, tokens.muted);
    let count = count.map(|count| label(count.to_string(), MONO, TINY, tokens.subtle));
    let line = row![title, count, space::horizontal(), action];
    let line = line.spacing(6).align_y(alignment::Vertical::Center);
    column![line, hairline(tokens)]
        .spacing(6)
        .padding([6, 0])
        .into()
}
