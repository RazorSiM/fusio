//! The engine of Fusio Studio: all that a window on a keyset project needs and that is no window.
//!
//! - [`draft`]: the project's files as they are being worked on.
//! - [`edit`]: every change that can be made to them.
//! - [`history`]: undo, and changes that go on while a pointer moves.
//! - [`compiled`]: what they come to: caps, keyboards and problems.
//! - [`disk`]: the files as they are on disk.
//! - [`spatial`]: which cap is where, and where a dragged one stops.
//!
//! None of it needs a screen, so all of it can be tested without one.

pub mod compiled;
pub mod disk;
pub mod draft;
pub mod edit;
pub mod history;
pub mod spatial;
