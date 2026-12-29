use iced::widget::{button, column, container, opaque, row, space, stack};
use iced::{Color, Element, Length, Shadow, Vector, alignment};

use super::{card, ghost, hairline, label};
use crate::theme::{MD, SANS, SANS_SEMIBOLD, SM, Tokens};

/// A window in the window, over everything else. A click beside it closes it.
pub fn dialog<'a, M: Clone + 'a>(
    tokens: &'static Tokens,
    title: &'a str,
    about: &'a str,
    width: f32,
    content: Element<'a, M>,
    close: M,
) -> Element<'a, M> {
    let title = column![
        label(title, SANS_SEMIBOLD, MD, tokens.ink),
        label(about, SANS, SM, tokens.muted),
    ];
    let title = row![
        title.spacing(3),
        space::horizontal(),
        ghost(tokens, "Close", Some(close.clone())),
    ];
    let title = container(title.align_y(alignment::Vertical::Center)).padding([14, 20]);
    let panel = column![title, hairline(tokens), container(content).padding(20)];
    let panel = container(panel).width(width).style(|_| container::Style {
        shadow: Shadow {
            color: Color::BLACK.scale_alpha(0.5),
            offset: Vector::new(0.0, 14.0),
            blur_radius: 40.0,
        },
        ..card(tokens.surface, tokens.border)
    });
    let shade = button(space().width(Length::Fill).height(Length::Fill))
        .padding(0)
        .on_press(close)
        .style(|_, _| button::Style {
            background: Some(Color::BLACK.scale_alpha(0.45).into()),
            ..button::Style::default()
        });
    opaque(stack![shade, container(opaque(panel)).center(Length::Fill)])
}
