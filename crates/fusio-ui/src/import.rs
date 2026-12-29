//! Taking in a keyboard or a kit from elsewhere: from QMK, or from Keyboard Layout Editor.

// TEMPORARY, until it does something.
#![allow(clippy::unused_self, clippy::needless_pass_by_value)]

use std::path::PathBuf;

use crate::app::Studio;

#[derive(Debug, Clone)]
pub enum Message {
    /// Ask what to take in.
    Open,
    /// A layout of Keyboard Layout Editor was dropped on the window.
    Dropped(PathBuf),
}

/// What is asked and found, while that is open.
#[derive(Debug, Default)]
pub struct Import {
    pub is_open: bool,
}

impl Studio {
    /// Something happened there.
    pub fn in_import(&mut self, message: Message) {
        match message {
            Message::Open => self.import.is_open = true,
            Message::Dropped(_) => {}
        }
    }
}
