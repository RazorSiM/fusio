use fusio_core::material::Finish;
use fusio_core::schema::PaletteColour;
use iced::widget::{column, container, row, space};
use iced::{Color, Element, alignment};

use super::{label, list_row};
use crate::icons::colour;
use crate::theme::{BASE, MONO, MONO_SMALL, SANS_MEDIUM, SMALL, TINY, Tokens, line};

/// A colour of the palette: its chip, its name, its plastic and its number.
pub fn color_swatch_row<'a, M: Clone + 'a>(
    tokens: &'static Tokens,
    name: &'a str,
    of: &PaletteColour,
    is_chosen: bool,
    press: M,
) -> Element<'a, M> {
    let fill = colour(of.hex);
    let edge = if tokens.is_dark() {
        Color::WHITE
    } else {
        Color::BLACK
    };
    let chip = container(space().width(24).height(24)).style(move |_| container::Style {
        background: Some(fill.into()),
        border: line(edge.scale_alpha(0.18), SMALL),
        ..container::Style::default()
    });
    let number = of.swatch.as_ref().map_or_else(
        || of.hex.to_string(),
        |swatch| format!("{} · {swatch}", of.hex),
    );
    let finish = match of.finish {
        Finish::Solid => "ABS",
        Finish::Metallic => "METALLIC",
    };
    let top = row![
        label(name, SANS_MEDIUM, BASE, tokens.ink),
        space::horizontal(),
        label(finish, MONO, TINY, tokens.subtle),
    ];
    let info = column![
        top.align_y(alignment::Vertical::Center),
        label(number, MONO, MONO_SMALL, tokens.muted),
    ];
    let content = row![chip, info.spacing(1)].spacing(9);
    let content = content.align_y(alignment::Vertical::Center);
    list_row(tokens, content, [6, 8], is_chosen, press)
}
