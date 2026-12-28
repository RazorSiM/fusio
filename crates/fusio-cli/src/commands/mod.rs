//! One module per command: its arguments and what it does.

pub mod blender;
pub mod cap;
pub mod coverage;
pub mod export;
pub mod guide;
pub mod import;
pub mod init;
pub mod kit;
pub mod list;
pub mod preview;
pub mod qmk;
pub mod schema;
pub mod sheet;
pub mod validate;
pub mod web;

use clap::builder::{PossibleValue, PossibleValuesParser, TypedValueParser};
use fusio_core::profile::ProfileId;

/// Reads the name of a profile.
fn profiles() -> impl TypedValueParser<Value = ProfileId> {
    let names = ProfileId::ALL.iter();
    let names = names.map(|p| PossibleValue::new(p.as_str()).help(p.description()));
    PossibleValuesParser::new(names).try_map(|name| name.parse::<ProfileId>())
}
