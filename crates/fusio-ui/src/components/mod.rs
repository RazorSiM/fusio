//! The pieces that screens are put together from, as in the design.

mod anchor_grid;
pub mod app_top_bar;
mod badge;
mod board_card;
mod button;
pub mod color_picker;
mod color_swatch_row;
mod colour_change;
mod colour_strip;
mod cross;
mod dialog;
mod drop_zone;
mod inputs;
mod kit_list_row;
mod link;
mod list_row;
mod section_header;
mod share_bar;
mod tag;

pub use anchor_grid::anchor_grid;
pub use badge::{Tone, badge, badge_mono};
pub use board_card::{BoardCard, board_card};
pub use button::{danger, ghost, primary, secondary, wide_ghost, wide_primary, wide_secondary};
pub use color_swatch_row::color_swatch_row;
pub use colour_change::colour_change;
pub use colour_strip::{chip, colour_strip};
pub use cross::cross;
pub use dialog::{dialog, dialog_head, modal_barrier, room};
pub use drop_zone::drop_zone;
#[cfg(test)]
pub use inputs::set_escape_closed_list_for_test;
pub use inputs::{
    Choice, beside_unit, entry, field, list, list_or, named, plain_entry, segments, select,
    take_escape_closed_list, toggle_row,
};
pub use kit_list_row::{KitRowArgs, kit_list_row};
pub use link::{link, sign};
pub use list_row::list_row;
pub use section_header::{section_header, section_header_beside, section_header_with};
pub use share_bar::{dot, number_card, share_bar};
pub use tag::{tag, tag_button, tag_to_add, tags};

use iced::widget::{Scrollable, Text, container, scrollable, space, text, text_input};
use iced::{Color, Element, Font, Length};

use crate::theme::{FULL, MEDIUM, SANS, SMALL, Tokens, XS, line};

/// What shortcuts go with, as the keyboard has it: `Modifiers::command()` is another key on a Mac.
pub const COMMAND: &str = if cfg!(target_os = "macos") {
    "Cmd"
} else {
    "Ctrl"
};

/// The key of `Modifiers::alt()`, as the keyboard has it.
pub const ALT: &str = if cfg!(target_os = "macos") {
    "Option"
} else {
    "Alt"
};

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
pub fn hairline<'a, M: 'a>(tokens: &Tokens) -> Element<'a, M> {
    let colour = tokens.divider;
    let line = iced::widget::container(space().width(Length::Fill).height(1));
    line.style(move |_| colour.into()).into()
}

/// Something that scrolls, with a bar that is hardly there.
pub fn thin_scrollbar<'a, M: 'a>(
    tokens: &'static Tokens,
    content: Scrollable<'a, M>,
) -> Element<'a, M> {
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

/// A few words that matter now.
pub fn note<'a, M: 'a>(words: &'a str, ink: Color, ground: Color) -> Element<'a, M> {
    let words = text(words).font(SANS).size(XS).color(ink);
    let note = container(words).padding([8, 10]).width(Length::Fill);
    note.style(move |_| container::Style {
        background: Some(ground.into()),
        border: line(ink.scale_alpha(0.35), SMALL),
        ..container::Style::default()
    })
    .into()
}

/// The ground of something that stands by itself.
pub fn card(ground: Color, edge: Color) -> container::Style {
    container::Style {
        background: Some(ground.into()),
        border: line(edge, MEDIUM),
        ..container::Style::default()
    }
}

/// What is typed into, and whether that can be what is in it.
pub fn input_style(
    tokens: &Tokens,
    status: text_input::Status,
    is_good: bool,
) -> text_input::Style {
    let edge = match status {
        _ if !is_good => tokens.error,
        text_input::Status::Focused { .. } => tokens.brand,
        _ => tokens.border,
    };
    text_input::Style {
        background: tokens.elevated.into(),
        border: line(edge, SMALL),
        icon: tokens.subtle,
        placeholder: tokens.subtle,
        value: tokens.ink,
        selection: tokens.brand_fill.scale_alpha(0.6),
    }
}

#[cfg(test)]
mod tests {
    use iced::keyboard::Modifiers;

    use super::*;

    #[test]
    fn shortcuts_are_shown_with_the_key_that_they_take() {
        let is_mac = Modifiers::COMMAND == Modifiers::LOGO;
        let keys = if is_mac {
            ("Cmd", "Option")
        } else {
            ("Ctrl", "Alt")
        };
        assert_eq!((COMMAND, ALT), keys);
    }
}
