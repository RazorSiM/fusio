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
use fusio_core::Diagnostic;
use fusio_core::profile::bottom_row::Rows;
use fusio_core::profile::{ProfileId, SculptRow};

/// Reads the name of a profile.
fn profiles() -> impl TypedValueParser<Value = ProfileId> {
    let names = ProfileId::ALL.iter();
    let names = names.map(|p| PossibleValue::new(p.as_str()).help(p.description()));
    PossibleValuesParser::new(names).try_map(|name| name.parse::<ProfileId>())
}

/// Reads the name of a sculpt row. An argument with this takes it in any case.
fn sculpt_rows() -> impl TypedValueParser<Value = SculptRow> {
    let names = SculptRow::ALL.iter();
    let names = names.map(|row| PossibleValue::new(row.as_str()).help(row.description()));
    PossibleValuesParser::new(names).try_map(|name| name.to_uppercase().parse::<SculptRow>())
}

/// The rows of a keyset with this profile, and this row at the bottom if one is named.
fn rows(profile: ProfileId, bottom_row: Option<SculptRow>) -> Result<Rows, Diagnostic> {
    Rows::new(profile, bottom_row)
        .map_err(|error| Diagnostic::new("", "", error.code(), error.to_string()))
}
