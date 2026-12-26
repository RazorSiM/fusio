//! `fusio export`: meshes, legend atlas and manifest for any renderer.

use std::collections::HashSet;
use std::fmt::Write as _;
use std::path::PathBuf;

use clap::Args as ClapArgs;
use clap::builder::{PossibleValue, PossibleValuesParser, TypedValueParser};
use fusio_core::blender;
use fusio_core::kit::keyset::Keyset;
use fusio_core::manifest::{self, Export, Target, Underside};
use fusio_core::schema::{CapInstance, KitSheet, Manifest, PlacedLayout};
use serde_json::{Value, json};

use crate::output::{CommandResult, Context, Outcome, say};

/// Write what a renderer needs to show the keyset.
///
/// The folder gets manifest.json (colours, materials, where every cap stands, cameras),
/// legends.png (the ink of every legend) and caps.glb (the mesh of each different cap). The
/// manifest names the others, and `fusio schema manifest` describes it.
///
/// A placement also gets `case_<placement>.glb`, if its keyboard has a case, and
/// `layout_<placement>.glb` to look at: all of it as it stands, but without legends.
///
/// Caps are solid, as nobody sees them from below. With --underside they are hollow, with stems and
/// ribs, and legends.png also has the plastics that show inside.
///
/// Files of an earlier export are written over, and everything else in the folder is left alone.
/// In a project's build folder, a run of `fusio blender` that is at work ends first.
#[derive(Debug, ClapArgs)]
#[command(verbatim_doc_comment)]
pub struct Args {
    /// The keyset project: a folder holding keyset.json, or that file.
    pub project: PathBuf,
    /// What to export.
    #[arg(long, default_value_t, value_parser = targets())]
    pub target: Target,
    /// The folder to write to.
    #[arg(short, long)]
    pub out: PathBuf,
    /// Make the caps hollow, with stems and ribs, to turn them over.
    #[arg(long)]
    pub underside: bool,
}

/// What caps are like from below, by whether people ask for it.
pub const fn underside(is_hollow: bool) -> Underside {
    if is_hollow {
        Underside::Hollow
    } else {
        Underside::Closed
    }
}

fn targets() -> impl TypedValueParser<Value = Target> {
    let names = Target::ALL.iter();
    let names = names.map(|t| PossibleValue::new(t.as_str()).help(t.description()));
    PossibleValuesParser::new(names).try_map(|name| name.parse::<Target>())
}

pub fn run(args: &Args, _context: Context) -> CommandResult {
    // Taken first, but what is wrong with the project is for the loader to say.
    let underside = underside(args.underside);
    let fingerprint = manifest::fingerprint(&args.project, args.target, underside);
    let keyset = Keyset::load(&args.project)?;
    let export = Export::new(&keyset, args.target, underside, fingerprint?)?;
    let _lock = blender::keep_out(&args.out, || {
        say("Waiting for a run of Blender in this folder to end");
    })?;
    export.write(&args.out)?;
    Outcome::new(&report(args, &export), summary(args, &export))
}

fn report(args: &Args, export: &Export) -> Value {
    let manifest = &export.manifest;
    let files = export.files.iter();
    let files = files.map(|file| json!({ "file": file.name, "bytes": file.bytes.len() }));
    let kit_sheet = manifest.kit_sheet.as_ref().map(|sheet| {
        json!({
            "caps": sheet.caps.len(),
            "cameras": camera_names(sheet),
            "probes": sheet.probes.len(),
        })
    });
    let placements = manifest.placements.iter().map(|placement| {
        json!({
            "name": placement.name,
            "layout": placement.layout,
            "caps": placement.caps.len(),
            "made_up": made_up(placement),
        })
    });
    json!({
        "folder": args.out,
        "name": manifest.name,
        "fingerprint": manifest.fingerprint,
        "files": files.collect::<Vec<_>>(),
        "distinct_caps": manifest.meshes.len(),
        "legend_drawings": drawings(manifest),
        "kit_sheet": kit_sheet,
        "placements": placements.collect::<Vec<_>>(),
    })
}

fn summary(args: &Args, export: &Export) -> String {
    let manifest = &export.manifest;
    let mut text = format!(
        "Exported {} to {}: {} different caps and {} legend drawings.\n",
        manifest.name,
        args.out.display(),
        manifest.meshes.len(),
        drawings(manifest),
    );
    let names = export.files.iter().map(|file| file.name.chars().count());
    let width = names.max().unwrap_or_default();
    for file in &export.files {
        let _ = writeln!(
            text,
            "  {:<width$}  {:>9} bytes",
            file.name,
            file.bytes.len()
        );
    }
    if let Some(sheet) = &manifest.kit_sheet {
        let cameras = camera_names(sheet).join(", ");
        let _ = writeln!(
            text,
            "Kit sheet: {} caps, cameras {cameras}",
            sheet.caps.len()
        );
    }
    for placement in &manifest.placements {
        let PlacedLayout {
            name, layout, caps, ..
        } = placement;
        let _ = write!(text, "Placement {name}: {} caps on {layout}", caps.len());
        let _ = match made_up(placement) {
            0 => writeln!(text),
            made_up => writeln!(text, ", {made_up} of them made up"),
        };
    }
    let _ = write!(text, "Fingerprint: {}", manifest.fingerprint);
    text
}

fn camera_names(sheet: &KitSheet) -> Vec<&str> {
    let cameras = sheet.cameras.iter();
    cameras.map(|camera| camera.name.as_str()).collect()
}

/// How many caps are from no kit.
fn made_up(placement: &PlacedLayout) -> usize {
    let caps = placement.caps.iter();
    caps.filter(|cap| cap.kit.is_none()).count()
}

/// How many places of the atlas the caps use. A legend on two sizes of cap can take two.
fn drawings(manifest: &Manifest) -> usize {
    let on_sheet = manifest.kit_sheet.iter().flat_map(|sheet| &sheet.caps);
    let placed = manifest.placements.iter().flat_map(|placed| &placed.caps);
    let corners = |cap: &CapInstance| Some(cap.legend_uv?.atlas.map(f64::to_bits));
    let drawings: HashSet<_> = on_sheet.chain(placed).filter_map(corners).collect();
    drawings.len()
}
