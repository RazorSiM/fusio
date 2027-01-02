//! `fusio coverage`: how the kits fit a keyboard layout seat by seat, or all built-in keyboards.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use clap::Args as ClapArgs;
use fusio_core::kit::iso::{IsoBundle, IsoLocale, ResolvedLocale};
use fusio_core::kit::keyset::Keyset;
use fusio_core::layout::coverage::Coverage;
use fusio_core::layout::model::Layout;
use fusio_core::layout::place::{place_with_stand_ins, placements_on};
use fusio_core::layout::survey::Survey;
use fusio_core::schema::{LayoutRef, LocaleRef};
use fusio_core::{Diagnostic, FusioError, ValidationError};
use serde_json::json;

use super::resolve_locale_path;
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

With --all it is a survey of all built-in curated keyboards offline: how many the kits fit, with \
the keyboards' own legends or with others, which ones they just miss, and which caps would win the \
most. With --locale, physical ISO boards are localized to each requested locale. With --kits, only \
the named kits of the keyset are checked. The exit code is 0 then, however few they fit.";

#[derive(Debug, ClapArgs)]
#[command(after_help = ABOUT)]
pub struct Args {
    /// The keyset project: a folder holding keyset.json, or that file.
    pub project: PathBuf,
    /// A layout file, or a built-in example such as `example:hhkb-7u`.
    #[arg(long, required_unless_present = "all", conflicts_with = "all")]
    pub layout: Option<String>,
    /// Localize the layout (or all built-in ISO boards with `--all`) to a built-in ISO locale
    /// (`de`, `fr`, `uk`, …), a multi-region bundle (`nordeuk`, `nordic`, `euro`), or a custom
    /// locale `.json` file.
    #[arg(long)]
    pub locale: Option<String>,
    /// Check only the named kit IDs (comma-separated or repeatable).
    #[arg(long, value_delimiter = ',', value_name = "ID")]
    pub kits: Vec<String>,
    /// Survey all built-in curated keyboards offline in place of one layout.
    #[arg(long)]
    pub all: bool,
}

pub fn run(args: &Args, _context: Context) -> CommandResult {
    match &args.layout {
        Some(layout) => on_layout(&args.project, layout, args.locale.as_deref(), &args.kits),
        None => on_all(&args.project, args.locale.as_deref(), &args.kits),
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

fn resolve_kits(
    keyset: &Keyset,
    requested: &[String],
) -> Result<Option<BTreeSet<String>>, FusioError> {
    if requested.is_empty() {
        return Ok(None);
    }
    let known: BTreeSet<&str> = keyset.kits.iter().map(|kit| kit.id.as_str()).collect();
    let mut problems = ValidationError::new();
    let mut selected = BTreeSet::new();
    for id in requested {
        let trimmed = id.trim();
        if trimmed.is_empty() {
            continue;
        }
        if known.contains(trimmed) {
            selected.insert(trimmed.to_owned());
        } else {
            problems.push(Diagnostic::new(
                "keyset.json",
                "kits",
                "unknown-kit",
                format!("keyset has no kit '{trimmed}'"),
            ));
        }
    }
    if !problems.is_empty() {
        return Err(problems.into());
    }
    Ok((!selected.is_empty()).then_some(selected))
}

fn on_layout(project: &Path, layout: &str, locale: Option<&str>, kits: &[String]) -> CommandResult {
    let named: LayoutRef = layout
        .parse()
        .map_err(|message: String| Diagnostic::new("", "", "unknown-layout", message))?;
    let loaded = Keyset::load(project)?;
    let kit_ids = resolve_kits(&loaded, kits)?;
    let filtered;
    let keyset: &Keyset = match &kit_ids {
        Some(ids) => {
            let mut cloned = loaded.clone();
            cloned.kits.retain(|kit| ids.contains(&kit.id));
            filtered = cloned;
            &filtered
        }
        None => &loaded,
    };
    let base_layout = Layout::load(&named, keyset.rows())?;
    let layouts: Vec<Layout> = match locale {
        Some(raw) => resolve_coverage_locales(raw, &keyset.folder)?
            .into_iter()
            .map(|loc| base_layout.clone().with_locale(&loc))
            .collect(),
        None => vec![base_layout],
    };
    let placements = if kit_ids.is_some() || locale.is_some() {
        vec![None]
    } else {
        let found = placements_on(keyset, &named);
        if found.is_empty() {
            vec![None]
        } else {
            found.into_iter().map(Some).collect()
        }
    };
    let mut reports: Vec<Coverage> = Vec::new();
    for layout in &layouts {
        for placement in &placements {
            let effective = match placement {
                Some(p) => Layout::for_placement(p, keyset.rows())?,
                None => layout.clone(),
            };
            reports.push(Coverage::new(&place_with_stand_ins(
                keyset, &effective, *placement,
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

fn on_all(project: &Path, locale: Option<&str>, kits: &[String]) -> CommandResult {
    let keyset = Keyset::load(project)?;
    let kit_ids = resolve_kits(&keyset, kits)?;
    let locales = match locale {
        Some(raw) => resolve_coverage_locales(raw, &keyset.folder)?,
        None => Vec::new(),
    };
    let survey = Survey::curated(&keyset, kit_ids.as_ref(), &locales);
    let checked_kits: Vec<&str> = keyset
        .kits
        .iter()
        .filter(|kit| kit_ids.as_ref().is_none_or(|ids| ids.contains(&kit.id)))
        .map(|kit| kit.id.as_str())
        .collect();
    let locale_names: Vec<&str> = locales.iter().map(|loc| loc.name.as_str()).collect();
    let text = format!(
        "{} on {} built-in keyboards.\n\n{survey}",
        keyset.name, survey.totals.keyboards
    );
    Outcome::new(
        &json!({
            "source": "curated",
            "kits": checked_kits,
            "locales": locale_names,
            "survey": survey,
        }),
        text,
    )
}
