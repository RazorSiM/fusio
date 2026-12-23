//! `fusio web`: lossless WebP and 10-bit AVIF versions of the finished images.

use std::path::PathBuf;

use clap::Args as ClapArgs;
use fusio_core::preview::kitsheet::KitSheets;

use crate::output::{CommandResult, Context, Outcome};

#[derive(Debug, ClapArgs)]
pub struct Args {
    /// The keyset project: a folder holding keyset.json, or that file.
    pub project: PathBuf,
    /// Only these cameras (repeatable).
    #[arg(long = "camera")]
    pub cameras: Vec<String>,
}

pub fn run(args: &Args, _context: Context) -> CommandResult {
    let sheets = KitSheets::open(&args.project)?;
    let files = sheets.export_for_web(&sheets.cameras(&args.cameras)?)?;
    let skipped = files.skipped.iter().map(|file| {
        let file = file.display();
        format!("Skipped {file}: it is newer than its kit sheet")
    });
    let written = files.written.iter();
    let written = written.map(|file| format!("Wrote {}", file.display()));
    let lines: Vec<_> = skipped.chain(written).collect();
    Outcome::new(&files, lines.join("\n"))
}
