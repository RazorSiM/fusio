use iced::widget::{Row, button, column, row, space};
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
    let action = link(tokens, action, press);
    header(tokens, title, Some(count), Some(action))
}

/// The same with two things to do.
pub fn section_header_with_two<'a, M: Clone + 'a>(
    tokens: &'static Tokens,
    title: &str,
    count: usize,
    first: (&'a str, M),
    second: (&'a str, M),
) -> Element<'a, M> {
    let actions = [first, second].map(|(action, press)| link(tokens, action, press));
    let actions = Row::with_children(actions).spacing(12);
    header(tokens, title, Some(count), Some(actions.into()))
}

/// The same with something else at its end, such as a choice.
pub fn section_header_beside<'a, M: Clone + 'a>(
    tokens: &'static Tokens,
    title: &str,
    count: usize,
    end: impl Into<Element<'a, M>>,
) -> Element<'a, M> {
    header(tokens, title, Some(count), Some(end.into()))
}

/// Words that do something.
fn link<'a, M: Clone + 'a>(tokens: &'static Tokens, words: &'a str, press: M) -> Element<'a, M> {
    let words = button(label(words, SANS_MEDIUM, XS, tokens.brand));
    let words = words.padding(0).on_press(press);
    words.style(|_, _| button::Style::default()).into()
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
