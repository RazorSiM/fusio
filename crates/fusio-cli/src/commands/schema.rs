//! `fusio schema`: print or write the canonical JSON Schemas.

use std::path::{Path, PathBuf};

use clap::{Args as ClapArgs, ValueEnum};
use fusio_core::files;
use fusio_core::schema::{self, FileKind};
use serde_json::{Value, json};

use crate::output::{CommandResult, Context, Outcome};

#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum SchemaName {
    Keyset,
    Kit,
    Layout,
    Locale,
    Manifest,
}

impl From<SchemaName> for FileKind {
    fn from(name: SchemaName) -> Self {
        match name {
            SchemaName::Keyset => Self::Keyset,
            SchemaName::Kit => Self::Kit,
            SchemaName::Layout => Self::Layout,
            SchemaName::Locale => Self::Locale,
            SchemaName::Manifest => Self::Manifest,
        }
    }
}

#[derive(Debug, ClapArgs)]
pub struct Args {
    /// Which schema (default: all five).
    #[arg(value_enum)]
    pub name: Option<SchemaName>,
    /// Write `<name>.schema.json` into this folder instead of printing.
    #[arg(long)]
    pub write: Option<PathBuf>,
}

pub fn run(args: &Args, _context: Context) -> CommandResult {
    let one = args.name.map(FileKind::from);
    if let Some(folder) = &args.write {
        return write_files(
            folder,
            one.as_ref().map_or(FileKind::ALL, std::slice::from_ref),
        );
    }
    let printed = match one {
        Some(kind) => kind.schema(),
        None => FileKind::ALL
            .iter()
            .map(|kind| (kind.to_string(), kind.schema()))
            .collect(),
    };
    Outcome::new(&printed, schema::write(&printed)?)
}

fn write_files(folder: &Path, kinds: &[FileKind]) -> CommandResult {
    let mut written = Vec::new();
    for kind in kinds {
        let path = folder.join(kind.schema_file());
        files::save(&path, schema::write(&kind.schema())?.as_bytes())?;
        written.push(path.display().to_string());
    }
    let text = written.join("\n");
    Outcome::new(&json!({ "written": Value::from(written) }), text)
}
