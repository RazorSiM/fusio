//! `fusio coverage`: how the kits fit a keyboard layout seat by seat, or which of QMK's keyboards.

use std::path::{Path, PathBuf};

use clap::Args as ClapArgs;
use fusio_core::kit::iso::{IsoBundle, IsoLocale, ResolvedLocale};
use fusio_core::kit::keyset::Keyset;
use fusio_core::layout::coverage::Coverage;
use fusio_core::layout::model::Layout;
use fusio_core::layout::place::{place_with_stand_ins, placements_on};
use fusio_core::layout::survey::Survey;
use fusio_core::qmk::survey::{Keyboards, LEAST_KEYS, Report};
use fusio_core::schema::{LayoutRef, LocaleRef};
use fusio_core::{Diagnostic, FusioError};
use serde_json::json;

use super::resolve_locale_path;
use crate::commands::qmk;
use crate::output::{CommandResult, Context, Outcome};

/// What a coverage report means, below the help.
const ABOUT: &str = "\
If the keyset has placements on this layout, each of them is checked as it is: with its own kits, \
`swap` and `fill`. If it has none, all of its kits are, in the keyset's order.

A seat is as designed with a cap of its size and row that has the keyboard's own legend. Another \
legend could fit, such as an Fn where the keyboard has Lower, and the report names both. A cap that is \
sculpted for another row is listed, and does not count. Pictures only take the legends that a layout \
accepts, so a seat that another cap could fit can be empty there.

Exit code 0 says that every seat has a cap that fits, 2 that some have none or one of a wrong row. The \
report is there either way.

With --qmk it is a survey of all keyboards that QMK knows: how many the kits fit, with the keyboards' \
own legends or with others, which ones they just miss, and which caps would win the most. All kits are \
used, in the keyset's order. The kits fit a keyboard if they fit one of its layouts. The exit code is \
0 then, however few they fit.";

#[derive(Debug, ClapArgs)]
#[command(after_help = ABOUT)]
pub struct Args {
    /// The keyset project: a folder holding keyset.json, or that file.
    pub project: PathBuf,
    /// A layout file, or a built-in example such as `example:hhkb-7u`.
    #[arg(long, required_unless_present = "qmk", conflicts_with = "qmk")]
    pub layout: Option<String>,
    /// Localize the layout to a built-in ISO locale (`de`, `fr`, `uk`, …), a multi-region bundle
    /// (`nordeuk`, `nordic`, `euro` — checks each member locale), or a custom locale `.json` file.
    #[arg(long, requires = "layout", conflicts_with = "qmk")]
    pub locale: Option<String>,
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
        Some(layout) => on_layout(&args.project, layout, args.locale.as_deref()),
        None => on_qmk(&args.project, args.refresh),
    }
}

fn resolve_coverage_locales(
    raw: &str,
    project_folder: &Path,
) -> Result<Vec<ResolvedLocale>, FusioError> {
    let lower = raw.trim().to_ascii_lowercase();
    if let Ok(bundle) = lower.parse::<IsoBundle>() {
        return Ok(bundle
            .locales()
            .iter()
            .copied()
            .map(ResolvedLocale::builtin)
            .collect());
    }
    if let Ok(locale) = lower.parse::<IsoLocale>() {
        return Ok(vec![ResolvedLocale::builtin(locale)]);
    }
    let parsed: LocaleRef = raw
        .parse()
        .map_err(|message: String| Diagnostic::new("", "", "unknown-locale", message))?;
    match parsed {
        LocaleRef::Builtin(locale) => Ok(vec![ResolvedLocale::builtin(locale)]),
        LocaleRef::File(file) => {
            let path = resolve_locale_path(Path::new(&file), Some(project_folder));
            Ok(vec![ResolvedLocale::load_file(&path)?])
        }
    }
}

fn on_layout(project: &Path, layout: &str, locale: Option<&str>) -> CommandResult {
    let named: LayoutRef = layout
        .parse()
        .map_err(|message: String| Diagnostic::new("", "", "unknown-layout", message))?;
    let keyset = Keyset::load(project)?;
    let base_layout = Layout::load(&named, keyset.rows())?;
    let layouts: Vec<Layout> = match locale {
        Some(raw) => resolve_coverage_locales(raw, &keyset.folder)?
            .into_iter()
            .map(|loc| base_layout.clone().with_locale(&loc))
            .collect(),
        None => vec![base_layout],
    };
    let placements = placements_on(&keyset, &named);
    let placements = if placements.is_empty() || locale.is_some() {
        vec![None]
    } else {
        placements.into_iter().map(Some).collect()
    };
    let mut reports: Vec<Coverage> = Vec::new();
    for layout in &layouts {
        for placement in &placements {
            let effective = match placement {
                Some(p) if locale.is_none() => Layout::for_placement(p, keyset.rows())?,
                _ => layout.clone(),
            };
            reports.push(Coverage::new(&place_with_stand_ins(
                &keyset, &effective, *placement,
            )));
        }
    }
    outcome(&reports)
}

fn outcome(reports: &[Coverage]) -> Result<Outcome, FusioError> {
    let ok = reports.iter().all(|report| report.ok);
    let text: Vec<String> = reports.iter().map(ToString::to_string).collect();
    let outcome = Outcome::new(&json!({ "ok": ok, "reports": reports }), text.join("\n\n"))?;
    Ok(if ok { outcome } else { outcome.failing() })
}

fn on_qmk(project: &Path, refresh: bool) -> CommandResult {
    let keyset = Keyset::load(project)?;
    let archive = qmk::open(refresh)?;
    let Keyboards {
        keyboards,
        standard,
    } = Keyboards::new(&archive, keyset.rows());
    let survey = Survey::new(&keyset, &keyboards, &standard);
    let text = format!(
        "{} on the keyboards of QMK with {LEAST_KEYS} keys or more, as of {}.\n\n{survey}\n\
         These are designs and not units sold: a keyboard that many people have counts as much as \
         one that was never made.",
        keyset.name,
        qmk::state(&archive),
    );
    Outcome::new(&Report::new(&archive, &survey), text)
}
