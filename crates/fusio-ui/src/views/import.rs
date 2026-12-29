//! Taking in a keyboard or a kit from elsewhere: from QMK, or from Keyboard Layout Editor.

use iced::Element;

use crate::app::{Message, Studio};

/// Over everything else, while it is open.
pub fn view(_: &Studio) -> Option<Element<'_, Message>> {
    None
}
