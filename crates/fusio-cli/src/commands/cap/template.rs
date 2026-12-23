//! `fusio cap template`: an SVG to draw a novelty on.

use std::path::PathBuf;

use clap::Args as ClapArgs;
use fusio_core::files;
use fusio_core::surface::novelties;
use serde_json::json;

use super::parse;
use crate::output::{CommandResult, Outcome};

#[derive(Debug, ClapArgs)]
pub struct Args {
    /// The cap to draw on.
    pub spec: String,
    /// The SVG file to write. One that is there already is left as it is.
    #[arg(short, long)]
    pub out: PathBuf,
}

pub fn run(args: &Args) -> CommandResult {
    let cap = parse(&args.spec)?;
    let file = args.out.display().to_string();
    files::create(&args.out, novelties::template(&cap).as_bytes())?;
    let top = cap.top_rect().size();
    // As exact as the file says it.
    let [width, height] = [top.width, top.height].map(|mm| (mm * 1e4).round() / 1e4);
    Outcome::new(
        &json!({ "file": file, "cap": cap.to_string(), "top_size_mm": [width, height] }),
        format!(
            "Wrote {file}: the printed top of {cap}, {width:.2} x {height:.2} mm.\n\
             Draw in its layers legend, sub and sub2."
        ),
    )
}
