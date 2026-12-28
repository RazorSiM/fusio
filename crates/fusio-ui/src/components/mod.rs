//! The pieces that screens are put together from, as in the design.

pub mod app_top_bar;
mod badge;
mod button;
mod color_swatch_row;
mod inputs;
mod kit_list_row;
mod list_row;
mod section_header;

pub use badge::{Tone, badge, badge_mono};
pub use button::{ghost, primary};
pub use color_swatch_row::color_swatch_row;
pub use inputs::{field, segments, select, toggle_row};
pub use kit_list_row::kit_list_row;
pub use list_row::list_row;
pub use section_header::section_header;

use iced::widget::{Text, space, text};
use iced::{Color, Element, Font, Length};

use crate::app::Message;
use crate::theme::Tokens;

/// A text that stays on its line.
pub fn label<'a>(
    content: impl text::IntoFragment<'a>,
    font: Font,
    size: f32,
    ink: Color,
) -> Text<'a> {
    let label = text(content).font(font).size(size).color(ink);
    label.wrapping(text::Wrapping::None)
}

/// A line one pixel thick.
pub fn hairline<'a>(tokens: &Tokens) -> Element<'a, Message> {
    let colour = tokens.divider;
    let line = iced::widget::container(space().width(Length::Fill).height(1));
    line.style(move |_| colour.into()).into()
}
