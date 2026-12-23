//! `fusio kit`: kit authoring helpers.

use std::path::{Path, PathBuf};

use clap::builder::{PossibleValue, PossibleValuesParser, TypedValueParser};
use clap::{Args as ClapArgs, Subcommand};
use fusio_core::kit::templates::KitPreset;
use fusio_core::{files, schema};
use serde_json::json;

use crate::output::{CommandResult, Context, Outcome};

#[derive(Debug, ClapArgs)]
pub struct Args {
    #[command(subcommand)]
    pub command: Command,
}

#[derive(Debug, Subcommand)]
pub enum Command {
    /// Write a ready-made kit to start from.
    Scaffold {
        /// The keyboard it covers.
        #[arg(value_parser = presets())]
        preset: KitPreset,
        /// The kit file to write. One that is there already is left as it is.
        #[arg(short, long)]
        out: PathBuf,
    },
}

fn presets() -> impl TypedValueParser<Value = KitPreset> {
    let names = KitPreset::ALL.iter();
    let names = names.map(|p| PossibleValue::new(p.as_str()).help(p.description()));
    PossibleValuesParser::new(names).try_map(|name| name.parse::<KitPreset>())
}

pub fn run(args: &Args, _context: Context) -> CommandResult {
    match &args.command {
        Command::Scaffold { preset, out } => scaffold(*preset, out),
    }
}

fn scaffold(preset: KitPreset, out: &Path) -> CommandResult {
    let kit = preset.kit();
    files::create(out, schema::write(&kit)?.as_bytes())?;
    let mut styles: Vec<&str> = kit.keys.iter().map(|key| key.style.as_str()).collect();
    styles.sort_unstable();
    styles.dedup();
    let id = out.file_stem().unwrap_or_default().to_string_lossy();
    let (file, keys) = (out.display(), kit.keys.len());
    Outcome::new(
        &json!({ "file": out, "preset": preset, "name": kit.name, "keys": keys, "styles": styles }),
        format!(
            "Wrote {file}: {keys} keys in the styles {}.\n\
             To add it to a keyset, keep it in the `kits` folder and list {{\"kit\": \"{id}\", \
             \"at\": [x, y]}} under `kits` in keyset.json.",
            styles.join(", ")
        ),
    )
}
