use iced::widget::{Row, button, container, row, space};
use iced::{Color, Element, alignment};

use super::{Tone, badge_mono, label};
use crate::icons;
use crate::theme::{BASE, MONO, SANS_MEDIUM, SANS_SEMIBOLD, SMALL, TINY, Tokens, line};

/// The bar at the top: the project, the parts of the studio, and what is always at hand.
/// `has_numbers`: whether the parts show which key leads to them.
pub fn app_top_bar<'a, M: Clone + 'a>(
    tokens: &'static Tokens,
    project: &'a str,
    profile: Option<String>,
    tabs: impl IntoIterator<Item = (&'a str, bool, M)>,
    has_numbers: bool,
    actions: Vec<Element<'a, M>>,
) -> Element<'a, M> {
    let edge = container(space().width(1).height(16)).style(|_| tokens.divider.into());
    let left = row![
        icons::fusio(),
        edge,
        // However long it is, the tabs stay in reach.
        container(label(project, SANS_SEMIBOLD, BASE, tokens.ink))
            .max_width(150)
            .clip(true),
        profile.map(|profile| badge_mono(tokens, Tone::Neutral, profile)),
    ];
    let tabs = tabs.into_iter().enumerate();
    let tabs = tabs.map(|(n, (name, is_on, press))| {
        nav_tab(tokens, has_numbers.then_some(n + 1), name, is_on, press)
    });
    let right = Row::with_children(actions).spacing(8);
    // As much space on both sides of the parts, however much there is to do.
    let bar = row![
        left.spacing(10).align_y(alignment::Vertical::Center),
        space::horizontal(),
        Row::with_children(tabs).spacing(4),
        space::horizontal(),
        right.align_y(alignment::Vertical::Center),
    ];
    container(bar.spacing(8).align_y(alignment::Vertical::Center))
        .center_y(48)
        .padding([0, 14])
        .style(|_| tokens.chrome.into())
        .into()
}

/// A part of the studio.
fn nav_tab<'a, M: Clone + 'a>(
    tokens: &'static Tokens,
    number: Option<usize>,
    name: &'a str,
    is_on: bool,
    press: M,
) -> Element<'a, M> {
    let (font, ink) = if is_on {
        (SANS_SEMIBOLD, tokens.brand)
    } else {
        (SANS_MEDIUM, tokens.muted)
    };
    let number = number.map(|number| label(number.to_string(), MONO, TINY, ink.scale_alpha(0.65)));
    let content = row![number, label(name, font, BASE, ink)].spacing(6);
    let content = container(content.align_y(alignment::Vertical::Center)).center_y(30);
    button(content)
        .padding([0, 12])
        .on_press(press)
        .style(move |_, status| {
            let (ground, edge) = match status {
                _ if is_on => (Some(tokens.brand_soft), tokens.brand_line),
                button::Status::Hovered => (Some(tokens.hover), Color::TRANSPARENT),
                _ => (None, Color::TRANSPARENT),
            };
            button::Style {
                background: ground.map(Into::into),
                border: line(edge, SMALL),
                ..button::Style::default()
            }
        })
        .into()
}
