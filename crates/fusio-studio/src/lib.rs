//! The engine of Fusio Studio: all that a window on a keyset project needs and that is no window.
//!
//! - [`project`]: a project that is open, and keeping its files the same here and on disk.
//! - [`draft`]: the project's files as they are being worked on.
//! - [`edit`]: every change that can be made to them.
//! - [`colourways`]: attempts at the colours, seen and changed one at a time.
//! - [`history`]: undo, and changes that go on while a pointer moves.
//! - [`incoming`]: keyboards and kits from elsewhere, and taking them in.
//! - [`compiled`]: what they come to: caps, keyboards and problems.
//! - [`typography`] and [`artwork`]: the faces, rules and legends of a keyset, and its SVG files.
//! - [`specimen`]: caps to look at that no kit has.
//! - [`scaffold`], [`palettes`] and [`sheet`]: new projects, their colours, and where their kits lie.
//! - [`reach`]: how many of QMK's keyboards the kits fit.
//! - [`overview`]: the projects that there are, at a glance.
//! - [`catalogue`]: QMK's keyboards, to search and to take a layout from.
//! - [`config`]: what is remembered between two starts.
//! - [`session`]: how a project was looked at when it was left.
//! - [`render`] and [`image`]: pictures with Blender, and looking at them.
//! - [`export`]: files for other programs, and how many caps there are to make.
//! - [`disk`]: the files as they are on disk.
//! - [`watch`]: being told when they change there.
//! - [`spatial`]: which cap is where, and where a dragged one stops.
//! - [`keyboards`]: the keyboards that a keyset can get, and adding one.
//! - [`seats`]: which seat of a keyboard is where, what it needs and what it has.
//! - [`audit`]: how many of QMK's keyboards the kits cover.
//!
//! None of it needs a screen, so all of it can be tested without one.

pub mod artwork;
pub mod audit;
pub mod catalogue;
pub mod colourways;
pub mod compiled;
pub mod config;
pub mod disk;
pub mod draft;
pub mod edit;
pub mod export;
pub mod history;
pub mod image;
pub mod incoming;
pub mod keyboards;
pub mod kitting;
pub mod overview;
pub mod palettes;
pub mod project;
pub mod reach;
pub mod render;
pub mod scaffold;
pub mod seats;
pub mod session;
pub mod sheet;
pub mod spatial;
pub mod specimen;
pub mod typography;
pub mod watch;
