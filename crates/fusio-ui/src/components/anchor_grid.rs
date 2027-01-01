use fusio_core::surface::Anchor;
use iced::Element;
use iced::widget::{Column, Row, button, container, space};

use crate::theme::{FULL, SMALL, Tokens, line};

/// Visual 3×3 anchor dot grid for the nine places on a cap that an element can hang from.
pub fn anchor_grid<'a, M: Clone + 'a>(
    tokens: &'static Tokens,
    chosen: Option<Anchor>,
    choose: impl Fn(Anchor) -> Option<M>,
) -> Element<'a, M> {
    let place = |&at: &Anchor| {
        let is_chosen = chosen == Some(at);
        let press = choose(at);
        let dot_ink = match &press {
            _ if is_chosen => tokens.on_fill,
            Some(_) => tokens.muted,
            None => tokens.subtle,
        };
        let dot_size = if is_chosen { 7.0 } else { 5.0 };
        let dot =
            container(space().width(dot_size).height(dot_size)).style(move |_| container::Style {
                background: Some(dot_ink.into()),
                border: line(dot_ink, FULL),
                ..container::Style::default()
            });
        let cell = container(dot).center(24);
        let place = button(cell).padding(0).on_press_maybe(press);
        place
            .style(move |_, status| {
                let ground = match status {
                    _ if is_chosen => tokens.brand_fill,
                    button::Status::Hovered => tokens.hover,
                    _ => tokens.elevated,
                };
                let edge = if is_chosen {
                    tokens.brand
                } else {
                    tokens.border
                };
                button::Style {
                    background: Some(ground.into()),
                    border: line(edge, SMALL),
                    ..button::Style::default()
                }
            })
            .into()
    };
    let rows = Anchor::ALL.chunks(3);
    let rows = rows.map(|row| Row::with_children(row.iter().map(place)).spacing(4).into());
    Column::with_children(rows).spacing(4).into()
}
