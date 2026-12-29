//! Legends and art: fonts, scripts, custom legends and novelties.

// TEMPORARY, until it does something.
#![allow(clippy::unused_self, clippy::needless_pass_by_value)]

use std::path::PathBuf;

use crate::app::Studio;

#[derive(Debug, Clone)]
pub enum Message {
    /// An SVG or a font was dropped on the window.
    Dropped(PathBuf),
}

/// What this part knows besides the project.
#[derive(Debug, Default)]
pub struct Legends {}

impl Studio {
    /// Something happened in this part.
    pub fn in_legends(&mut self, message: Message) {
        match message {
            Message::Dropped(_) => {}
        }
    }
}
