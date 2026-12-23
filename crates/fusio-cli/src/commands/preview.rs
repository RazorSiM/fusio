//! `fusio preview`: instant 2D previews of kits and keyboards.

use std::path::PathBuf;

use clap::Args as ClapArgs;
use fusio_core::kit::keyset::{Keyset, Placement};
use fusio_core::layout::coverage::{Coverage, Totals};
use fusio_core::layout::model::Layout;
use fusio_core::layout::place::{Placed, place, placements_on};
use fusio_core::preview::render2d::{Preview, Subject, draw};
use fusio_core::schema::LayoutRef;
use fusio_core::{Diagnostic, FusioError, files};
use serde_json::{Value, json};

use crate::output::{CommandResult, Context, Outcome};

/// What is drawn, below the help.
const ABOUT: &str = "\
Writes an SVG and a PNG of each picture, 1:1 in millimetres and at about 10 pixels to the millimetre:
  kit_<kit>           each kit
  kits                all of them as they lie on the kit sheet, if there are several
  layout_<placement>  each of the keyset's placements: a keyboard that wears its caps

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
    /// The folder to write to.
    #[arg(short, long)]
    pub out: PathBuf,
}

pub fn run(args: &Args, _context: Context) -> CommandResult {
    let keyset = Keyset::load(&args.project)?;
    let mut subjects = Vec::new();
    let mut keyboards = Vec::new();
    match (&args.kit, &args.layout) {
        (Some(id), _) => subjects.push(Subject::Kit(keyset.kit_named(id)?)),
        (None, Some(named)) => keyboards = find_keyboards(&keyset, named)?,
        (None, None) => {
            subjects.extend(keyset.kits.iter().map(Subject::Kit));
            if keyset.kits.len() > 1 {
                subjects.push(Subject::Sheet);
            }
            keyboards = with_layouts(&keyset, &keyset.placements)?;
        }
    }
    let placed = keyboards.iter();
    let placed: Vec<Placed> = placed
        .map(|(layout, placement)| place(&keyset, layout, *placement))
        .collect();
    subjects.extend(placed.iter().map(Subject::Keyboard));

    let (mut reports, mut lines) = (Vec::new(), Vec::new());
    for (subject, preview) in subjects.iter().zip(draw(&keyset, &subjects)?) {
        let (report, line) = save(args, &keyset, subject, &preview)?;
        reports.push(report);
        lines.push(line);
    }
    Outcome::new(
        &json!({ "name": keyset.name, "previews": reports }),
        lines.join("\n"),
    )
}

/// A keyboard to draw, and the placement that says where its caps are from.
type Keyboard<'a> = (Layout, Option<&'a Placement>);

/// The placement of this name, or those on this layout. If there are none, the layout alone.
fn find_keyboards<'a>(keyset: &'a Keyset, named: &str) -> Result<Vec<Keyboard<'a>>, FusioError> {
    let mut placements = keyset.placements.iter();
    if let Some(placement) = placements.find(|placement| placement.name == named) {
        return with_layouts(keyset, [placement]);
    }
    let named: LayoutRef = named.parse().map_err(|mut message: String| {
        let known: Vec<_> = keyset.placements.iter().map(|p| p.name.as_str()).collect();
        if !known.is_empty() {
            message = format!("{message}, nor a placement ({})", known.join(", "));
        }
        Diagnostic::new("", "", "unknown-layout", message)
    })?;
    let placements = placements_on(keyset, &named);
    if placements.is_empty() {
        Ok(vec![(Layout::load(&named, keyset.profile)?, None)])
    } else {
        with_layouts(keyset, placements)
    }
}

fn with_layouts<'a>(
    keyset: &Keyset,
    placements: impl IntoIterator<Item = &'a Placement>,
) -> Result<Vec<Keyboard<'a>>, FusioError> {
    let with_layout = |placement: &'a Placement| {
        let layout = Layout::of(&placement.layout, keyset.profile)?;
        Ok((layout, Some(placement)))
    };
    placements.into_iter().map(with_layout).collect()
}

/// Write a preview's two files, and say what they are.
fn save(
    args: &Args,
    keyset: &Keyset,
    subject: &Subject,
    preview: &Preview,
) -> Result<(Value, String), FusioError> {
    let file = |extension: &str| args.out.join(format!("{}.{extension}", preview.name));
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
        wrong_row,
        filled,
        missing,
        ..
    } = totals;
    let mut text = match missing {
        0 => format!("all {seats} seats have a cap"),
        _ => format!("{} of {seats} seats have a cap", seats - missing),
    };
    if wrong_row > 0 {
        text = format!("{text}, {wrong_row} of them sculpted for another row");
    }
    if filled > 0 {
        text = format!("{text}, {filled} of them in no kit and made up by the placement");
    }
    text
}
