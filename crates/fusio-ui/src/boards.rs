//! Boards and coverage: the keyset's keyboards, and how many others it covers.

// TEMPORARY, until it does something.
#![allow(clippy::unused_self, clippy::needless_pass_by_value)]

use crate::app::Studio;

#[derive(Debug, Clone)]
pub enum Message {}

/// What this part knows besides the project.
#[derive(Debug, Default)]
pub struct Boards {}

impl Studio {
    /// Something happened in this part.
    pub fn in_boards(&mut self, message: Message) {
        match message {}
    }
}
