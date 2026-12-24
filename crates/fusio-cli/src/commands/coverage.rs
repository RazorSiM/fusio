//! `fusio coverage`: which seats of a keyboard layout the kits cover, or which of QMK's keyboards.

use std::path::{Path, PathBuf};

use clap::Args as ClapArgs;
use fusio_core::kit::keyset::Keyset;
use fusio_core::layout::coverage::Coverage;
use fusio_core::layout::model::Layout;
use fusio_core::layout::place::{place, placements_on};
use fusio_core::layout::survey::Survey;
use fusio_core::qmk::survey::{Keyboards, LEAST_KEYS};
use fusio_core::schema::LayoutRef;
use fusio_core::{Diagnostic, FusioError};
use serde::Serialize;
use serde_json::{Value, json};

use crate::commands::qmk;
use crate::output::{CommandResult, Context, Outcome};

/// What a coverage report means, below the help.
const ABOUT: &str = "\
If the keyset has placements on this layout, each of them is checked as it is: with its own kits, \
`swap` and `fill`. If it has none, all of its kits are, in the keyset's order.

A seat takes a cap of the same size with a legend that it accepts. One that is sculpted for another \
row covers it all the same, and is listed as such.

Exit code 0 says that every seat has a cap, 2 that some have none. The report is there either way.

With --qmk it is a survey of all keyboards that QMK knows: how many the kits cover, which ones they \
just miss, and which caps would win the most. All kits are used, in the keyset's order. A keyboard is \
covered if one of its layouts is. The exit code is 0 then, however few are.";

#[derive(Debug, ClapArgs)]
#[command(after_help = ABOUT)]
pub struct Args {
    /// The keyset project: a folder holding keyset.json, or that file.
    pub project: PathBuf,
    /// A layout file, or a built-in example such as `example:hhkb-7u`.
    #[arg(long, required_unless_present = "qmk", conflicts_with = "qmk")]
    pub layout: Option<String>,
    /// All keyboards of QMK with 30 keys or more, in place of one layout. The first time, curl
    /// fetches QMK's repository, about 15 MB, and Fusio keeps it.
    #[arg(long)]
    pub qmk: bool,
    /// Fetch QMK's repository again, to have its newest boards.
    #[arg(long, requires = "qmk", conflicts_with = "layout")]
    pub refresh: bool,
}

pub fn run(args: &Args, _context: Context) -> CommandResult {
    match &args.layout {
        Some(layout) => on_layout(&args.project, layout),
        None => on_qmk(&args.project, args.refresh),
    }
}

fn on_layout(project: &Path, layout: &str) -> CommandResult {
    let named: LayoutRef = layout
        .parse()
        .map_err(|message: String| Diagnostic::new("", "", "unknown-layout", message))?;
    let keyset = Keyset::load(project)?;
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

/// A survey, and which state of QMK's repository it is of.
#[derive(Serialize)]
struct OfQmk<'a> {
    source: Value,
    #[serde(flatten)]
    survey: &'a Survey,
}

fn on_qmk(project: &Path, refresh: bool) -> CommandResult {
    let keyset = Keyset::load(project)?;
    let archive = qmk::open(refresh)?;
    let Keyboards {
        keyboards,
        standard,
    } = Keyboards::new(&archive, keyset.profile);
    let survey = Survey::new(&keyset, &keyboards, &standard);
    let text = format!(
        "{} on the keyboards of QMK with {LEAST_KEYS} keys or more, as of {}.\n\n{survey}\n\
         These are designs and not units sold: a keyboard that many people have counts as much as \
         one that was never made.",
        keyset.name,
        qmk::state(&archive),
    );
    let source = json!({
        "commit": qmk::commit(&archive),
        "date": archive.date(),
        "least_keys": LEAST_KEYS,
    });
    Outcome::new(
        &OfQmk {
            source,
            survey: &survey,
        },
        text,
    )
}
