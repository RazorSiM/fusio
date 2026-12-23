//! `fusio sheet`: composite rendered kits with their row and size overlays.

use std::path::PathBuf;

use clap::Args as ClapArgs;
use fusio_core::preview::kitsheet::KitSheets;

use crate::output::{CommandResult, Context, Outcome};

#[derive(Debug, ClapArgs)]
pub struct Args {
    /// The keyset project: a folder holding keyset.json, or that file. It has to be built and
    /// rendered.
    pub project: PathBuf,
    /// Only these cameras (repeatable).
    #[arg(long = "camera")]
    pub cameras: Vec<String>,
}

pub fn run(args: &Args, _context: Context) -> CommandResult {
    let sheets = KitSheets::open(&args.project)?;
    let made = sheets.make(&sheets.cameras(&args.cameras)?)?;
    let kept = made.kept.iter().map(|file| {
        let file = file.display();
        format!("Kept {file} with your edits")
    });
    let set_aside = made.set_aside.iter().map(|file| {
        let file = file.display();
        format!("Your edits were made for an earlier build: they are in {file} now")
    });
    let written = made.written.iter();
    let written = written.map(|file| format!("Wrote {}", file.display()));
    let lines: Vec<_> = kept.chain(set_aside).chain(written).collect();
    Outcome::new(&made, lines.join("\n"))
}
