//! Boards and coverage: the keyset's keyboards, and how many others it covers.

use iced::widget::container;
use iced::{Element, Length};

use crate::app::{Message, Studio};
use crate::components::label;
use crate::theme::{MD, SANS_SEMIBOLD};

pub fn view(studio: &Studio) -> Element<'_, Message> {
    let name = label("Boards & Coverage", SANS_SEMIBOLD, MD, studio.tokens.muted);
    container(name).center(Length::Fill).into()
}

/// What it has to do in the bar at the top.
pub fn actions(_: &Studio) -> Vec<Element<'_, Message>> {
    Vec::new()
}
