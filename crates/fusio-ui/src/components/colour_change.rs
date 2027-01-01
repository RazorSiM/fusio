use fusio_studio::colourways::Difference;
use iced::widget::{button, container, row, space};
use iced::{Color, Element, Length, alignment};

use super::colour_strip::chip;
use super::label;
use crate::icons::colour;
use crate::theme::{MONO, MONO_SMALL, SANS, SM, SMALL, Tokens, XS, line};

/// Something that differs from the keyset's own colours: what it is, its colour before and now,
/// and an optional one-click revert action.
pub fn colour_change<'a, M: Clone + 'a>(
    tokens: &'static Tokens,
    change: Difference,
    on_revert: Option<M>,
) -> Element<'a, M> {
    const SIDE: f32 = 18.0;
    let before = change.before.map_or_else(
        || space().width(SIDE).into(),
        |hex| chip(tokens, colour(hex), SIDE),
    );
    let what = container(label(change.what, SANS, SM, tokens.ink));
    let says = container(label(change.says, MONO, MONO_SMALL, tokens.muted));
    let revert: Option<Element<'a, M>> = on_revert.map(|msg| {
        button(label("↺", MONO, XS, tokens.muted))
            .padding([2, 5])
            .on_press(msg)
            .style(move |_, status| {
                let hot = status == button::Status::Hovered;
                button::Style {
                    background: hot.then(|| tokens.hover.into()),
                    border: line(
                        if hot {
                            tokens.border
                        } else {
                            Color::TRANSPARENT
                        },
                        SMALL,
                    ),
                    text_color: if hot { tokens.ink } else { tokens.muted },
                    ..button::Style::default()
                }
            })
            .into()
    });
    let content = row![
        what.width(Length::Fill).clip(true),
        before,
        label("→", MONO, XS, tokens.subtle),
        chip(tokens, colour(change.now), SIDE),
        says.width(56)
            .align_x(alignment::Horizontal::Right)
            .clip(true),
        revert,
    ];
    let content = content.spacing(6).align_y(alignment::Vertical::Center);
    container(content).padding([4, 0]).into()
}
