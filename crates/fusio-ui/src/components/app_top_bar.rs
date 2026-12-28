use iced::widget::{Row, container, row, space};
use iced::{Element, Length, alignment};

use super::{Tone, badge_mono, label};
use crate::app::Message;
use crate::icons;
use crate::theme::{BASE, MONO, SANS_MEDIUM, SANS_SEMIBOLD, SMALL, TINY, Tokens, line};

/// The bar at the top: the project, the parts of the studio, and what is always at hand.
pub fn app_top_bar<'a>(
    tokens: &'static Tokens,
    project: &'a str,
    profile: String,
    tabs: impl IntoIterator<Item = (&'a str, bool)>,
    actions: Vec<Element<'a, Message>>,
) -> Element<'a, Message> {
    let edge = container(space().width(1).height(16)).style(|_| tokens.divider.into());
    let left = row![
        icons::fusio(),
        edge,
        label(project, SANS_SEMIBOLD, BASE, tokens.ink),
        badge_mono(tokens, Tone::Neutral, profile),
    ];
    let tabs = tabs.into_iter().enumerate();
    let tabs = tabs.map(|(n, (name, is_on))| nav_tab(tokens, n + 1, name, is_on));
    let right = Row::with_children(actions).spacing(8);
    let bar = row![
        container(left.spacing(10).align_y(alignment::Vertical::Center)).width(Length::Fill),
        Row::with_children(tabs).spacing(4),
        container(right.align_y(alignment::Vertical::Center))
            .width(Length::Fill)
            .align_x(alignment::Horizontal::Right),
    ];
    container(bar.spacing(16).align_y(alignment::Vertical::Center))
        .center_y(48)
        .padding([0, 14])
        .style(|_| tokens.chrome.into())
        .into()
}

/// A part of the studio. The other ones are still to come.
fn nav_tab<'a>(
    tokens: &'static Tokens,
    number: usize,
    name: &'a str,
    is_on: bool,
) -> Element<'a, Message> {
    let (font, ink) = if is_on {
        (SANS_SEMIBOLD, tokens.brand)
    } else {
        (SANS_MEDIUM, tokens.subtle)
    };
    let number = label(number.to_string(), MONO, TINY, ink.scale_alpha(0.65));
    let content = row![number, label(name, font, BASE, ink)].spacing(6);
    container(content.align_y(alignment::Vertical::Center))
        .center_y(30)
        .padding([0, 12])
        .style(move |_| container::Style {
            background: is_on.then(|| tokens.brand_soft.into()),
            border: line(
                if is_on {
                    tokens.brand_line
                } else {
                    iced::Color::TRANSPARENT
                },
                SMALL,
            ),
            ..container::Style::default()
        })
        .into()
}
