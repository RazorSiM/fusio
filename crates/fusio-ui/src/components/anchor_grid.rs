use fusio_core::surface::Anchor;
use iced::Element;
use iced::widget::{Column, Row, button, container};

use super::label;
use crate::theme::{MONO, SMALL, TINY, Tokens, line};

/// The nine places on a cap that something can hang from. None is chosen if several do not hang alike.
pub fn anchor_grid<'a, M: Clone + 'a>(
    tokens: &'static Tokens,
    chosen: Option<Anchor>,
    choose: impl Fn(Anchor) -> Option<M>,
) -> Element<'a, M> {
    let place = |&at: &Anchor| {
        let is_chosen = chosen == Some(at);
        let press = choose(at);
        let ink = match &press {
            _ if is_chosen => tokens.on_fill,
            Some(_) => tokens.muted,
            None => tokens.subtle,
        };
        let name = container(label(at.as_str(), MONO, TINY, ink)).center(25);
        let place = button(name).padding(0).on_press_maybe(press);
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
