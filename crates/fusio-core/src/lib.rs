//! Fusio core library: parametric keycap modeling, surface legends & novelties,
//! physical material descriptors, kitting, and keyboard layout placement.

pub mod blender;
pub mod colour;
pub mod error;
pub mod files;
pub mod kit;
pub mod layout;
pub mod manifest;
pub mod material;
pub mod mesh;
pub mod preview;
pub mod process;
pub mod profile;
pub mod qmk;
pub mod registry;
pub mod schema;
pub mod surface;

pub use error::{Diagnostic, FusioError, JsonPath, ValidationError};

/// The examples of the library's guide are tests.
#[cfg(doctest)]
#[doc = include_str!("../../../docs/library.md")]
struct Guide;

/// Current crate version.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
