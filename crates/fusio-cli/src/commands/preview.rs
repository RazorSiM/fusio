//! `fusio preview`: instant 2D previews of kits and keyboards.

use std::borrow::Cow;
use std::collections::HashSet;
use std::path::{Path, PathBuf};

use clap::Args as ClapArgs;
use fusio_core::kit::iso::{IsoLocale, ResolvedLocale};
use fusio_core::kit::keyset::{DEFAULT_COLOURWAY, Keyset};
use fusio_core::layout::coverage::{Coverage, Totals};
use fusio_core::layout::model::Layout;
use fusio_core::layout::names::Names;
use fusio_core::layout::place::{Placed, place, placements_on};
use fusio_core::preview::render2d::{Panel, Preview, Request, Subject, draw_many};
use fusio_core::schema::{LayoutRef, LocaleRef};
use fusio_core::{Diagnostic, FusioError, ValidationError, files};
use serde_json::{Value, json};

use super::resolve_locale_path;
use crate::output::{CommandResult, Context, Outcome};

/// What is drawn, below the help.
const ABOUT: &str = "\
Writes an SVG and a PNG of each picture, 1:1 in millimetres and at about 10 pixels to the millimetre:
  kit_<kit>           each kit
  kits                all of them as they lie on the kit sheet, if there are several
  layout_<placement>  each of the keyset's placements: a keyboard that wears its caps

When a keyset defines colourways, each colourway goes into its own subfolder (<colourway>/) and a
compare_<subject> picture shows all selected colourways together.

On a keyboard, a seat without a cap is a dashed outline with the legend, the row and the size of the \
cap that it needs. A cap that is sculpted for another row has a small amber dot.";

#[derive(Debug, ClapArgs)]
#[command(after_help = ABOUT)]
pub struct Args {
    /// The keyset project: a folder holding keyset.json, or that file.
    pub project: PathBuf,
    /// Only this kit.
    #[arg(long, conflicts_with = "layout")]
    pub kit: Option<String>,
    /// Only a keyboard: a placement's name, a layout file, or a built-in example such as
    /// `example:hhkb-7u`. A layout that no placement is on takes caps from all kits.
    #[arg(long)]
    pub layout: Option<String>,
    /// Localize the previewed keyboard layout to a built-in ISO locale (`de`, `fr`, `uk`, …) or a
    /// custom locale `.json` file.
    #[arg(long, requires = "layout")]
    pub locale: Option<String>,
    /// Only these colourways (`default` for the base palette; repeatable).
    #[arg(long = "colourway", value_name = "NAME")]
    pub colourways: Vec<String>,
    /// Only the comparison pictures, without each colourway's own files.
    #[arg(long)]
    pub compare: bool,
    /// The folder to write to.
    #[arg(short, long)]
    pub out: PathBuf,
}

/// Which subject to draw, independent of colourway.
enum SubjectSpec {
    Kit(usize),
    Sheet,
    Keyboard(usize),
}

/// A keyboard to draw, and the index of the placement that says where its caps are from.
type Keyboard = (Layout, Option<usize>);

/// Metadata for saving a rendered preview.
enum Entry<'a> {
    Single {
        colourway: Option<&'a str>,
        keyset: &'a Keyset,
        subject: Subject<'a>,
    },
    Compare {
        colourways: Vec<&'a str>,
        keyset: &'a Keyset,
        subject: Subject<'a>,
    },
}

pub fn run(args: &Args, _context: Context) -> CommandResult {
    let keyset = Keyset::load(&args.project)?;
    let selected = select_colourways(&keyset, &args.colourways, args.compare)?;
    let (specs, keyboards) = select_subjects(&keyset, args)?;

    let placed_by_cw: Vec<Vec<Placed<'_>>> = selected
        .iter()
        .map(|(_, cw_keyset)| {
            keyboards
                .iter()
                .map(|(layout, placement)| {
                    let placement = placement.map(|index| &cw_keyset.placements[index]);
                    place(cw_keyset, layout, placement)
                })
                .collect()
        })
        .collect();

    let subject_of = |cw_idx: usize, spec: &SubjectSpec| -> Subject<'_> {
        match *spec {
            SubjectSpec::Kit(index) => Subject::Kit(&selected[cw_idx].1.kits[index]),
            SubjectSpec::Sheet => Subject::Sheet,
            SubjectSpec::Keyboard(index) => Subject::Keyboard(&placed_by_cw[cw_idx][index]),
        }
    };

    let mut stem_names = Names::default();
    let stems: Vec<String> = specs
        .iter()
        .map(|spec| stem_names.unique(&subject_of(0, spec).name()))
        .collect();

    let colourway_mode =
        !keyset.colourways.is_empty() || !args.colourways.is_empty() || args.compare;
    let mut requests = Vec::new();
    let mut entries = Vec::new();

    if !args.compare {
        for (cw_idx, (cw_name, cw_keyset)) in selected.iter().enumerate() {
            for (spec_idx, spec) in specs.iter().enumerate() {
                let subject = subject_of(cw_idx, spec);
                let name = if colourway_mode {
                    format!("{cw_name}/{}", stems[spec_idx])
                } else {
                    stems[spec_idx].clone()
                };
                requests.push(Request::Single {
                    name,
                    keyset: cw_keyset,
                    subject,
                });
                entries.push(Entry::Single {
                    colourway: colourway_mode.then_some(*cw_name),
                    keyset: cw_keyset,
                    subject,
                });
            }
        }
    }

    if selected.len() >= 2 {
        let cw_names: Vec<&str> = selected.iter().map(|(name, _)| *name).collect();
        for (spec_idx, spec) in specs.iter().enumerate() {
            let panels: Vec<Panel<'_>> = selected
                .iter()
                .enumerate()
                .map(|(cw_idx, (cw_name, cw_keyset))| Panel {
                    label: cw_name,
                    keyset: cw_keyset,
                    subject: subject_of(cw_idx, spec),
                })
                .collect();
            let title = format!(
                "{}: {} ({})",
                keyset.name,
                subject_title(&keyset, &keyboards, spec),
                cw_names.join(", "),
            );
            requests.push(Request::Compare {
                name: format!("compare_{}", stems[spec_idx]),
                title,
                panels,
            });
            entries.push(Entry::Compare {
                colourways: cw_names.clone(),
                keyset: &selected[0].1,
                subject: subject_of(0, spec),
            });
        }
    }

    let previews = draw_many(&keyset.context, &requests)?;
    let (mut reports, mut lines) = (Vec::new(), Vec::new());
    for (entry, preview) in entries.iter().zip(&previews) {
        let (report, line) = save(args, entry, preview)?;
        reports.push(report);
        lines.push(line);
    }
    Outcome::new(
        &json!({ "name": keyset.name, "previews": reports }),
        lines.join("\n"),
    )
}

/// Which kits and keyboards to draw for these arguments.
fn select_subjects(
    keyset: &Keyset,
    args: &Args,
) -> Result<(Vec<SubjectSpec>, Vec<Keyboard>), FusioError> {
    let mut specs = Vec::new();
    let mut keyboards: Vec<Keyboard> = Vec::new();
    match (&args.kit, &args.layout) {
        (Some(id), _) => {
            keyset.kit_named(id)?;
            let index = keyset.kits.iter().position(|kit| kit.id == *id).unwrap();
            specs.push(SubjectSpec::Kit(index));
        }
        (None, Some(named)) => {
            let locale_override = args
                .locale
                .as_deref()
                .map(|raw| resolve_preview_locale(raw, &keyset.folder))
                .transpose()?;
            keyboards = find_keyboards(keyset, named, locale_override.as_ref())?;
        }
        (None, None) => {
            specs.extend((0..keyset.kits.len()).map(SubjectSpec::Kit));
            if keyset.kits.len() > 1 {
                specs.push(SubjectSpec::Sheet);
            }
            keyboards = with_layouts(keyset, 0..keyset.placements.len())?;
        }
    }
    specs.extend((0..keyboards.len()).map(SubjectSpec::Keyboard));
    Ok((specs, keyboards))
}

/// Resolve the selected colourways in order, reporting all unknown names at once.
fn select_colourways<'a>(
    keyset: &'a Keyset,
    requested: &[String],
    compare: bool,
) -> Result<Vec<(&'a str, Cow<'a, Keyset>)>, ValidationError> {
    let mut problems = ValidationError::new();
    let mut selected: Vec<(&'a str, Cow<'a, Keyset>)> = Vec::new();
    if requested.is_empty() {
        for name in keyset.colourway_names() {
            match keyset.with_colourway(name) {
                Ok(resolved) => selected.push((name, resolved)),
                Err(problem) => problems.push(problem),
            }
        }
    } else {
        let mut seen = HashSet::new();
        for name in requested {
            if !seen.insert(name.as_str()) {
                continue;
            }
            match keyset.with_colourway(name) {
                Ok(resolved) => {
                    let canonical = if name == DEFAULT_COLOURWAY {
                        DEFAULT_COLOURWAY
                    } else {
                        keyset.colourway(name).unwrap().name.as_str()
                    };
                    selected.push((canonical, resolved));
                }
                Err(problem) => problems.push(problem),
            }
        }
    }
    if !problems.is_empty() {
        return Err(problems);
    }
    if compare && selected.len() < 2 {
        let message = if keyset.colourways.is_empty() && requested.is_empty() {
            "this keyset has no colourways to compare; add colourways in keyset.json".to_owned()
        } else if let [(only, _)] = selected.as_slice() {
            format!("comparing needs at least two colourways (got only '{only}')")
        } else {
            "comparing needs at least two colourways".to_owned()
        };
        return Err(Diagnostic::new("", "", "not-enough-colourways", message).into());
    }
    Ok(selected)
}

fn subject_title(keyset: &Keyset, keyboards: &[Keyboard], spec: &SubjectSpec) -> String {
    match *spec {
        SubjectSpec::Kit(index) => keyset.kits[index].name.clone(),
        SubjectSpec::Sheet => {
            let names: Vec<_> = keyset.kits.iter().map(|kit| kit.name.as_str()).collect();
            names.join(", ")
        }
        SubjectSpec::Keyboard(index) => {
            let (layout, placement) = &keyboards[index];
            match placement {
                Some(index) => format!("{}, {}", keyset.placements[*index].name, layout.name),
                None => layout.name.clone(),
            }
        }
    }
}

fn resolve_preview_locale(raw: &str, project_folder: &Path) -> Result<ResolvedLocale, FusioError> {
    let lower = raw.trim().to_ascii_lowercase();
    if let Ok(locale) = lower.parse::<IsoLocale>() {
        return Ok(ResolvedLocale::builtin(locale));
    }
    let parsed: LocaleRef = raw
        .parse()
        .map_err(|message: String| Diagnostic::new("", "", "unknown-locale", message))?;
    match parsed {
        LocaleRef::Builtin(locale) => Ok(ResolvedLocale::builtin(locale)),
        LocaleRef::File(file) => {
            let path = resolve_locale_path(Path::new(&file), Some(project_folder));
            ResolvedLocale::load_file(&path)
        }
    }
}

/// The placement of this name, or those on this layout. If there are none, the layout alone.
///
/// When `locale_override` is supplied, the base layout is localized once without double-applying
/// any placement locale, preserving the placement's case colour override, and all project kits are
/// searched (`placement: None`).
fn find_keyboards(
    keyset: &Keyset,
    named: &str,
    locale_override: Option<&ResolvedLocale>,
) -> Result<Vec<Keyboard>, FusioError> {
    if let Some(index) = keyset
        .placements
        .iter()
        .position(|placement| placement.name == named)
    {
        if let Some(locale) = locale_override {
            let placement = &keyset.placements[index];
            let mut layout = Layout::of(&placement.layout, keyset.rows())?;
            if let (Some(case), Some(colour)) = (&mut layout.case, &placement.case) {
                case.colour = colour.hex;
            }
            return Ok(vec![(layout.with_locale(locale), None)]);
        }
        return with_layouts(keyset, [index]);
    }
    let named: LayoutRef = named.parse().map_err(|mut message: String| {
        let known: Vec<_> = keyset.placements.iter().map(|p| p.name.as_str()).collect();
        if !known.is_empty() {
            message = format!("{message}, nor a placement ({})", known.join(", "));
        }
        Diagnostic::new("", "", "unknown-layout", message)
    })?;
    if let Some(locale) = locale_override {
        let layout = Layout::load(&named, keyset.rows())?.with_locale(locale);
        return Ok(vec![(layout, None)]);
    }
    let matched = placements_on(keyset, &named);
    if matched.is_empty() {
        Ok(vec![(Layout::load(&named, keyset.rows())?, None)])
    } else {
        let indices: Vec<usize> = matched
            .into_iter()
            .map(|p| {
                keyset
                    .placements
                    .iter()
                    .position(|known| known.name == p.name)
                    .unwrap()
            })
            .collect();
        with_layouts(keyset, indices)
    }
}

fn with_layouts(
    keyset: &Keyset,
    indices: impl IntoIterator<Item = usize>,
) -> Result<Vec<Keyboard>, FusioError> {
    let with_layout = |index: usize| {
        let layout = Layout::for_placement(&keyset.placements[index], keyset.rows())?;
        Ok((layout, Some(index)))
    };
    indices.into_iter().map(with_layout).collect()
}

/// Write a preview's two files, and say what they are.
fn save(args: &Args, entry: &Entry<'_>, preview: &Preview) -> Result<(Value, String), FusioError> {
    let file = |extension: &str| {
        let mut path = args.out.clone();
        let mut parts = preview.name.split('/').peekable();
        while let Some(part) = parts.next() {
            if parts.peek().is_none() {
                path.push(format!("{part}.{extension}"));
            } else {
                path.push(part);
            }
        }
        path
    };
    let (svg, png) = (file("svg"), file("png"));
    files::save(&svg, preview.svg.as_bytes())?;
    files::save(&png, &preview.png)?;

    let mut report = json!({
        "svg": svg,
        "png": png,
        "size_mm": preview.size_mm,
        "size_px": preview.size_px,
        "bytes": { "svg": preview.svg.len(), "png": preview.png.len() },
    });
    let (keyset, subject) = match entry {
        Entry::Single {
            colourway,
            keyset,
            subject,
        } => {
            if let Some(colourway) = colourway {
                report["colourway"] = json!(colourway);
            }
            (*keyset, subject)
        }
        Entry::Compare {
            colourways,
            keyset,
            subject,
        } => {
            report["colourways"] = json!(colourways);
            (*keyset, subject)
        }
    };
    let [width, height] = preview.size_px;
    let mut line = format!(
        "{}: {width} x {height} px, and as {}",
        png.display(),
        svg.display()
    );
    match subject {
        Subject::Kit(kit) => report["kits"] = json!([kit.id]),
        Subject::Sheet => {
            let kits: Vec<_> = keyset.kits.iter().map(|kit| &kit.id).collect();
            report["kits"] = json!(kits);
        }
        Subject::Keyboard(placed) => {
            let coverage = Coverage::new(placed);
            let kits: Vec<_> = coverage.kits.iter().map(|kit| &kit.kit).collect();
            report["kits"] = json!(kits);
            report["layout"] = json!(coverage.layout);
            if let Some(placement) = &coverage.placement {
                report["placement"] = json!(placement);
            }
            report["totals"] = json!(coverage.totals);
            line = format!(
                "{line}\n  {}: {}",
                coverage.layout,
                describe(coverage.totals)
            );
        }
    }
    Ok((report, line))
}

/// `58 of 60 seats have a cap, 2 of them made up`.
fn describe(totals: Totals) -> String {
    let Totals {
        seats,
        could_fit,
        wrong_row,
        filled,
        missing,
        ..
    } = totals;
    let mut text = match missing {
        0 => format!("all {seats} seats have a cap"),
        _ => format!("{} of {seats} seats have a cap", seats - missing),
    };
    if could_fit > 0 {
        text = format!("{text}, {could_fit} of them with another legend than the keyboard has");
    }
    if wrong_row > 0 {
        text = format!("{text}, {wrong_row} of them sculpted for another row");
    }
    if filled > 0 {
        text = format!("{text}, {filled} of them in no kit and made up by the placement");
    }
    text
}
