//! A keyset resolved for renderers: `manifest.json` and the files that it names.
//!
//! [`Export::new`] makes all of it from a loaded [`Keyset`], and [`Export::write`] puts it into a
//! folder:
//!
//! | File | Holds |
//! | --- | --- |
//! | [`MANIFEST_FILE`] | the [`Manifest`]: colours, materials, where every cap stands, cameras |
//! | [`ATLAS_FILE`] | the image with every legend |
//! | [`CAPS_FILE`] | the mesh of each distinct cap, under its name, at the origin |
//! | `case_<placement>.glb` | the case of each keyboard that has one, at the origin |
//! | `layout_<placement>.glb` | each keyboard as it stands, for people: no renderer needs it |
//!
//! The same keyset always gives the same bytes. [`fingerprint`] tells in a few milliseconds whether
//! it still is the same, by what the files were made from:
//!
//! ```no_run
//! use std::path::Path;
//!
//! use fusio_core::kit::keyset::Keyset;
//! use fusio_core::manifest::{Export, Target, Underside, fingerprint};
//!
//! let project = Path::new("my-keyset");
//! let (target, underside) = (Target::Kits, Underside::Closed);
//! let fingerprint = fingerprint(project, target, underside)?;
//! let export = Export::new(&Keyset::load(project)?, target, underside, fingerprint)?;
//! export.write(&project.join("build"))?;
//! # Ok::<(), fusio_core::FusioError>(())
//! ```

mod caps;
mod flow;
mod input;
mod keyboard;
mod kit_sheet;
mod probe;
mod view;

use std::fs;
use std::path::Path;

use rayon::prelude::*;

use crate::kit::keyset::{KEYSET_FILE, Keyset, Placement};
use crate::kit::kit::{Key, Kit};
use crate::layout::place::Worn;
use crate::material::{InkProcess, KeycapMaterials};
use crate::profile::CapShape;
use crate::profile::spec::CapSpec;
use crate::registry::registry;
use crate::schema::{
    self, Inks, LegendUv, Manifest, PlacedLayout, ResolvedColour, ResolvedStyle, SchemaVersion,
    Tool,
};
use crate::surface::atlas::{AtlasError, CapLegend, LegendAtlas, Moulding};
use crate::surface::legends::model::Form;
use crate::{Diagnostic, FusioError, JsonPath, VERSION, ValidationError, files};

use keyboard::Keyboard;

pub use crate::mesh::Underside;
pub use input::fingerprint;

/// The manifest's name in the folder of an export.
pub const MANIFEST_FILE: &str = "manifest.json";
/// The legend atlas's name there.
pub const ATLAS_FILE: &str = "legends.png";
/// The name there of the file with the cap meshes.
pub const CAPS_FILE: &str = "caps.glb";

registry! {
    /// What of a keyset to export.
    #[derive(Default)]
    pub enum Target ("target") {
        /// The kits, laid out flat.
        Kits = "kits",
        /// The keyboards that wear them.
        Layout = "layout",
        /// Both. For a keyset without placements that is the kits.
        #[default]
        All = "all",
    }
}

/// A manifest and the files that belong to it, not yet written.
#[derive(Debug, Clone, PartialEq)]
pub struct Export {
    pub manifest: Manifest,
    /// Every file, the manifest's own last.
    pub files: Vec<ExportFile>,
}

/// A file of an export.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExportFile {
    /// Its name in the export's folder.
    pub name: String,
    pub bytes: Vec<u8>,
}

impl Export {
    /// Resolve what the target has of a keyset, and draw and build what that needs.
    ///
    /// With hollow undersides, every cap has its inside and its stems, and the atlas what plastics
    /// show there.
    ///
    /// `fingerprint` is the [`fingerprint()`] of its project for the same target and underside. Take it
    /// before the keyset is loaded: if a file changes in between, the export is one that the next look
    /// finds outdated. The other way round it would pass for the changed keyset's.
    ///
    /// The problems it can find are seats of a placement that no cap is there for (`missing-cap`),
    /// a target without any placement (`no-placements`), and legends that cannot be drawn.
    pub fn new(
        keyset: &Keyset,
        target: Target,
        underside: Underside,
        fingerprint: String,
    ) -> Result<Self, FusioError> {
        if target == Target::Layout && keyset.placements.is_empty() {
            let message = "there is no keyboard to export: name one here, or export the kits";
            return Err(
                Diagnostic::new(KEYSET_FILE, "placements", "no-placements", message).into(),
            );
        }
        let layouts = match target {
            Target::Kits => Vec::new(),
            Target::Layout | Target::All => keyboard::layouts(keyset)?,
        };
        let placed = keyboard::wearing(keyset, &layouts)?;
        let mut worn: Vec<Print> = match target {
            Target::Layout => Vec::new(),
            Target::Kits | Target::All => keyset.keys().map(Print::of_key).collect(),
        };
        let on_sheet = worn.len();
        worn.extend(placed.iter().flat_map(|placed| {
            let caps = placed.caps.iter();
            caps.map(|cap| Print::of_worn(cap, placed.placement))
        }));

        let specs = worn.iter().map(|print| print.cap).collect();
        let (atlas, (meshes, cases)) = rayon::join(
            || draw(&worn, keyset, underside),
            || {
                rayon::join(
                    || caps::build(specs, underside),
                    || keyboard::cases(&placed),
                )
            },
        );
        let (atlas, meshes) = (atlas?, meshes?);
        let uvs = atlas.uvs().zip(atlas.undersides());
        let uvs = uvs.map(|(legend, underside)| CapUvs { legend, underside });
        let uvs: Vec<CapUvs> = uvs.collect();
        let (on_sheet, mut uvs) = uvs.split_at(on_sheet);
        let kit_sheet = || {
            let has_kits = target != Target::Layout;
            has_kits.then(|| kit_sheet::resolve(keyset, on_sheet, &atlas))
        };
        let materials = KeycapMaterials::of(keyset.profile);
        let keyboards = placed.iter().zip(&layouts).zip(cases);
        let keyboards: Vec<Keyboard> = keyboards
            .map(|((placed, (placement, _)), case)| Keyboard::new(placement, placed, case))
            .collect();
        let placements = keyboards.iter().zip(&placed).map(|(keyboard, placed)| {
            let (own, others) = uvs.split_at(placed.caps.len());
            uvs = others;
            keyboard.resolve(&meshes, own, &atlas, materials.textured_abs.grain)
        });
        let placements: Vec<PlacedLayout> = placements.collect();
        let scenes = || -> Result<Vec<_>, FusioError> {
            let files = keyboards
                .par_iter()
                .map(|keyboard| keyboard.files(underside));
            files.collect()
        };
        let ((image, models), (kit_sheet, scenes)) = rayon::join(
            || rayon::join(|| atlas.png(), || caps::glb(&meshes)),
            || rayon::join(kit_sheet, scenes),
        );
        let manifest = Manifest {
            schema: None,
            schema_version: SchemaVersion,
            tool: Tool {
                name: "Fusio".to_owned(),
                version: VERSION.to_owned(),
            },
            fingerprint,
            name: keyset.name.clone(),
            slug: slug(&keyset.name).unwrap_or_else(|| "keyset".to_owned()),
            palette: palette(keyset),
            backdrop: keyset.backdrop.clone(),
            styles: styles(keyset),
            materials,
            atlas: atlas.describe(ATLAS_FILE),
            meshes: meshes
                .iter()
                .map(|cap| (cap.id.as_str(), cap.describe()))
                .collect(),
            kit_sheet,
            placements,
        };
        let text = schema::write(&manifest)?;
        let file = |name: &str, bytes| ExportFile {
            name: name.to_owned(),
            bytes,
        };
        let mut files = vec![file(ATLAS_FILE, image), file(CAPS_FILE, models)];
        files.extend(scenes?.into_iter().flatten());
        files.push(file(MANIFEST_FILE, text.into_bytes()));
        Ok(Self { manifest, files })
    }

    /// Write the files into a folder, which is made if it is not there, over those of an earlier
    /// export. The manifest goes last, so it never names what is not there yet.
    ///
    /// Nothing else in the folder is touched, also what only an earlier export needed: it is the
    /// manifest that says which files count. A file that would stay the same is left alone, so the
    /// manifest's date is that of the last export that made a difference.
    pub fn write(&self, folder: &Path) -> Result<(), FusioError> {
        let mut names = self.files.iter().map(|file| &*file.name);
        names.try_for_each(files::check_inside)?;
        self.files.iter().try_for_each(|file| {
            let path = folder.join(&file.name);
            if fs::read(&path).is_ok_and(|bytes| bytes == file.bytes) {
                return Ok(());
            }
            files::save(&path, &file.bytes)
        })
    }
}

/// Check that every seat of a keyset's keyboards has a cap, as [`Export::new`] needs, without
/// drawing or building anything.
pub fn check_keyboards(keyset: &Keyset) -> Result<(), ValidationError> {
    keyboard::wearing(keyset, &keyboard::layouts(keyset)?).map(drop)
}

/// Where a cap finds what it shows in the atlas.
#[derive(Debug, Clone, Copy)]
struct CapUvs {
    legend: Option<LegendUv>,
    underside: Option<LegendUv>,
}

/// A cap of the export, for what it prints.
struct Print<'a> {
    cap: CapSpec,
    legend: &'a str,
    form: &'a Form,
    inks: &'a Inks,
    /// The file that asks for it, and where in there.
    file: &'a str,
    path: JsonPath,
}

impl<'a> Print<'a> {
    fn of_key((kit, key): (&'a Kit, &'a Key)) -> Self {
        Self {
            cap: key.cap,
            legend: &key.legend,
            form: &key.form,
            inks: key.art.as_ref().map_or(&key.style.inks, |art| &art.inks),
            file: &kit.file,
            path: key.path(),
        }
    }

    fn of_worn(worn: &'a Worn, placement: Option<&Placement>) -> Self {
        let (file, path) = worn.from.map_or_else(
            || {
                let made_up = placement.map(|placement| keyboard::path_of(placement).key("fill"));
                (KEYSET_FILE, made_up.unwrap_or_else(JsonPath::root))
            },
            |(kit, key)| (kit.file.as_str(), key.path()),
        );
        Self {
            cap: worn.cap,
            legend: worn.legend,
            form: &worn.form,
            inks: worn.art.map_or(&worn.style.inks, |art| &art.inks),
            file,
            path,
        }
    }

    /// How it was moulded, which decides how it looks inside.
    fn moulding(&self) -> Moulding {
        let Inks { legend, sub, sub2 } = self.inks;
        // The legend of a relegendable cap is under its lid, and no part of the cap.
        let has_moulded_legend = self.cap.shape() != CapShape::Releg;
        Moulding {
            plastics: [legend, sub, sub2].map(|ink| {
                let is_moulded = ink.process == InkProcess::Doubleshot && has_moulded_legend;
                is_moulded.then_some((ink.colour.hex, ink.colour.finish))
            }),
            sideways: self.cap.is_wide(),
        }
    }
}

/// The atlas of what these caps print, in their order.
fn draw(caps: &[Print], keyset: &Keyset, underside: Underside) -> Result<LegendAtlas, FusioError> {
    let names = caps.iter();
    let names = names.map(|print| format!("{} on {}", print.legend, print.cap));
    let names: Vec<String> = names.collect();
    let legends = caps.iter().zip(&names).map(|(print, name)| {
        let legend = CapLegend {
            name,
            form: print.form,
            top: print.cap.top_rect().size(),
        };
        let is_hollow = underside == Underside::Hollow;
        (legend, is_hollow.then(|| print.moulding()))
    });
    let legends: Vec<_> = legends.collect();
    let atlas = LegendAtlas::build_hollow(&legends, &keyset.context);
    let atlas = atlas.map_err(|error| match &error {
        AtlasError::Legend { cap, .. } => {
            error.diagnostic(caps[*cap].file, caps[*cap].path.to_string())
        }
        AtlasError::TooLarge { .. } => error.diagnostic(KEYSET_FILE, ""),
    })?;
    Ok(atlas)
}

fn palette(keyset: &Keyset) -> Vec<ResolvedColour> {
    let colours = keyset.palette.iter();
    colours
        .map(|(name, colour)| ResolvedColour::new(Some(name.to_owned()), colour.hex, colour.finish))
        .collect()
}

fn styles(keyset: &Keyset) -> schema::NameMap<ResolvedStyle> {
    let styles = keyset.styles.iter().map(|style| {
        let resolved = ResolvedStyle {
            cap: style.cap.clone(),
            inks: style.inks.clone(),
        };
        (style.name.as_str(), resolved)
    });
    styles.collect()
}

/// A name as files carry it, whatever people put into it: `Night Shift (v2)` is `night-shift-v2`.
/// `None` if there is no letter or digit in it.
fn slug(name: &str) -> Option<String> {
    let name = name.to_lowercase();
    let words = name.split(|c: char| !c.is_alphanumeric());
    let words: Vec<&str> = words.filter(|word| !word.is_empty()).collect();
    let slug = (!words.is_empty()).then(|| words.join("-"))?;
    // Such as `con`, which is no name for a file on Windows.
    let is_unfit = files::unfit(&slug).is_some();
    Some(if is_unfit { slug + "-keyset" } else { slug })
}

/// A number without the noise that adding and turning leaves far behind its point.
fn tidy(number: f64) -> f64 {
    const DECIMALS: f64 = 1e9;
    // There is no negative zero.
    (number * DECIMALS).round() / DECIMALS + 0.0
}
