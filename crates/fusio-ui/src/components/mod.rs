//! The pieces that screens are put together from, as in the design.

pub mod app_top_bar;
mod badge;
mod button;
pub mod color_picker;
mod color_swatch_row;
mod inputs;
mod kit_list_row;
mod list_row;
mod section_header;

pub use badge::{Tone, badge, badge_mono};
pub use button::{danger, ghost, primary, secondary};
pub use color_swatch_row::color_swatch_row;
pub use inputs::{Choice, field, list, segments, select, toggle_row};
pub use kit_list_row::kit_list_row;
pub use list_row::list_row;
pub use section_header::{section_header, section_header_with};

use iced::widget::{Scrollable, Text, scrollable, space, text};
use iced::{Color, Element, Font, Length};

use crate::app::Message;
use crate::theme::{FULL, Tokens, line};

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

/// Something that scrolls, with a bar that is hardly there.
pub fn thin_scrollbar<'a>(
    tokens: &'static Tokens,
    content: Scrollable<'a, Message>,
) -> Element<'a, Message> {
    let bar = scrollable::Scrollbar::new();
    let bar = bar.width(4).scroller_width(4).margin(3);
    content
        .direction(scrollable::Direction::Vertical(bar))
        .style(move |theme, status| {
            let usual = scrollable::default(theme, status);
            let scroller = scrollable::Scroller {
                background: tokens.border.into(),
                border: line(Color::TRANSPARENT, FULL),
            };
            scrollable::Style {
                vertical_rail: scrollable::Rail {
                    background: None,
                    scroller,
                    ..usual.vertical_rail
                },
                ..usual
            }
        })
        .into()
}
