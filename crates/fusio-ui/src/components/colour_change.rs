use fusio_studio::colourways::Difference;
use iced::widget::{container, row, space};
use iced::{Element, Length, alignment};

use super::colour_strip::chip;
use super::label;
use crate::icons::colour;
use crate::theme::{MONO, MONO_SMALL, SANS, SM, Tokens, XS};

/// Something that differs from the keyset's own colours: what it is, and its colour before and now.
pub fn colour_change<'a, M: 'a>(tokens: &Tokens, change: Difference) -> Element<'a, M> {
    const SIDE: f32 = 18.0;
    let before = change.before.map_or_else(
        || space().width(SIDE).into(),
        |hex| chip(tokens, colour(hex), SIDE),
    );
    let what = container(label(change.what, SANS, SM, tokens.ink));
    let says = container(label(change.says, MONO, MONO_SMALL, tokens.muted));
    let content = row![
        what.width(Length::Fill).clip(true),
        before,
        label("→", MONO, XS, tokens.subtle),
        chip(tokens, colour(change.now), SIDE),
        says.width(64)
            .align_x(alignment::Horizontal::Right)
            .clip(true),
    ];
    let content = content.spacing(8).align_y(alignment::Vertical::Center);
    container(content).padding([4, 0]).into()
}
