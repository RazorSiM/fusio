//! `fusio coverage`: which seats of a keyboard layout the kits cover.

use std::path::PathBuf;

use clap::Args as ClapArgs;
use fusio_core::kit::keyset::Keyset;
use fusio_core::layout::coverage::Coverage;
use fusio_core::layout::model::Layout;
use fusio_core::layout::place::{place, placements_on};
use fusio_core::schema::LayoutRef;
use fusio_core::{Diagnostic, FusioError};
use serde_json::json;

use crate::output::{CommandResult, Context, Outcome};

/// What a coverage report means, below the help.
const ABOUT: &str = "\
If the keyset has placements on this layout, each of them is checked as it is: with its own kits, \
`swap` and `fill`. If it has none, all of its kits are, in the keyset's order.

A seat takes a cap of the same size with a legend that it accepts. One that is sculpted for another \
row covers it all the same, and is listed as such.

Exit code 0 says that every seat has a cap, 2 that some have none. The report is there either way.";

#[derive(Debug, ClapArgs)]
#[command(after_help = ABOUT)]
pub struct Args {
    /// The keyset project: a folder holding keyset.json, or that file.
    pub project: PathBuf,
    /// A layout file, or a built-in example such as `example:hhkb-7u`.
    #[arg(long)]
    pub layout: String,
}

pub fn run(args: &Args, _context: Context) -> CommandResult {
    let named: LayoutRef = args
        .layout
        .parse()
        .map_err(|message: String| Diagnostic::new("", "", "unknown-layout", message))?;
    let keyset = Keyset::load(&args.project)?;
    let layout = Layout::load(&named, keyset.profile)?;
    let placements = placements_on(&keyset, &named);
    let placements = if placements.is_empty() {
        vec![None]
    } else {
        placements.into_iter().map(Some).collect()
    };
    let reports = placements.into_iter();
    let reports: Vec<Coverage> = reports
        .map(|placement| Coverage::new(&place(&keyset, &layout, placement)))
        .collect();
    outcome(&reports)
}

fn outcome(reports: &[Coverage]) -> Result<Outcome, FusioError> {
    let ok = reports.iter().all(|report| report.ok);
    let text: Vec<String> = reports.iter().map(ToString::to_string).collect();
    let outcome = Outcome::new(&json!({ "ok": ok, "reports": reports }), text.join("\n\n"))?;
    Ok(if ok { outcome } else { outcome.failing() })
}
