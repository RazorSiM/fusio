//! Kitting: keysets, kits, KLE import, layout-driven composition and kit scaffolds.
//!
//! - [`compose`]: compose deduplicated kits from target layouts using pointwise supremum math.
//! - [`keyset`]: [`Keyset`](keyset::Keyset), a whole project loaded and checked. Previews, exports
//!   and coverage start here.
//! - [`kit`]: its kits and keys, and [`KitBuilder`](kit::KitBuilder) to lay out a kit file.
//! - [`footprint`]: what caps cover on a grid, and which lie on each other.
//! - [`import`]: keys from elsewhere as a layout, and what all imports have to find out.
//! - [`kle`]: importing keyboard-layout-editor JSON.
//! - [`templates`]: ready-made kits and projects.

pub mod compose;
pub mod footprint;
pub mod import;
pub mod iso;
pub mod keyset;
#[expect(clippy::module_inception)]
pub mod kit;
pub mod kle;
pub mod templates;

pub(crate) mod load;
