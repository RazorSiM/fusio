//! A window over the others, that has to be done with or closed before anything else.

use iced::widget::{button, column, container, opaque, row, space, stack};
use iced::{Color, Element, Length, Size, alignment, border};

use super::{hairline, label};
use crate::theme::{LARGE, LG, SANS, SANS_SEMIBOLD, SM, Tokens, line};

/// How much of the window stays free round it.
const FREE: f32 = 24.0;
/// How much of its height its head and its footer take.
const BARS: f32 = 142.0;

/// It never gets smaller than this. A window that is out of sight can have no size at all.
const LEAST: f32 = 120.0;

/// The room for what is between the head and the footer, in a window of this size.
pub fn room(window: Size, widest: f32) -> Size {
    let width = widest.min(window.width - 2.0 * FREE);
    let height = window.height - 2.0 * FREE - BARS;
    Size::new(width.max(LEAST), height.max(LEAST))
}

/// Its title, a line about it, and what is at the right of these.
pub fn dialog_head<'a, M: Clone + 'a>(
    tokens: &'static Tokens,
    title: &'a str,
    about: &'a str,
    right: Element<'a, M>,
) -> Element<'a, M> {
    let copy = column![
        label(title, SANS_SEMIBOLD, LG, tokens.ink),
        label(about, SANS, SM, tokens.muted),
    ];
    let copy = container(copy.spacing(3)).width(Length::Fill).clip(true);
    let head = row![copy, right].spacing(16);
    container(head.align_y(alignment::Vertical::Center))
        .padding([16, 24])
        .into()
}

/// The window itself, in the middle of everything. A click beside it closes it.
pub fn dialog<'a, M: Clone + 'a>(
    tokens: &'static Tokens,
    width: f32,
    head: Element<'a, M>,
    content: Element<'a, M>,
    footer: Element<'a, M>,
    close: M,
) -> Element<'a, M> {
    // Inside the line round it, the corners are that much sharper.
    let inner = LARGE - 1.0;
    let bar = |content, corners: border::Radius| {
        let bar = container(content).width(Length::Fill);
        bar.style(move |_| container::Style {
            background: Some(tokens.chrome.into()),
            border: border::rounded(corners),
            ..container::Style::default()
        })
    };
    let footer = container(footer).padding([12, 24]).into();
    let panel = column![
        bar(head, border::top(inner)),
        hairline(tokens),
        content,
        hairline(tokens),
        bar(footer, border::bottom(inner)),
    ];
    // It has no shadow. Without a graphics card, iced draws those anew over what is there with each
    // change, and a large one is black in no time. The shade behind it does as well.
    let panel = container(panel)
        .width(width)
        .padding(1)
        .style(|_| container::Style {
            background: Some(tokens.surface.into()),
            border: line(tokens.border, LARGE),
            ..container::Style::default()
        });
    let shade = button(space().width(Length::Fill).height(Length::Fill))
        .padding(0)
        .on_press(close)
        .style(|_, _| button::Style {
            background: Some(Color::BLACK.scale_alpha(0.45).into()),
            ..button::Style::default()
        });
    let panel = container(opaque(panel)).center(Length::Fill);
    opaque(stack![shade, panel])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn there_is_room_in_every_window() {
        let window = Size::new(1440.0, 900.0);
        assert_eq!(room(window, 1000.0), Size::new(1000.0, 710.0));
        assert_eq!(room(Size::new(800.0, 900.0), 1000.0).width, 752.0);
        for window in [Size::ZERO, Size::new(47.0, 10.0)] {
            assert_eq!(room(window, 1000.0), Size::new(LEAST, LEAST));
        }
    }
}
